//! Opt-in PostgreSQL backup, docs/design/postgresql-operations-design.md §4.
//! Only trusted startup configuration belongs here. Never accept a request path,
//! connection string or command line. This service has no HTTP/IPC surface.
mod verify;
pub use verify::{RestoreCheck, VerifiedAttachments};

use super::pg_jobs::{HistoryEntry, Phase};
use banto_core::{datetime::iso_datetime_from_system_time, BantoError};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{postgres::PgSslMode, PgConnection, PgPool};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, SystemTime},
};
use tokio::{
    fs,
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::Command,
};

type Result<T> = std::result::Result<T, BantoError>;
const MANIFEST_LIMIT: usize = 32 * 1024 * 1024;

/// Compare canonical local restore directories without logging absolute paths.
pub fn restore_directory_id(canonical: &Path) -> String {
    super::embedded::sha256_hex(canonical.as_os_str().as_encoded_bytes())
}
fn fail(message: &str) -> BantoError {
    BantoError::Other(message.into())
}
fn io<T>(_: T) -> BantoError {
    fail("バックアップのファイルを処理できませんでした")
}
fn db(_: sqlx::Error) -> BantoError {
    fail("バックアップ用のデータベース接続または読み取りに失敗しました")
}
fn tool<T>(_: T) -> BantoError {
    fail("PostgreSQL ツールの実行に失敗しました")
}

/// One dedicated database and its private, pre-created backup directory.
/// The caller owns the directories, executables and password file. Keep them
/// outside the web root and inaccessible to other users.
pub struct PostgresBackup {
    pub pool: PgPool,
    pub bin_dir: PathBuf,
    pub passfile: PathBuf,
    pub destination: PathBuf,
    pub attachments: Option<PathBuf>,
    pub app_id: String,
    pub app_version: String,
    pub database_id: uuid::Uuid,
    pub max_bytes: u64,
    pub timeout: Duration,
}

#[derive(Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FileInfo {
    name: String,
    bytes: u64,
    sha256: String,
}

#[derive(Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    app_id: String,
    app_version: String,
    database_id: String,
    started_utc: String,
    finished_utc: String,
    server_version: i32,
    pg_dump: String,
    pg_restore: String,
    migrations_sha256: String,
    #[serde(deserialize_with = "serde::Deserialize::deserialize")]
    attachment_count: Option<u64>,
    files: Vec<FileInfo>,
}

/// An immutable completed set inside the configured database directory.
pub struct CompletedBackup {
    pub id: uuid::Uuid,
    pub attachment_count: Option<u64>,
    pub payload_bytes: u64,
}

fn command(dir: &Path, name: &str) -> Command {
    let mut cmd = Command::new(dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)));
    cmd.env_clear()
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        if let Some(root) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", root);
        }
        cmd.creation_flags(0x08000000);
    }
    cmd
}

type Cancellation = tokio::sync::watch::Receiver<bool>;

// Keep the child handle separately from the stdout reader. A shutdown
// interrupts both a blocked pipe read and a wait for database locks.
async fn run_tool<T>(
    cmd: &mut Command,
    cancel: &mut Cancellation,
    read: impl AsyncFnOnce(tokio::process::ChildStdout) -> Result<T>,
) -> Result<T> {
    if *cancel.borrow() {
        return Err(tool(()));
    }
    let mut child = cmd.stdout(Stdio::piped()).spawn().map_err(tool)?;
    let stdout = child.stdout.take().ok_or_else(|| tool(()))?;
    let result = tokio::select! {
        biased;
        _=cancel.wait_for(|stop|*stop)=>Err(tool(())),
        result=async {
            let value=read(stdout).await?;
            if !child.wait().await.map_err(tool)?.success(){return Err(tool(()))}
            Ok(value)
        }=>result,
    };
    if result.is_err() && child.id().is_some() {
        let _ = child.start_kill();
        let _ = child.wait().await;
    }
    result
}

async fn version(dir: &Path, name: &str, major: i32, cancel: &mut Cancellation) -> Result<String> {
    let text = run_tool(command(dir, name).arg("--version"), cancel, async |out| {
        let mut text = String::new();
        out.take(4096)
            .read_to_string(&mut text)
            .await
            .map_err(tool)?;
        Ok(text)
    })
    .await?;
    let v = text.split_whitespace().nth(2).ok_or_else(|| tool(()))?;
    if v.split('.').next().and_then(|v| v.parse().ok()) != Some(major) {
        return Err(fail(
            "PostgreSQL サーバーとツールのメジャー版が一致しません",
        ));
    }
    Ok(v.into())
}

// Stream binary stdout directly, never via shell redirection. Enforce the
// combined dump + attachment budget before each write.
async fn save(
    mut input: impl AsyncRead + Unpin,
    dir: &Path,
    name: String,
    left: &mut u64,
) -> Result<FileInfo> {
    let mut out = fs::File::create_new(dir.join(&name)).await.map_err(io)?;
    let mut hash = Sha256::new();
    let mut bytes = 0;
    let mut buf = vec![0; 65536];
    loop {
        let n = input.read(&mut buf).await.map_err(io)?;
        if n == 0 {
            break;
        }
        *left = left
            .checked_sub(n as u64)
            .ok_or_else(|| fail("バックアップの容量上限を超えました"))?;
        out.write_all(&buf[..n]).await.map_err(io)?;
        hash.update(&buf[..n]);
        bytes += n as u64;
    }
    out.flush().await.map_err(io)?;
    out.sync_all().await.map_err(io)?;
    Ok(FileInfo {
        name,
        bytes,
        sha256: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
    })
}

async fn regular(path: &Path) -> Result<()> {
    let m = fs::symlink_metadata(path).await.map_err(io)?;
    if !m.is_file() {
        return Err(io(()));
    }
    Ok(())
}

// Check the very handle we stream, including thumbnails with no database hash.
async fn attachment_file(path: &Path) -> Result<fs::File> {
    regular(path).await?;
    let file = fs::File::open(path).await.map_err(io)?;
    let metadata = file.metadata().await.map_err(io)?;
    if !metadata.is_file() || !single_link(&file, &metadata) {
        return Err(fail("添付ファイルのリンクを安全に確認できません"));
    }
    Ok(file)
}

#[cfg(unix)]
fn single_link(_: &fs::File, metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    metadata.nlink() == 1
}

#[cfg(windows)]
fn single_link(file: &fs::File, _: &std::fs::Metadata) -> bool {
    use std::{ffi::c_void, os::windows::io::AsRawHandle};
    // MetadataExt::number_of_links is still unstable (windows_by_handle).
    // https://learn.microsoft.com/windows/win32/api/winbase/ns-winbase-file_standard_info
    #[repr(C)]
    #[derive(Default)]
    struct FileStandardInfo {
        allocation_size: i64,
        end_of_file: i64,
        links: u32,
        delete_pending: u8,
        directory: u8,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandleEx(
            handle: *mut c_void,
            class: i32,
            info: *mut FileStandardInfo,
            size: u32,
        ) -> i32;
    }
    const FILE_STANDARD_INFO: i32 = 1;
    let mut info = FileStandardInfo::default();
    // SAFETY: the borrowed handle remains open; info is writable for the
    // exact FILE_STANDARD_INFO size. The API retains neither pointer.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FILE_STANDARD_INFO,
            &mut info,
            std::mem::size_of::<FileStandardInfo>() as u32,
        )
    };
    ok != 0 && info.links == 1
}

#[cfg(not(any(unix, windows)))]
fn single_link(_: &fs::File, _: &std::fs::Metadata) -> bool {
    false
}

async fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    fs::File::open(path)
        .await
        .map_err(io)?
        .sync_all()
        .await
        .map_err(io)?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

async fn attachments(
    conn: &mut PgConnection,
    src: Option<&Path>,
    stage: &Path,
    files: &mut Vec<FileInfo>,
    left: &mut u64,
) -> Result<Option<u64>> {
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('public.attachments') IS NOT NULL")
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if !exists {
        return if src.is_none() {
            Ok(None)
        } else {
            Err(fail("添付テーブルがありません"))
        };
    }
    let Some(src) = src else {
        let any: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM public.attachments)")
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        return if any {
            Err(fail("添付の保存先が必要です"))
        } else {
            Ok(None)
        };
    };
    fs::create_dir(stage.join("attachments"))
        .await
        .map_err(io)?;
    let mut last: Option<i64> = None;
    let mut count = 0;
    loop {
        let rows: Vec<(i64, i64, String, bool)> = sqlx::query_as(
            "SELECT id, size_bytes, sha256, has_thumbnail FROM public.attachments
             WHERE $1::bigint IS NULL OR id > $1 ORDER BY id LIMIT 256",
        )
        .bind(last)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        if rows.is_empty() {
            break;
        }
        // The application creates this directory on first upload.
        if last.is_none() {
            let dir = fs::canonicalize(src).await.map_err(io)?;
            let root = stage.parent().ok_or_else(|| io(()))?;
            if !fs::symlink_metadata(src).await.map_err(io)?.is_dir()
                || root.starts_with(&dir)
                || dir.starts_with(root)
            {
                return Err(fail("添付とバックアップの保存先を分けてください"));
            }
        }
        for (id, size, hash, thumb) in rows {
            if id <= 0 {
                return Err(fail("添付 ID が不正です"));
            }
            last = Some(id);
            for is_thumb in [false, true] {
                if is_thumb && !thumb {
                    break;
                }
                let name = if is_thumb {
                    super::embedded::thumb_file_name(id)
                } else {
                    super::embedded::body_file_name(id)
                };
                let path = src.join(&name);
                let f = save(
                    attachment_file(&path).await?,
                    stage,
                    format!("attachments/{name}"),
                    left,
                )
                .await?;
                if (!is_thumb && (size < 0 || size as u64 != f.bytes || hash != f.sha256))
                    || (is_thumb && f.bytes == 0)
                {
                    return Err(fail("添付ファイルとデータベースの記録が一致しません"));
                }
                files.push(f);
            }
            count += 1;
        }
    }
    Ok(Some(count))
}

// Small index for polling. Never parse arbitrary paths from a manifest or
// load its (potentially large) attachment list on every request.
#[derive(Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    app_id: String,
    database_id: String,
    id: String,
    finished_utc: String,
    #[serde(deserialize_with = "serde::Deserialize::deserialize")]
    attachment_count: Option<u64>,
    payload_bytes: u64,
}

impl PostgresBackup {
    pub(super) async fn history(&self) -> Result<(Vec<HistoryEntry>, usize)> {
        let mut out = Vec::new();
        let mut partial_count = 0;
        if !self.destination.is_absolute()
            || !fs::symlink_metadata(&self.destination)
                .await
                .map_err(io)?
                .is_dir()
        {
            return Err(io(()));
        }
        let mut entries = fs::read_dir(&self.destination).await.map_err(io)?;
        while let Some(entry) = entries.next_entry().await.map_err(io)? {
            let name = entry.file_name();
            let Some(id) = name.to_str() else { continue };
            if !entry.file_type().await.map_err(io)?.is_dir() {
                continue;
            }
            if let Some(partial) = id
                .strip_prefix('.')
                .and_then(|s| s.strip_suffix(".partial"))
            {
                if uuid::Uuid::try_parse(partial).is_ok() {
                    partial_count += 1
                }
                continue;
            }
            if uuid::Uuid::try_parse(id).is_err() {
                continue;
            }
            let dir = entry.path();
            if fs::try_exists(dir.join("history.pending"))
                .await
                .map_err(io)?
            {
                partial_count += 1;
                continue;
            }
            let path = dir.join("history.json");
            if regular(&path).await.is_err()
                || regular(&dir.join("manifest.json")).await.is_err()
                || regular(&dir.join(format!("{id}.dump"))).await.is_err()
            {
                continue;
            }
            let mut bytes = vec![];
            fs::File::open(path)
                .await
                .map_err(io)?
                .take(8193)
                .read_to_end(&mut bytes)
                .await
                .map_err(io)?;
            let Ok(index) = serde_json::from_slice::<Index>(&bytes) else {
                continue;
            };
            if index.id == id
                && index.database_id == self.database_id.to_string()
                && index.app_id == self.app_id
            {
                out.push(HistoryEntry {
                    id: index.id,
                    finished_utc: index.finished_utc,
                    attachment_count: index.attachment_count,
                    payload_bytes: index.payload_bytes,
                });
            }
        }
        out.sort_by(|a, b| b.finished_utc.cmp(&a.finished_utc).then(a.id.cmp(&b.id)));
        Ok((out, partial_count))
    }
    /// Delete one set that [`history`](Self::history) shows and answer its
    /// payload size (Issue #1331). A set of another database, one still waiting
    /// for its audit (`history.pending`) and a folder this module did not
    /// write are `NotFound` and stay untouched.
    ///
    /// The set is first renamed to `.<id>.partial`, so it leaves the history at
    /// once and whatever a crash or a failed removal leaves behind is counted
    /// as incomplete, never shown as a good backup.
    pub(super) async fn delete(&self, id: uuid::Uuid) -> Result<u64> {
        let name = id.to_string();
        let not_found = || BantoError::NotFound {
            resource: "backups".to_string(),
            id: name.clone(),
        };
        let (history, _) = self.history().await?;
        let size = history
            .iter()
            .find(|entry| entry.id == name)
            .ok_or_else(not_found)?
            .payload_bytes;
        let root = fs::canonicalize(&self.destination).await.map_err(io)?;
        let removing = root.join(format!(".{name}.partial"));
        if let Err(err) = fs::rename(root.join(&name), &removing).await {
            return Err(if err.kind() == std::io::ErrorKind::NotFound {
                not_found()
            } else {
                fail("バックアップを削除できませんでした（何も変わっていません）")
            });
        }
        // Only after the new name is durable: a set that came back under its
        // own name must not be missing files.
        let removed = match sync_directory(&root).await {
            Ok(()) => fs::remove_dir_all(&removing).await.map_err(io),
            Err(err) => Err(err),
        };
        removed.map_err(|_| {
            fail("バックアップは一覧から外しましたが、ファイルの一部が残りました。サーバー管理者に保存先の確認を依頼してください")
        })?;
        Ok(size)
    }

    /// Run to completion in the owning job. Interrupted .partial directories
    /// are never valid backups. No caller-provided name is used for output.
    pub async fn create(&self) -> Result<CompletedBackup> {
        let (_sender, cancel) = tokio::sync::watch::channel(false);
        self.publish(
            uuid::Uuid::new_v4(),
            &|_| {},
            self.validate().await?,
            false,
            cancel,
        )
        .await
    }

    pub(super) async fn create_with_id(
        &self,
        id: uuid::Uuid,
        progress: &(dyn Fn(Phase) + Sync),
        cancel: Cancellation,
    ) -> Result<CompletedBackup> {
        let root = self.validate().await?;
        self.publish(id, progress, root, true, cancel).await
    }

    // Keep a published dump out of the completed list until the owner's
    // audit future has returned, even across an interrupted shutdown.
    pub(super) async fn finish_index(&self, id: uuid::Uuid) -> Result<()> {
        let dir = self.destination.join(id.to_string());
        fs::rename(dir.join("history.pending"), dir.join("history.json"))
            .await
            .map_err(io)?;
        sync_directory(&dir).await
    }

    pub(super) async fn validate(&self) -> Result<PathBuf> {
        self.validate_connection()?;
        if !self.destination.is_absolute()
            || !self.bin_dir.is_absolute()
            || !self.passfile.is_absolute()
            || self.attachments.as_ref().is_some_and(|p| !p.is_absolute())
            || self.database_id.is_nil()
            || self.timeout.is_zero()
            || self.timeout > Duration::from_secs(86400)
        {
            return Err(fail("バックアップ設定を確認してください"));
        }
        if !fs::symlink_metadata(&self.destination)
            .await
            .map_err(io)?
            .is_dir()
        {
            return Err(io(()));
        }
        let root = fs::canonicalize(&self.destination).await.map_err(io)?;
        regular(&self.passfile).await?;
        Ok(root)
    }

    async fn publish(
        &self,
        id: uuid::Uuid,
        progress: &(dyn Fn(Phase) + Sync),
        root: PathBuf,
        await_audit: bool,
        mut cancel: Cancellation,
    ) -> Result<CompletedBackup> {
        let stage = root.join(format!(".{id}.partial"));
        fs::create_dir(&stage).await.map_err(io)?;
        let result = tokio::time::timeout(
            self.timeout,
            self.prepare(id, &stage, progress, &mut cancel),
        )
        .await
        .unwrap_or_else(|_| Err(fail("バックアップが制限時間を超えました")));
        // Publish outside the timeout: a pending rename must never complete
        // after reporting a timeout to the caller.
        let result = match result {
            Ok((info, tx)) => {
                let result = async {
                    if await_audit {
                        fs::rename(stage.join("history.json"), stage.join("history.pending"))
                            .await
                            .map_err(io)?;
                    }
                    if info.attachment_count.is_some() {
                        sync_directory(&stage.join("attachments")).await?;
                    }
                    sync_directory(&stage).await?;
                    fs::rename(&stage, root.join(id.to_string()))
                        .await
                        .map_err(io)?;
                    // The set is already visible. Never delete it or report
                    // a failed creation if only the final sync fails.
                    if sync_directory(&root).await.is_err() {
                        eprintln!("banto: バックアップ公開後の保存先の同期に失敗しました");
                    }
                    Ok(info)
                }
                .await;
                drop(tx);
                result
            }
            Err(e) => Err(e),
        };
        if result.is_err() {
            let _ = fs::remove_dir_all(&stage).await;
        }
        result
    }

    fn validate_connection(&self) -> Result<()> {
        let opts = self.pool.connect_options();
        let host = opts.get_host();
        let database = opts.get_database().unwrap_or_default();
        let user = opts.get_username();
        if host != "127.0.0.1"
            || opts.get_socket().is_some()
            || opts.get_options().is_some()
            || !matches!(opts.get_ssl_mode(), PgSslMode::Disable)
            || [database, user].iter().any(|s| {
                s.is_empty()
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            })
        {
            return Err(fail("この PostgreSQL 接続設定はバックアップの対象外です"));
        }
        Ok(())
    }
    async fn prepare(
        &self,
        id: uuid::Uuid,
        stage: &Path,
        progress: &(dyn Fn(Phase) + Sync),
        cancel: &mut Cancellation,
    ) -> Result<(CompletedBackup, sqlx::Transaction<'static, sqlx::Postgres>)> {
        let started_utc = iso_datetime_from_system_time(SystemTime::now());
        let opts = self.pool.connect_options();
        let host = opts.get_host();
        let database = opts.get_database().unwrap_or_default();
        let user = opts.get_username();
        // A long dump must not occupy the application's only pool slot.
        let dedicated = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect_lazy_with((*opts).clone());
        let mut tx = dedicated.begin().await.map_err(db)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(1650552436, 1)")
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !locked {
            return Err(fail("バックアップは既に実行中です"));
        }
        let (snapshot, server_version): (String, i32) = sqlx::query_as(
            "SELECT pg_export_snapshot(), current_setting('server_version_num')::int",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let major = server_version / 10000;
        let pg_dump = version(&self.bin_dir, "pg_dump", major, cancel).await?;
        let pg_restore = version(&self.bin_dir, "pg_restore", major, cancel).await?;
        let migrations: Vec<(i64, Vec<u8>, bool)> = sqlx::query_as(
            "SELECT version,checksum,success FROM public._sqlx_migrations ORDER BY version",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if migrations.is_empty() || migrations.iter().any(|m| !m.2) {
            return Err(fail("テーブルの準備が完了していません"));
        }
        let migrations_sha256 =
            super::embedded::sha256_hex(&serde_json::to_vec(&migrations).map_err(io)?);
        progress(Phase::Dumping);
        let mut cmd = command(&self.bin_dir, "pg_dump");
        cmd.env("PGHOST", host)
            .env("PGPORT", opts.get_port().to_string())
            .env("PGUSER", user)
            .env("PGDATABASE", database)
            .env("PGSSLMODE", "disable")
            .env("PGPASSFILE", &self.passfile)
            .args(["--no-password", "--format=custom", "--snapshot", &snapshot]);
        let mut left = self.max_bytes;
        let dump = run_tool(&mut cmd, cancel, async |out| {
            save(out, stage, format!("{id}.dump"), &mut left).await
        })
        .await?;
        if dump.bytes == 0 {
            return Err(tool(()));
        }
        run_tool(
            command(&self.bin_dir, "pg_restore")
                .arg("--list")
                .arg(stage.join(&dump.name)),
            cancel,
            async |mut out| {
                tokio::io::copy(&mut out, &mut tokio::io::sink())
                    .await
                    .map_err(tool)
            },
        )
        .await?;
        let mut files = vec![dump];
        progress(Phase::Attachments);
        let attachment_count = attachments(
            &mut tx,
            self.attachments.as_deref(),
            stage,
            &mut files,
            &mut left,
        )
        .await?;
        progress(Phase::Checking);
        let manifest = Manifest {
            format: 1,
            app_id: self.app_id.clone(),
            app_version: self.app_version.clone(),
            database_id: self.database_id.to_string(),
            started_utc,
            finished_utc: iso_datetime_from_system_time(SystemTime::now()),
            server_version,
            pg_dump,
            pg_restore,
            migrations_sha256,
            attachment_count,
            files,
        };
        let data = serde_json::to_vec_pretty(&manifest).map_err(io)?;
        if data.len() > MANIFEST_LIMIT {
            return Err(fail("バックアップの管理情報が 32 MiB を超えました"));
        }
        let mut file = fs::File::create_new(stage.join("manifest.json"))
            .await
            .map_err(io)?;
        file.write_all(&data).await.map_err(io)?;
        file.flush().await.map_err(io)?;
        file.sync_all().await.map_err(io)?;
        let index = Index {
            app_id: self.app_id.clone(),
            database_id: self.database_id.to_string(),
            id: id.to_string(),
            finished_utc: manifest.finished_utc,
            attachment_count,
            payload_bytes: self.max_bytes - left,
        };
        let data = serde_json::to_vec(&index).map_err(io)?;
        if data.len() > 8192 {
            return Err(io(()));
        }
        let mut summary = fs::File::create_new(stage.join("history.json"))
            .await
            .map_err(io)?;
        summary.write_all(&data).await.map_err(io)?;
        summary.flush().await.map_err(io)?;
        summary.sync_all().await.map_err(io)?;
        sqlx::query("SELECT 1")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        Ok((
            CompletedBackup {
                id,
                attachment_count,
                payload_bytes: self.max_bytes - left,
            },
            tx,
        ))
    }
}
