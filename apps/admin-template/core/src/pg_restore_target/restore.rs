//! Local operator only (postgresql-operations-design §5). No cutover or cleanup.
use super::{space, trial::Attempt, Result, Target, VerifiedTrial};
use crate::backup::postgres::{CompletedBackup, RestoreCheck};
use std::{
    fs::File,
    io::Write,
    path::Path,
    process::Stdio,
    time::{Duration, SystemTime},
};
use tokio::{process::Command, time::timeout};

pub struct IsolatedRestore<'a> {
    pub inspected: &'a super::CheckedDatabase,
    pub bin: &'a Path,
    pub passfile: &'a Path,
    pub journal: &'a Path,
    pub data: &'a Path,
    pub budget: u64,
    pub attachments: Option<&'a Path>,
}

const JOURNAL: &str =
    "運用記録を作成できません。以前の記録を確認し、新しい専用フォルダーを指定してください";
const FAILED: &str =
    "隔離復元が完了しませんでした。復元先を使用せず、DB と運用記録を確認してください";

pub(super) fn record(file: &mut File, status: &str) -> Result<()> {
    let time = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|_| JOURNAL)?;
    writeln!(file, "{} {status}", time.as_secs())
        .and_then(|_| file.sync_all())
        .map_err(|_| JOURNAL)
}

impl IsolatedRestore<'_> {
    pub async fn run(
        &self,
        target: &Target<'_>,
        password: &str,
        check: &RestoreCheck<'_>,
        set: &CompletedBackup,
    ) -> Result<()> {
        self.run_with_trial(target, password, check, set, None)
            .await
    }

    /// A confirmed trial allows a fresh restore only. No application launch or switch.
    pub async fn run_with_trial(
        &self,
        target: &Target<'_>,
        password: &str,
        check: &RestoreCheck<'_>,
        set: &CompletedBackup,
        trial: Option<&VerifiedTrial<'_>>,
    ) -> Result<()> {
        let dir = space::folder(self.journal)?;
        for path in [
            Some(self.data),
            Some(check.destination),
            self.attachments,
            Some(self.bin),
        ]
        .into_iter()
        .flatten()
        {
            if space::overlaps(&dir, &space::folder(path)?) {
                return Err(JOURNAL);
            }
        }
        if !self.passfile.is_absolute()
            || !std::fs::symlink_metadata(self.passfile).is_ok_and(|m| m.is_file())
        {
            return Err("復元専用のパスワードファイルを確認してください");
        }
        let command = || {
            let mut cmd = Command::new(
                self.bin
                    .join(format!("pg_restore{}", std::env::consts::EXE_SUFFIX)),
            );
            cmd.env_clear()
                .env("LC_ALL", "C")
                .kill_on_drop(true)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            if let Some(root) = std::env::var_os("SystemRoot") {
                cmd.env("SystemRoot", root);
            }
            cmd
        };
        const VERSION: &str = "pg_restore の実行権限とメジャー版を確認してください";
        let v = timeout(
            Duration::from_secs(10),
            command().arg("--version").stdout(Stdio::piped()).output(),
        )
        .await
        .map_err(|_| VERSION)?
        .map_err(|_| VERSION)?;
        if !v.status.success()
            || String::from_utf8_lossy(&v.stdout)
                .split_whitespace()
                .nth(2)
                .and_then(|s| s.split('.').next()?.parse().ok())
                != Some(target.major)
            || check.postgres_major != target.major
        {
            return Err(VERSION);
        }
        let (verified, sizes, dump, attachments) = check
            .open_restore(set.id)
            .await
            .map_err(|_| "隔離コピーの再検査に失敗しました")?;
        if verified.attachment_count != set.attachment_count
            || verified.payload_bytes != set.payload_bytes
        {
            return Err("隔離コピーの情報が変わりました");
        }
        let files = match verified.attachment_count {
            Some(_) => Some((
                self.attachments.ok_or("添付先が必要です")?,
                sizes.as_slice(),
            )),
            None => None,
        };
        let destination = files
            .map(|(root, _)| attachment_dir(target, root))
            .transpose()?;
        // Hold the session lock through the post-restore check. A second
        // invocation must see either this connection or a populated database.
        let (db, mut guard) = target
            .connect_checked(password, super::Probe::Restore)
            .await?;
        if &db != self.inspected {
            return Err("検査後に復元先 DB またはサーバーが変わりました");
        }
        db.check_space(self.data, self.budget, files, check.destination)?;
        let attempt = Attempt::new(
            target,
            &db,
            set,
            attachments.manifest_sha256(),
            self.data,
            files.map(|(p, _)| p),
        )?;
        let started = attempt.start(&dir, trial, files.map(|(p, _)| p))?;
        let mut options = File::options();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut log = options
            .write(true)
            .create_new(true)
            .open(dir.join("restore.log"))
            .map_err(|_| JOURNAL)?;
        record(&mut log, &started)?;
        let mut failure = "incomplete pg_restore";
        let restore = async {
            let status = command()
                .env("PGPASSFILE", self.passfile)
                .env("PGSSLMODE", "disable")
                .args([
                    "--format=custom",
                    "--no-password",
                    "--exit-on-error",
                    "--single-transaction",
                    "--no-owner",
                    "--no-privileges",
                    "--no-tablespaces",
                    "--host=127.0.0.1",
                ])
                .arg(format!("--port={}", target.port))
                .arg(format!("--username={}", target.role))
                .arg(format!("--dbname={}", target.database))
                .stdin(Stdio::from(dump))
                .status()
                .await
                .map_err(|_| FAILED)?;
            if !status.success() {
                return Err(FAILED);
            }
            failure = "incomplete migrations";
            let history: Vec<(i64, Vec<u8>, bool)> = sqlx::query_as(
                "SELECT version,checksum,success FROM public._sqlx_migrations ORDER BY version",
            )
            .fetch_all(&mut guard)
            .await
            .map_err(|_| FAILED)?;
            if history != check.migrations {
                return Err(FAILED);
            }
            failure = "incomplete attachments";
            attachments.restore(&mut guard, destination.as_deref()).await.map_err(|_| {
                "DB 復元後の添付照合または配置に失敗しました。復元先を使用せず、保管元と添付先を確認してください"
            })?;
            Ok(())
        };
        let result = timeout(Duration::from_secs(3600), restore)
            .await
            .unwrap_or(Err(FAILED));
        record(
            &mut log,
            if result.is_ok() {
                attempt.success()
            } else {
                failure
            },
        )
        .map_err(|_| "結果の記録に失敗しました。再実行せず、隔離 DB を確認してください")?;
        result
    }
}

pub(super) fn attachment_dir(target: &Target<'_>, root: &Path) -> Result<std::path::PathBuf> {
    let url = format!("postgres://127.0.0.1:{}/{}", target.port, target.database);
    banto_attachments::base_dir_for_target(&url, true, Some(root))
        .map_err(|_| "復元先の添付フォルダーを決定できません")
}
