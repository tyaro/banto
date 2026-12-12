//! Attachment bodies embedded in a backup file (Issue #1162,
//! `docs/design/backup-attachments-design.md`).
//!
//! A backup stays ONE `.sqlite3` file: the `VACUUM INTO` snapshot plus the
//! table [`EMBEDDED_FILES_TABLE`], which holds the files the snapshot's own
//! `attachments` rows point at (`{id}` as `body`, `{id}.thumb.jpg` as
//! `thumb`). The table's PRESENCE marks "this backup includes attachments"
//! (zero rows is a valid, complete backup of a database without
//! attachments); a file without it is the older DB-only format, still
//! accepted - its restore leaves the attachments directory alone.
//!
//! This module knows the `attachments` table only by four columns (`id`,
//! `size_bytes`, `sha256`, `has_thumbnail`) and the two file names. It does
//! not depend on `banto-attachments` (an optional asset, conventions §4):
//! the directory is handed over by the wiring layer. A database without an
//! `attachments` table (the scaffold removes that migration with the
//! feature) simply has no rows.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use banto_core::BantoError;
use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode};
use sqlx::{Connection, SqliteConnection};

use super::{io_err, read_failure, validation_err, CandidateRefusal, ReadOf};

/// The table a backup file carries its attachment files in. Never part of the
/// app's schema: it is added to the snapshot file only, and dropped from the
/// database a restore puts in place.
pub(super) const EMBEDDED_FILES_TABLE: &str = "banto_backup_attachment_files";

const CREATE_EMBEDDED_FILES_TABLE: &str = "CREATE TABLE banto_backup_attachment_files (\
     attachment_id INTEGER NOT NULL, \
     kind TEXT NOT NULL CHECK (kind IN ('body', 'thumb')), \
     size_bytes INTEGER NOT NULL, \
     sha256 TEXT NOT NULL, \
     content BLOB NOT NULL, \
     PRIMARY KEY (attachment_id, kind))";

const KIND_BODY: &str = "body";
const KIND_THUMB: &str = "thumb";

/// Prefix/suffix of a backup that is still being written. Neither listed nor
/// readable as a backup (both require the `.sqlite3` extension), so a run
/// that fails or is killed half-way never shows up as a finished backup.
const TEMP_PREFIX: &str = ".backup-";
const TEMP_SUFFIX: &str = ".tmp";

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(super) fn body_file_name(id: i64) -> String {
    id.to_string()
}

pub(super) fn thumb_file_name(id: i64) -> String {
    format!("{id}.thumb.jpg")
}

/// A fresh in-progress name inside `dir` (see [`TEMP_PREFIX`]).
pub(super) fn temp_backup_path(dir: &Path) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    dir.join(format!(
        "{TEMP_PREFIX}{}-{nonce}{TEMP_SUFFIX}",
        std::process::id()
    ))
}

/// Delete an in-progress backup and whatever SQLite left next to it.
pub(super) async fn remove_temp_backup(path: &Path) {
    let _ = tokio::fs::remove_file(path).await;
    for sidecar in ["-journal", "-wal", "-shm"] {
        let _ = tokio::fs::remove_file(PathBuf::from(format!("{}{sidecar}", path.display()))).await;
    }
}

/// Delete in-progress backups a killed process left in `dir`. Called at
/// startup only, when no other process can be writing one.
pub(super) async fn sweep_temp_backups(dir: &Path) {
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(rest) = name.strip_prefix(TEMP_PREFIX) else {
            continue;
        };
        if [".tmp", ".tmp-journal", ".tmp-wal", ".tmp-shm"]
            .iter()
            .any(|suffix| rest.ends_with(suffix))
        {
            let _ = tokio::fs::remove_file(entry.path()).await;
        }
    }
}

async fn table_exists(conn: &mut SqliteConnection, name: &str) -> Result<bool, sqlx::Error> {
    let found: Option<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' AND name = ?")
            .bind(name)
            .fetch_optional(&mut *conn)
            .await?;
    Ok(found.is_some())
}

/// One row of a database's `attachments` table, as far as a backup needs it.
struct AttachmentRow {
    id: i64,
    size_bytes: i64,
    sha256: String,
    has_thumbnail: bool,
}

/// The `attachments` rows of the database behind `conn`, by id. A database
/// without the table has none.
async fn attachment_rows(conn: &mut SqliteConnection) -> Result<Vec<AttachmentRow>, sqlx::Error> {
    if !table_exists(conn, "attachments").await? {
        return Ok(Vec::new());
    }
    let rows: Vec<(i64, i64, String, i64)> =
        sqlx::query_as("SELECT id, size_bytes, sha256, has_thumbnail FROM attachments ORDER BY id")
            .fetch_all(&mut *conn)
            .await?;
    Ok(rows
        .into_iter()
        .map(|(id, size_bytes, sha256, has_thumbnail)| AttachmentRow {
            id,
            size_bytes,
            sha256,
            has_thumbnail: has_thumbnail != 0,
        })
        .collect())
}

/// Why the attachment files could not be written into a backup file.
#[derive(Debug)]
pub(super) enum EmbedError {
    /// A row and its file disagree (missing, another size, another hash):
    /// the database and the directory are not the same point in time.
    Inconsistent(String),
    /// Reading a file or writing the backup failed.
    Failed(BantoError),
}

impl EmbedError {
    pub(super) fn into_error(self) -> BantoError {
        match self {
            Self::Inconsistent(reason) => BantoError::Other(format!(
                "バックアップを作成できませんでした。添付ファイルの実体がデータベースの内容と合いません（{reason}）。\
                 添付の追加・削除と重なった場合は、もう一度お試しください"
            )),
            Self::Failed(err) => err,
        }
    }
}

fn embed_storage_err(err: sqlx::Error) -> EmbedError {
    EmbedError::Failed(banto_storage::storage_error(err))
}

/// Write the files `file`'s own `attachments` rows point at into `file`
/// (a snapshot nobody else has open), reading them from `attachments_dir`.
///
/// - `Ok(Some(n))`: the table was written with `n` bodies. `file` now is a
///   backup that includes its attachments.
/// - `Ok(None)`: there are rows but no directory was handed over
///   (`attachments_dir == None`): nothing is embedded and `file` stays a
///   DB-only backup. With no rows the (empty) table is written all the same.
/// - `Err(_)`: nothing was embedded; `file` holds no table.
///
/// Each body is checked against its row's `size_bytes` and `sha256` as it is
/// copied. A thumbnail has no hash in its row, so the copy records its own;
/// a thumbnail the row promises but the directory lacks is left out (it is
/// derived from the body, and the live database cannot show it either).
pub(super) async fn embed_attachments(
    file: &Path,
    attachments_dir: Option<&Path>,
) -> Result<Option<u64>, EmbedError> {
    // A rollback journal, not WAL: the finished backup is one plain file with
    // no sidecar to lose, whatever mode the source database is in.
    let options = SqliteConnectOptions::new()
        .filename(file)
        .create_if_missing(false)
        .journal_mode(SqliteJournalMode::Delete);
    let mut conn = SqliteConnection::connect_with(&options)
        .await
        .map_err(embed_storage_err)?;
    // Close on every exit path before the caller renames/deletes the file
    // (Windows keeps an open file locked).
    let result = embed_into(&mut conn, attachments_dir).await;
    let _ = conn.close().await;
    result
}

async fn embed_into(
    conn: &mut SqliteConnection,
    attachments_dir: Option<&Path>,
) -> Result<Option<u64>, EmbedError> {
    // A snapshot of a database that still carried the table (a restore whose
    // cleanup did not finish) must not pass those stale files on.
    // AssertSqlSafe: the table name is this module's constant.
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP TABLE IF EXISTS {EMBEDDED_FILES_TABLE}"
    )))
    .execute(&mut *conn)
    .await
    .map_err(embed_storage_err)?;

    let rows = attachment_rows(conn).await.map_err(embed_storage_err)?;
    if attachments_dir.is_none() && !rows.is_empty() {
        return Ok(None);
    }

    let mut tx = conn.begin().await.map_err(embed_storage_err)?;
    let written = match attachments_dir {
        Some(dir) => write_embedded_files(&mut tx, dir, &rows).await,
        None => create_embedded_table(&mut tx).await,
    };
    match written {
        Ok(()) => {
            tx.commit().await.map_err(embed_storage_err)?;
            Ok(Some(rows.len() as u64))
        }
        Err(err) => {
            let _ = tx.rollback().await;
            Err(err)
        }
    }
}

async fn create_embedded_table(conn: &mut SqliteConnection) -> Result<(), EmbedError> {
    sqlx::query(CREATE_EMBEDDED_FILES_TABLE)
        .execute(&mut *conn)
        .await
        .map_err(embed_storage_err)?;
    Ok(())
}

async fn write_embedded_files(
    conn: &mut SqliteConnection,
    dir: &Path,
    rows: &[AttachmentRow],
) -> Result<(), EmbedError> {
    create_embedded_table(conn).await?;
    for row in rows {
        let id = row.id;
        let body = match tokio::fs::read(dir.join(body_file_name(id))).await {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(EmbedError::Inconsistent(format!(
                    "添付 {id} の実体がありません"
                )));
            }
            Err(err) => {
                return Err(EmbedError::Failed(io_err(
                    "添付ファイルの読み取りに失敗しました",
                    err,
                )));
            }
        };
        if body.len() as i64 != row.size_bytes {
            return Err(EmbedError::Inconsistent(format!(
                "添付 {id} のサイズが記録と違います"
            )));
        }
        if sha256_hex(&body) != row.sha256 {
            return Err(EmbedError::Inconsistent(format!(
                "添付 {id} の SHA-256 が記録と違います"
            )));
        }
        insert_embedded(conn, id, KIND_BODY, &row.sha256, &body).await?;

        if !row.has_thumbnail {
            continue;
        }
        match tokio::fs::read(dir.join(thumb_file_name(id))).await {
            Ok(thumb) => {
                insert_embedded(conn, id, KIND_THUMB, &sha256_hex(&thumb), &thumb).await?;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(EmbedError::Failed(io_err(
                    "添付のサムネイルの読み取りに失敗しました",
                    err,
                )));
            }
        }
    }
    Ok(())
}

async fn insert_embedded(
    conn: &mut SqliteConnection,
    id: i64,
    kind: &str,
    sha256: &str,
    content: &[u8],
) -> Result<(), EmbedError> {
    sqlx::query(
        "INSERT INTO banto_backup_attachment_files \
         (attachment_id, kind, size_bytes, sha256, content) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(kind)
    .bind(content.len() as i64)
    .bind(sha256)
    .bind(content)
    .execute(&mut *conn)
    .await
    .map_err(embed_storage_err)?;
    Ok(())
}

fn embedded_invalid(reason: impl std::fmt::Display) -> CandidateRefusal {
    CandidateRefusal::Invalid(validation_err(format!(
        "このバックアップに含まれる添付ファイルが、データベースの内容と合いません（{reason}）"
    )))
}

/// One entry of the embedded table, without its content.
struct EmbeddedEntry {
    id: i64,
    is_thumb: bool,
    size_bytes: i64,
    sha256: String,
}

/// The embedded table's entries, each checked for a known kind and for being
/// the only one of its (id, kind).
async fn embedded_entries(
    conn: &mut SqliteConnection,
) -> Result<Vec<EmbeddedEntry>, CandidateRefusal> {
    let raw: Vec<(i64, String, i64, String)> = sqlx::query_as(
        "SELECT attachment_id, kind, size_bytes, sha256 FROM banto_backup_attachment_files \
         ORDER BY attachment_id, kind",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(|err| {
        read_failure(
            "バックアップ内の添付の一覧を読めません",
            ReadOf::CandidateTable,
            err,
        )
    })?;
    let mut entries: Vec<EmbeddedEntry> = Vec::with_capacity(raw.len());
    for (id, kind, size_bytes, sha256) in raw {
        let is_thumb = match kind.as_str() {
            KIND_BODY => false,
            KIND_THUMB => true,
            _ => {
                return Err(embedded_invalid(format!(
                    "添付 {id} に不明な種類があります"
                )))
            }
        };
        if entries
            .last()
            .is_some_and(|prev| prev.id == id && prev.is_thumb == is_thumb)
        {
            return Err(embedded_invalid(format!("添付 {id} が重複しています")));
        }
        entries.push(EmbeddedEntry {
            id,
            is_thumb,
            size_bytes,
            sha256,
        });
    }
    Ok(entries)
}

async fn embedded_content(
    conn: &mut SqliteConnection,
    entry: &EmbeddedEntry,
) -> Result<Vec<u8>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT content FROM banto_backup_attachment_files WHERE attachment_id = ? AND kind = ?",
    )
    .bind(entry.id)
    .bind(if entry.is_thumb {
        KIND_THUMB
    } else {
        KIND_BODY
    })
    .fetch_one(&mut *conn)
    .await
}

/// The embedded-files part of the restore validation (Issue #1162). Read-only.
///
/// `Ok(None)`: the candidate has no embedded table (the DB-only format).
/// `Ok(Some(n))`: it has one, and it matches the candidate's `attachments`
/// rows exactly - every row has its body with the row's size and SHA-256
/// (the content is hashed, not just the recorded value compared), no body
/// exists without a row, and a thumbnail exists only for a row that has one.
pub(super) async fn check_embedded_attachments(
    conn: &mut SqliteConnection,
) -> Result<Option<u64>, CandidateRefusal> {
    let has_table = table_exists(conn, EMBEDDED_FILES_TABLE)
        .await
        .map_err(|err| read_failure("テーブルの一覧を読めませんでした", ReadOf::File, err))?;
    if !has_table {
        return Ok(None);
    }
    let rows = attachment_rows(conn).await.map_err(|err| {
        read_failure(
            "添付ファイルの記録を読めません",
            ReadOf::CandidateTable,
            err,
        )
    })?;
    let rows: BTreeMap<i64, AttachmentRow> = rows.into_iter().map(|row| (row.id, row)).collect();
    let entries = embedded_entries(conn).await?;

    let mut bodies = 0usize;
    for entry in &entries {
        let id = entry.id;
        let Some(row) = rows.get(&id) else {
            return Err(embedded_invalid(format!(
                "添付 {id} の記録がデータベースにありません"
            )));
        };
        if entry.is_thumb {
            if !row.has_thumbnail {
                return Err(embedded_invalid(format!(
                    "添付 {id} にサムネイルの記録がありません"
                )));
            }
        } else {
            bodies += 1;
            if entry.size_bytes != row.size_bytes || entry.sha256 != row.sha256 {
                return Err(embedded_invalid(format!(
                    "添付 {id} のサイズまたは SHA-256 が記録と違います"
                )));
            }
        }
        let content = embedded_content(conn, entry).await.map_err(|err| {
            read_failure(
                "バックアップ内の添付を読めません",
                ReadOf::CandidateTable,
                err,
            )
        })?;
        if content.len() as i64 != entry.size_bytes || sha256_hex(&content) != entry.sha256 {
            return Err(embedded_invalid(format!("添付 {id} の内容が壊れています")));
        }
    }
    // Every body belongs to a distinct row (ids are unique per kind), so equal
    // counts mean every row has its body.
    if bodies != rows.len() {
        return Err(embedded_invalid(format!(
            "記録 {} 件に対して実体が {bodies} 件です",
            rows.len()
        )));
    }
    Ok(Some(bodies as u64))
}

/// How many attachment bodies the backup at `path` carries; `None` when it
/// has no embedded table (the DB-only format) or cannot be read. For the
/// list/status display only - never a substitute for the validation above.
///
/// Opened `immutable`: a backup at rest does not change, and this must not
/// leave `-wal`/`-shm` files next to every listed backup.
pub(super) async fn embedded_attachment_count(path: &Path) -> Option<u64> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false)
        .read_only(true)
        .immutable(true);
    let mut conn = SqliteConnection::connect_with(&options).await.ok()?;
    let count = async {
        if !table_exists(&mut conn, EMBEDDED_FILES_TABLE).await.ok()? {
            return None;
        }
        let bodies: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM banto_backup_attachment_files WHERE kind = 'body'",
        )
        .fetch_one(&mut conn)
        .await
        .ok()?;
        u64::try_from(bodies).ok()
    }
    .await;
    let _ = conn.close().await;
    count
}

/// Write the embedded files of the (already validated) backup at `source`
/// into the empty directory `staging`, under the names the attachments
/// service reads. Each content is hashed once more as it is written. Returns
/// the number of bodies. On an error the caller removes `staging`.
pub(super) async fn extract_embedded(source: &Path, staging: &Path) -> Result<u64, BantoError> {
    let options = SqliteConnectOptions::new()
        .filename(source)
        .create_if_missing(false)
        .read_only(true);
    let mut conn = SqliteConnection::connect_with(&options)
        .await
        .map_err(banto_storage::storage_error)?;
    let result = extract_from(&mut conn, staging).await;
    let _ = conn.close().await;
    result
}

async fn extract_from(conn: &mut SqliteConnection, staging: &Path) -> Result<u64, BantoError> {
    let entries = embedded_entries(conn)
        .await
        .map_err(CandidateRefusal::into_error)?;
    tokio::fs::create_dir_all(staging)
        .await
        .map_err(|err| io_err("添付の展開先の作成に失敗しました", err))?;
    let mut bodies = 0u64;
    for entry in &entries {
        let content = embedded_content(conn, entry)
            .await
            .map_err(banto_storage::storage_error)?;
        if content.len() as i64 != entry.size_bytes || sha256_hex(&content) != entry.sha256 {
            return Err(BantoError::Other(format!(
                "バックアップ内の添付 {} の内容が壊れています",
                entry.id
            )));
        }
        let name = if entry.is_thumb {
            thumb_file_name(entry.id)
        } else {
            bodies += 1;
            body_file_name(entry.id)
        };
        tokio::fs::write(staging.join(name), &content)
            .await
            .map_err(|err| io_err("添付の展開に失敗しました", err))?;
    }
    Ok(bodies)
}

/// Drop the embedded table from the database at `db_path` (the file a restore
/// just put in place) and give its pages back. A database without the table
/// is left untouched.
pub(super) async fn strip_embedded_table(db_path: &Path) -> Result<(), BantoError> {
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(false);
    let mut conn = SqliteConnection::connect_with(&options)
        .await
        .map_err(banto_storage::storage_error)?;
    let result = async {
        if !table_exists(&mut conn, EMBEDDED_FILES_TABLE).await? {
            return Ok(());
        }
        // AssertSqlSafe: the table name is this module's constant.
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP TABLE {EMBEDDED_FILES_TABLE}"
        )))
        .execute(&mut conn)
        .await?;
        sqlx::query("VACUUM").execute(&mut conn).await?;
        Ok::<(), sqlx::Error>(())
    }
    .await
    .map_err(banto_storage::storage_error);
    let _ = conn.close().await;
    result
}

/// Copy the directory `from` (files and sub-directories) to the new directory
/// `to`. Used only to keep the current attachments aside when they could not
/// go into the pre-restore backup.
pub(super) async fn copy_dir(from: &Path, to: &Path) -> Result<(), std::io::Error> {
    let mut pending = vec![(from.to_path_buf(), to.to_path_buf())];
    while let Some((source, target)) = pending.pop() {
        tokio::fs::create_dir_all(&target).await?;
        let mut entries = tokio::fs::read_dir(&source).await?;
        while let Some(entry) = entries.next_entry().await? {
            let destination = target.join(entry.file_name());
            if entry.file_type().await?.is_dir() {
                pending.push((entry.path(), destination));
            } else {
                tokio::fs::copy(entry.path(), destination).await?;
            }
        }
    }
    Ok(())
}

/// Whether `dir` exists and holds at least one entry.
pub(super) async fn dir_has_entries(dir: &Path) -> bool {
    match tokio::fs::read_dir(dir).await {
        Ok(mut entries) => matches!(entries.next_entry().await, Ok(Some(_))),
        Err(_) => false,
    }
}

/// The `attachments` rows of the database behind `conn` as `id ->
/// has_thumbnail` - the files that database owns in its attachments
/// directory (`{id}` always, `{id}.thumb.jpg` only when the flag is set).
pub(super) async fn attachment_ids(
    conn: &mut SqliteConnection,
) -> Result<BTreeMap<i64, bool>, sqlx::Error> {
    Ok(attachment_rows(conn)
        .await?
        .into_iter()
        .map(|row| (row.id, row.has_thumbnail))
        .collect())
}

/// [`attachment_ids`] of the database file at `db_path`, opened read-only
/// with a connection of its own. A file that does not exist owns nothing.
pub(super) async fn attachment_ids_of_file(
    db_path: &Path,
) -> Result<BTreeMap<i64, bool>, sqlx::Error> {
    if !tokio::fs::try_exists(db_path).await? {
        return Ok(BTreeMap::new());
    }
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(false)
        .read_only(true);
    let mut conn = SqliteConnection::connect_with(&options).await?;
    let ids = attachment_ids(&mut conn).await;
    let _ = conn.close().await;
    ids
}

/// The id a file name inside an attachments directory belongs to, and
/// whether it is the thumbnail: `{id}` or `{id}.thumb.jpg`, written exactly
/// the way the directory's owner writes it.
fn owner_of(name: &str) -> Option<(i64, bool)> {
    let (digits, is_thumb) = match name.strip_suffix(".thumb.jpg") {
        Some(digits) => (digits, true),
        None => (name, false),
    };
    let id: i64 = digits.parse().ok()?;
    (id.to_string() == digits).then_some((id, is_thumb))
}

/// The names of the entries of `dir` that no row in `owned` accounts for
/// (sorted): a file of another id, any other name, a sub-directory, and a
/// thumbnail of a row whose `has_thumbnail` is false (a backup does not carry
/// it either). Replacing
/// the directory would delete them with nothing holding a copy - they are in
/// no backup of this database - so a restore moves them aside first (owner
/// decision on #1164; another database's files are ruled out before that by
/// [`sqlite_neighbours`]). A directory that does not exist has none.
pub(super) async fn unowned_entries(
    dir: &Path,
    owned: &BTreeMap<i64, bool>,
) -> Result<Vec<String>, std::io::Error> {
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut unowned = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().to_string();
        let is_owned_file = entry.file_type().await?.is_file()
            && owner_of(&name).is_some_and(|(id, is_thumb)| {
                owned
                    .get(&id)
                    .is_some_and(|has_thumbnail| !is_thumb || *has_thumbnail)
            });
        if !is_owned_file {
            unowned.push(name);
        }
    }
    unowned.sort();
    Ok(unowned)
}

/// What [`sqlite_neighbours`] found next to a database file.
#[derive(Debug, Default)]
pub(super) struct SqliteNeighbours {
    /// Regular files that start with the SQLite header (sorted names).
    pub(super) databases: Vec<String>,
    /// Regular files whose first bytes could not be read, with the reason
    /// (sorted by name). Whether they are databases is unknown.
    pub(super) unreadable: Vec<(String, String)>,
}

impl SqliteNeighbours {
    pub(super) fn is_empty(&self) -> bool {
        self.databases.is_empty() && self.unreadable.is_empty()
    }
}

/// The first 16 bytes of every SQLite database file.
const SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";

/// The other SQLite databases in the folder of `db_path` (cross-review of
/// #1164, owner decision): two databases in one folder share
/// `{folder}/attachments`, and both can have a row with the same id, so no
/// look at the attachments directory can tell whose file `1` is. A restore
/// that replaces the directory is refused when this is not empty.
///
/// Looked at: the regular files directly in the folder, except the database
/// itself, its `-wal` / `-shm` / `-journal` sidecars and `*.lock` files. A
/// file counts when its first 16 bytes are the SQLite header (so a copy kept
/// under any name counts, and an empty or shorter file does not). A file that
/// cannot be opened or read is reported as `unreadable` - the caller refuses
/// on those too, since nothing says it is not a database. Sub-directories
/// (`backups/`, the attachments directory) are not entered.
pub(super) async fn sqlite_neighbours(db_path: &Path) -> Result<SqliteNeighbours, std::io::Error> {
    use tokio::io::AsyncReadExt;

    let folder = match db_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let own = db_path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let same_name = |a: &str, b: &str| {
        if cfg!(windows) {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    let is_own = |name: &str| {
        same_name(name, &own)
            || ["-wal", "-shm", "-journal"]
                .iter()
                .any(|suffix| same_name(name, &format!("{own}{suffix}")))
            || name.ends_with(".lock")
    };

    let mut found = SqliteNeighbours::default();
    let mut entries = match tokio::fs::read_dir(folder).await {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(found),
        Err(err) => return Err(err),
    };
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_own(&name) {
            continue;
        }
        // Follows links: a link to a database is a database in this folder.
        match tokio::fs::metadata(entry.path()).await {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => continue,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => {
                found.unreadable.push((name, err.to_string()));
                continue;
            }
        }
        let header = async {
            let mut file = tokio::fs::File::open(entry.path()).await?;
            let mut header = Vec::with_capacity(SQLITE_HEADER.len());
            (&mut file)
                .take(SQLITE_HEADER.len() as u64)
                .read_to_end(&mut header)
                .await?;
            Ok::<_, std::io::Error>(header)
        }
        .await;
        match header {
            Ok(header) if header == SQLITE_HEADER => found.databases.push(name),
            Ok(_) => {}
            // Gone between the listing and the read.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => found.unreadable.push((name, err.to_string())),
        }
    }
    found.databases.sort();
    found.unreadable.sort();
    Ok(found)
}

/// Whether the database file at `db_path` carries the embedded table - true
/// only for a database a restore put in place and has not cleaned up yet.
pub(super) async fn has_embedded_table(db_path: &Path) -> Result<bool, sqlx::Error> {
    if !tokio::fs::try_exists(db_path).await? {
        return Ok(false);
    }
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(false)
        .read_only(true);
    let mut conn = SqliteConnection::connect_with(&options).await?;
    let found = table_exists(&mut conn, EMBEDDED_FILES_TABLE).await;
    let _ = conn.close().await;
    found
}
