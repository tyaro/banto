//! Offline safety copy before a future switch (postgresql-operations-design §5).
//! Operators must stop writers and prevent new sessions throughout. A checked
//! snapshot does not grant permission to activate a database.
use super::{
    restore::{attachment_dir, record},
    space,
    trial::Attempt,
    Probe, Result, Target,
};
use crate::backup::postgres::{
    restore_directory_id, CompletedBackup, PostgresBackup, RestoreCheck, VerifiedAttachments,
};
use sqlx::{
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
    PgConnection,
};
use std::{fs, path::Path, time::Duration};
use tokio::time::timeout;

const SOURCE: &str =
    "現行 DB 名と BANTO_DB を確認してください。同一のローカルクラスタ内の別 DB を指定してください";
const BUSY: &str = "現行 DB と候補 DB の接続・未完了の準備済みトランザクションを確認してください";
const DIR: &str = "退避用に独立した空の非公開フォルダーを用意してください";
const FAILED: &str =
    "退避または再照合が完了しませんでした。切替を中止し、退避先と運用記録を確認してください";

pub struct Safeguard<'a> {
    pub current: &'a str,
    pub url: &'a str,
    pub current_files: Option<&'a Path>,
    pub candidate_files: Option<&'a Path>,
    pub journal: &'a Path,
    pub data: &'a Path,
    pub destination: &'a Path,
    pub bin: &'a Path,
    pub passfile: &'a Path,
}

impl Safeguard<'_> {
    pub async fn run(
        &self,
        target: &Target<'_>,
        password: &str,
        check: &RestoreCheck<'_>,
        set: &CompletedBackup,
    ) -> Result<CompletedBackup> {
        if !self.url.starts_with("postgres://") && !self.url.starts_with("postgresql://") {
            return Err(SOURCE);
        }
        let options: PgConnectOptions = self.url.parse().map_err(|_| SOURCE)?;
        if self.current == target.database
            || matches!(self.current, "postgres" | "template0" | "template1")
            || options.get_database() != Some(self.current)
            || options.get_host() != "127.0.0.1"
            || options.get_port() != target.port
            || options.get_socket().is_some()
            || options.get_options().is_some()
            || !matches!(options.get_ssl_mode(), PgSslMode::Disable)
            || [self.current, options.get_username()].iter().any(|s| {
                s.is_empty()
                    || s.len() > 63
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            })
        {
            return Err(SOURCE);
        }
        let source = Target {
            database: self.current,
            role: options.get_username(),
            port: target.port,
            major: target.major,
        };
        let dir = space::folder(self.destination)?;
        let logs = space::folder(self.journal)?;
        let mut roots = vec![
            dir.clone(),
            logs.clone(),
            space::folder(self.data)?,
            space::folder(check.destination)?,
        ];
        for path in [self.current_files, self.candidate_files]
            .into_iter()
            .flatten()
        {
            roots.push(space::folder(path)?);
        }
        if roots
            .iter()
            .enumerate()
            .any(|(i, p)| roots[..i].iter().any(|q| space::overlaps(p, q)))
            || fs::read_dir(&dir).map_err(|_| DIR)?.next().is_some()
            || space::overlaps(&dir, &space::folder(self.bin)?)
        {
            return Err(DIR);
        }
        let current_files = self
            .current_files
            .map(|p| attachment_dir(&source, p))
            .transpose()?;
        let candidate_files = self
            .candidate_files
            .map(|p| attachment_dir(target, p))
            .transpose()?;
        let (_, _, _, files) = check.open_restore(set.id).await.map_err(|_| FAILED)?;
        let (db, mut guard) = target.connect_checked(password, Probe::Candidate).await?;
        space::verify_cluster(&db, self.data)?;
        let candidate = Attempt::new(
            target,
            &db,
            set,
            files.manifest_sha256(),
            self.data,
            self.candidate_files,
        )?;
        candidate.verify_candidate(&logs, self.current)?;
        let oid = idle(&mut guard, self.current).await?;
        verify_pair(&mut guard, check, &files, candidate_files.as_deref()).await?;
        let mut opts = fs::File::options();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut log = opts
            .write(true)
            .create_new(true)
            .open(dir.join("cutover.log"))
            .map_err(|_| DIR)?;
        let started = serde_json::json!({
            "candidate": candidate,
            "current": self.current,
            "current_oid": oid,
            "role": source.role,
            "current_root": self.current_files.map(space::folder).transpose()?.as_deref().map(restore_directory_id),
            "database_id": check.database_id.to_string()
        });
        record(&mut log, &format!("started safeguard-v1 {started}"))?;
        let backup = PostgresBackup {
            pool: PgPoolOptions::new()
                .max_connections(1)
                .connect_lazy_with(options),
            bin_dir: self.bin.into(),
            passfile: self.passfile.into(),
            destination: self.destination.into(),
            attachments: current_files,
            app_id: check.app_id.into(),
            app_version: check.app_version.into(),
            database_id: check.database_id,
            max_bytes: check.max_bytes,
            timeout: Duration::from_secs(3600),
        };
        let mut stage = "incomplete backup";
        let result = async {
            if idle(&mut guard, self.current).await? != oid {
                return Err(SOURCE);
            }
            let saved = backup.create().await.map_err(|_| FAILED)?;
            stage = "incomplete verification";
            record(&mut log, &format!("saved {}", saved.id))?;
            let safety = RestoreCheck {
                destination: self.destination,
                ..*check
            };
            let (_, _, _, copy) = safety.open_restore(saved.id).await.map_err(|_| FAILED)?;
            stage = "incomplete candidate";
            verify_pair(&mut guard, check, &files, candidate_files.as_deref()).await?;
            candidate.verify_candidate(&logs, self.current)?;
            if idle(&mut guard, self.current).await? != oid {
                return Err(SOURCE);
            }
            record(
                &mut log,
                &format!("safeguard_verified {} {}", saved.id, copy.manifest_sha256()),
            )?;
            Ok(saved)
        }
        .await;
        if result.is_err() {
            record(&mut log, stage)?;
        }
        result
    }
}

async fn idle(conn: &mut PgConnection, current: &str) -> Result<i64> {
    // A prepared transaction may commit even after its session has gone away.
    let query = sqlx::query_scalar(
        "SELECT oid::bigint FROM pg_catalog.pg_database WHERE datname=$1 AND NOT datistemplate
          AND NOT EXISTS (SELECT FROM pg_catalog.pg_stat_activity WHERE datname IN ($1,current_database()) AND pid<>pg_backend_pid())
          AND NOT EXISTS (SELECT FROM pg_catalog.pg_prepared_xacts WHERE database IN ($1,current_database()))",
    )
    .bind(current);
    timeout(Duration::from_secs(10), query.fetch_one(conn))
        .await
        .map_err(|_| BUSY)?
        .map_err(|_| BUSY)
}

async fn verify_pair(
    conn: &mut PgConnection,
    check: &RestoreCheck<'_>,
    files: &VerifiedAttachments,
    path: Option<&Path>,
) -> Result<()> {
    timeout(Duration::from_secs(3600), async {
        let history: Vec<(i64, Vec<u8>, bool)> = sqlx::query_as(
            "SELECT version,checksum,success FROM public._sqlx_migrations ORDER BY version",
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(|_| FAILED)?;
        if history != check.migrations {
            return Err(FAILED);
        }
        files
            .verify_restored(conn, path)
            .await
            .map_err(|_| "候補 DB と添付の再照合に失敗しました。切替を中止してください")
    })
    .await
    .map_err(|_| FAILED)?
}
