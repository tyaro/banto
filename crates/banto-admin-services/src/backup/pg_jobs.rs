//! Process-local admission and lifecycle for PostgreSQL backups. Clones of
//! one BackupService (including different listeners) share this state.
//! The database advisory lock still protects against other processes.
use super::BackupService;
use banto_core::BantoError;
use serde::Serialize;
use tokio::sync::watch;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    pub id: String,
    pub phase: Phase,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Preparing,
    Dumping,
    Attachments,
    Checking,
    Completed,
    Failed,
    Interrupted,
    AuditUnconfirmed,
}

impl Phase {
    fn active(self) -> bool {
        matches!(
            self,
            Self::Preparing | Self::Dumping | Self::Attachments | Self::Checking
        )
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub finished_utc: String,
    pub attachment_count: Option<u64>,
    pub payload_bytes: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub available: bool,
    pub history_unavailable: bool,
    pub operation: Option<Operation>,
    pub history: Vec<HistoryEntry>,
    /// Staging directories, including any in-flight writes by other processes.
    /// Never consider these complete or automatically remove them.
    pub partial_count: usize,
}

#[derive(Default)]
struct State {
    stopping: bool,
    latest: Option<Operation>,
}

#[derive(Clone)]
pub(super) struct Jobs {
    cancel: watch::Sender<bool>,
    #[cfg(feature = "postgres")]
    backend: Option<std::sync::Arc<super::postgres::PostgresBackup>>,
    state: watch::Sender<State>,
}
impl Default for Jobs {
    fn default() -> Self {
        Self {
            cancel: watch::channel(false).0,
            #[cfg(feature = "postgres")]
            backend: None,
            state: watch::channel(State::default()).0,
        }
    }
}

fn unavailable() -> BantoError {
    BantoError::BadRequest("PostgreSQL バックアップは利用できません".into())
}

impl Jobs {
    fn configured(&self) -> bool {
        #[cfg(feature = "postgres")]
        {
            self.backend.is_some()
        }
        #[cfg(not(feature = "postgres"))]
        {
            false
        }
    }
    /// The history as a screen reads it, within a time limit: `None` when
    /// PostgreSQL backup is not configured, `Some(None)` when it cannot be read.
    #[cfg(feature = "postgres")]
    async fn read_history(&self) -> Option<Option<(Vec<HistoryEntry>, usize)>> {
        let backend = self.backend.as_ref()?;
        Some(
            tokio::time::timeout(std::time::Duration::from_secs(5), backend.history())
                .await
                .ok()
                .and_then(Result::ok),
        )
    }
    /// `None` when PostgreSQL backups cannot be taken here; otherwise the
    /// completed sets, newest first, or `Some(None)` when they cannot be read.
    #[cfg(feature = "postgres")]
    pub(super) async fn sets_for_reminder(&self) -> Option<Option<Vec<HistoryEntry>>> {
        if self.state.borrow().stopping {
            return None;
        }
        Some(self.read_history().await?.map(|(history, _)| history))
    }
    /// The completed sets, newest first; `None` when they cannot be read.
    #[cfg(feature = "postgres")]
    pub(super) async fn history(&self) -> Option<Vec<HistoryEntry>> {
        let (history, _) = self.backend.as_ref()?.history().await.ok()?;
        Some(history)
    }
    fn reserve(&self) -> Result<Job, BantoError> {
        let id = Uuid::new_v4();
        let mut result = Err(unavailable());
        self.state.send_if_modified(|state| {
            if state.stopping {
                return false;
            }
            if let Some(current) = state.latest.as_ref().filter(|o| o.phase.active()) {
                result = Err(BantoError::Conflict {
                    message: "バックアップを実行中です".into(),
                    current: Some(serde_json::json!({"id":current.id})),
                });
                return false;
            }
            state.latest = Some(Operation {
                id: id.to_string(),
                phase: Phase::Preparing,
            });
            result = Ok(Job {
                jobs: self.clone(),
                id,
                finished: false,
            });
            true
        });
        result
    }
}

impl BackupService {
    /// Startup-only. Attach the worker to this service's own pool.
    #[cfg(feature = "postgres")]
    pub async fn with_postgres_backup(
        mut self,
        mut backend: super::postgres::PostgresBackup,
    ) -> Result<Self, BantoError> {
        let banto_storage::Db::Postgres(pool) = &self.db else {
            return Err(unavailable());
        };
        backend.pool = pool.clone();
        backend.validate().await?;
        self.pg_jobs = Jobs {
            backend: Some(std::sync::Arc::new(backend)),
            ..Jobs::default()
        };
        Ok(self)
    }

    pub async fn postgres_status(&self) -> Result<Status, BantoError> {
        // Read the phase first. A completion reported here must already
        // have published its index before the directory scan starts.
        let operation = self.pg_jobs.state.borrow().latest.clone();
        #[cfg(feature = "postgres")]
        let (history, partial_count, history_unavailable) = match self.pg_jobs.read_history().await
        {
            Some(Some((history, count))) => (history, count, false),
            Some(None) => (vec![], 0, true),
            None => (vec![], 0, false),
        };
        #[cfg(not(feature = "postgres"))]
        let (history, partial_count, history_unavailable) = (vec![], 0, false);
        let state = self.pg_jobs.state.borrow();
        Ok(Status {
            available: self.pg_jobs.configured() && !state.stopping,
            history_unavailable,
            operation,
            history,
            partial_count,
        })
    }

    /// Delete one completed set, named by the id the history shows (Issue
    /// #1331), and answer its payload size. A backup that is running does not
    /// stand in the way: it writes a set of its own.
    pub async fn delete_postgres_backup(&self, id: &str) -> Result<u64, BantoError> {
        if !self.pg_jobs.configured() {
            return Err(unavailable());
        }
        let _guard = self.delete_guard().await?;
        self.delete_postgres_set(id).await
    }

    /// [`delete_postgres_backup`](Self::delete_postgres_backup), for a caller
    /// that holds the `DeleteGuard`.
    pub(super) async fn delete_postgres_set(&self, id: &str) -> Result<u64, BantoError> {
        #[cfg(feature = "postgres")]
        if let Some(backend) = &self.pg_jobs.backend {
            // The canonical spelling only: it goes into the audit row.
            let Some(parsed) = Uuid::try_parse(id)
                .ok()
                .filter(|parsed| parsed.to_string() == id)
            else {
                return Err(BantoError::Validation {
                    field_errors: vec![banto_core::FieldError {
                        field: "id".into(),
                        message: "不正な保管 ID です".into(),
                    }],
                });
            };
            let result = backend.delete(parsed).await;
            // Once the set is gone, the last job must not go on naming it:
            // the screen would report its completion as unconfirmed.
            if matches!(
                tokio::fs::try_exists(backend.destination.join(id)).await,
                Ok(false)
            ) {
                self.pg_jobs.state.send_if_modified(|state| {
                    let deleted = state
                        .latest
                        .as_ref()
                        .is_some_and(|op| op.id == id && !op.phase.active());
                    if deleted {
                        state.latest = None;
                    }
                    deleted
                });
            }
            return result;
        }
        #[cfg(not(feature = "postgres"))]
        let _ = id;
        Err(unavailable())
    }

    pub fn reserve_postgres_backup(&self) -> Result<Job, BantoError> {
        if !self.pg_jobs.configured() {
            return Err(unavailable());
        }
        self.pg_jobs.reserve()
    }

    /// Close admission before the listener stops, including clones of this handle.
    pub fn stop_postgres_backups(&self) {
        self.pg_jobs.state.send_modify(|s| s.stopping = true);
        self.pg_jobs.cancel.send_replace(true);
    }

    /// Has [`stop_postgres_backups`](Self::stop_postgres_backups) been called?
    pub fn postgres_backups_stopping(&self) -> bool {
        self.pg_jobs.state.borrow().stopping
    }

    /// Wait through the final audit write. The owner controls its shutdown deadline.
    pub async fn drain_postgres_backups(&self) {
        let mut rx = self.pg_jobs.state.subscribe();
        let _ = rx
            .wait_for(|s| !s.latest.as_ref().is_some_and(|o| o.phase.active()))
            .await;
    }
}

pub struct Job {
    jobs: Jobs,
    id: Uuid,
    finished: bool,
}

impl Job {
    pub fn id(&self) -> String {
        self.id.to_string()
    }
    fn phase(&self, phase: Phase) {
        self.jobs.state.send_modify(|state| {
            if let Some(op) = &mut state.latest {
                op.phase = phase;
            }
        });
    }
    pub async fn run(&self) -> Result<(u64, Option<u64>), BantoError> {
        #[cfg(feature = "postgres")]
        if let Some(worker) = &self.jobs.backend {
            let done = worker
                .create_with_id(self.id, &|p| self.phase(p), self.jobs.cancel.subscribe())
                .await?;
            return Ok((done.payload_bytes, done.attachment_count));
        }
        Err(unavailable())
    }
    pub fn audit_unconfirmed(mut self) {
        self.phase(Phase::AuditUnconfirmed);
        self.finished = true;
    }
    pub async fn finish(self, success: bool) {
        self.finish_with(success, async {}).await;
    }

    /// [`finish`](Self::finish), running `published` once the new set is in
    /// the history and before the job counts as over: no other run starts and
    /// `drain_postgres_backups` waits meanwhile. Not run when the run failed
    /// or the set could not be put in the history.
    pub async fn finish_with(
        mut self,
        success: bool,
        published: impl std::future::Future<Output = ()>,
    ) {
        #[cfg(feature = "postgres")]
        if success {
            if let Some(worker) = &self.jobs.backend {
                if worker.finish_index(self.id).await.is_err() {
                    return;
                }
            }
            published.await;
        }
        // Without the backend there is nothing to clean up after.
        #[cfg(not(feature = "postgres"))]
        drop(published);
        self.phase(if success {
            Phase::Completed
        } else {
            Phase::Failed
        });
        self.finished = true;
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if !self.finished {
            self.phase(Phase::Interrupted);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One hand-made set, as far as the history reads it.
    #[cfg(feature = "postgres")]
    fn set(root: &std::path::Path, id: Uuid, database_id: Uuid) -> std::path::PathBuf {
        let dir = root.join(id.to_string());
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join(format!("{id}.dump")), b"PGDMP").unwrap();
        std::fs::write(dir.join("manifest.json"), b"{}").unwrap();
        let index = serde_json::json!({"id":id.to_string(),"app_id":"test",
            "database_id":database_id.to_string(),"finished_utc":"2026-12-13 01:02:03",
            "attachment_count":null,"payload_bytes":5});
        std::fs::write(dir.join("history.json"), index.to_string()).unwrap();
        dir
    }

    /// Deleting reads and renames folders only: without the lock taken around
    /// it, the pool never connects.
    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn postgres_delete_takes_only_what_the_history_shows() {
        use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("sets");
        std::fs::create_dir(&root).unwrap();
        let passfile = dir.path().join("pgpass");
        std::fs::write(&passfile, b"").unwrap();
        let pool = PgPoolOptions::new().connect_lazy_with(
            PgConnectOptions::new()
                .host("127.0.0.1")
                .database("banto")
                .username("banto")
                .ssl_mode(PgSslMode::Disable),
        );
        let database_id = Uuid::from_u128(1);
        let service =
            BackupService::new("unused".into(), banto_storage::Db::Postgres(pool.clone()))
                .with_postgres_backup(super::super::postgres::PostgresBackup {
                    pool,
                    bin_dir: dir.path().to_path_buf(),
                    passfile,
                    destination: root.clone(),
                    attachments: None,
                    app_id: "test".into(),
                    app_version: "1".into(),
                    database_id,
                    max_bytes: 100,
                    timeout: std::time::Duration::from_secs(5),
                })
                .await
                .unwrap();

        let [target, kept, foreign, pending, unknown] = [2, 3, 4, 5, 6].map(Uuid::from_u128);
        set(&root, target, database_id);
        let kept_dir = set(&root, kept, database_id);
        let foreign_dir = set(&root, foreign, Uuid::from_u128(9));
        let pending_dir = set(&root, pending, database_id);
        std::fs::write(pending_dir.join("history.pending"), b"").unwrap();
        let unknown_dir = root.join(unknown.to_string());
        std::fs::create_dir(&unknown_dir).unwrap();
        std::fs::write(unknown_dir.join("notes.txt"), b"mine").unwrap();

        for id in [foreign, pending, unknown, Uuid::from_u128(7)] {
            assert!(
                matches!(
                    service.delete_postgres_set(&id.to_string()).await,
                    Err(BantoError::NotFound { .. })
                ),
                "{id}"
            );
        }
        for id in [
            "..".to_string(),
            format!("../sets/{target}"),
            target.simple().to_string(),
            "00000000-0000-0000-0000-00000000000A".to_string(),
        ] {
            assert!(
                matches!(
                    service.delete_postgres_set(&id).await,
                    Err(BantoError::Validation { .. })
                ),
                "{id}"
            );
        }

        // The last job named the set; once it is gone, nothing names it.
        service.pg_jobs.state.send_modify(|state| {
            state.latest = Some(Operation {
                id: target.to_string(),
                phase: Phase::Completed,
            })
        });
        // A running backup does not stand in the way.
        assert_eq!(
            service
                .delete_postgres_set(&target.to_string())
                .await
                .unwrap(),
            5
        );
        let status = service.postgres_status().await.unwrap();
        assert!(status.operation.is_none());
        assert_eq!(status.history.len(), 1);
        assert_eq!(status.history[0].id, kept.to_string());
        // Only the pending set counts as incomplete: nothing of the target is left.
        assert_eq!(status.partial_count, 1);
        assert!(!root.join(target.to_string()).exists());
        assert!(!root.join(format!(".{target}.partial")).exists());
        for dir in [kept_dir, foreign_dir, pending_dir, unknown_dir] {
            assert!(dir.exists(), "{dir:?}");
        }
    }
    /// Hand-made sets: the pool never connects.
    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn postgres_retention_takes_only_older_sets_of_the_history() {
        use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("sets");
        std::fs::create_dir(&root).unwrap();
        let passfile = dir.path().join("pgpass");
        std::fs::write(&passfile, b"").unwrap();
        let pool = PgPoolOptions::new().connect_lazy_with(
            PgConnectOptions::new()
                .host("127.0.0.1")
                .database("banto")
                .username("banto")
                .ssl_mode(PgSslMode::Disable),
        );
        let database_id = Uuid::from_u128(1);
        let service =
            BackupService::new("unused".into(), banto_storage::Db::Postgres(pool.clone()))
                .with_postgres_backup(super::super::postgres::PostgresBackup {
                    pool,
                    bin_dir: dir.path().to_path_buf(),
                    passfile,
                    destination: root.clone(),
                    attachments: None,
                    app_id: "test".into(),
                    app_version: "1".into(),
                    database_id,
                    max_bytes: 100,
                    timeout: std::time::Duration::from_secs(5),
                })
                .await
                .unwrap();

        // Every set has the same finish time but `newer`, which is dated
        // after the one just created (a clock that went back).
        let [first, second, created, newer, foreign, pending] =
            [2, 3, 4, 5, 6, 7].map(Uuid::from_u128);
        for id in [first, second, created] {
            set(&root, id, database_id);
        }
        let newer_index = set(&root, newer, database_id).join("history.json");
        let index = std::fs::read_to_string(&newer_index)
            .unwrap()
            .replace("2026-12-13", "2027-01-01");
        std::fs::write(&newer_index, index).unwrap();
        set(&root, foreign, Uuid::from_u128(9));
        std::fs::write(
            set(&root, pending, database_id).join("history.pending"),
            b"",
        )
        .unwrap();

        let expired = async |created: Uuid, keep: u32| {
            service
                .expired_postgres_sets(&created.to_string(), keep)
                .await
        };
        // `newer` takes a place but is not deleted: another process may just
        // have made it.
        let older = vec![second.to_string(), first.to_string()];
        assert_eq!(expired(created, 1).await.unwrap(), older);
        assert_eq!(expired(created, 2).await.unwrap(), older);
        assert_eq!(expired(created, 3).await.unwrap(), older[..1]);
        assert!(expired(created, 4).await.unwrap().is_empty());
        // A set that is not in the history: nothing is taken.
        for missing in [pending, foreign, Uuid::from_u128(8)] {
            assert!(expired(missing, 1).await.is_none());
        }
        // Stopping: no further one is taken.
        service.stop_postgres_backups();
        assert!(expired(created, 1).await.is_none());
    }

    /// Issue #1356. Hand-made sets: the pool never connects, so the days come
    /// from the history alone.
    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn postgres_reminder_takes_the_newest_set_and_tells_unreadable_from_none() {
        use banto_core::datetime::system_time_from_iso_datetime;
        use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgSslMode};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("sets");
        std::fs::create_dir(&root).unwrap();
        let passfile = dir.path().join("pgpass");
        std::fs::write(&passfile, b"").unwrap();
        let pool = PgPoolOptions::new().connect_lazy_with(
            PgConnectOptions::new()
                .host("127.0.0.1")
                .database("banto")
                .username("banto")
                .ssl_mode(PgSslMode::Disable),
        );
        let database_id = Uuid::from_u128(1);
        let bare = BackupService::new("unused".into(), banto_storage::Db::Postgres(pool.clone()));
        let now = system_time_from_iso_datetime("2026-12-20 01:02:03").unwrap();

        // Not configured: nothing is told.
        let status = bare.reminder_status_at(now, 1).await.unwrap();
        assert!(!status.available && !status.history_unavailable && !status.due);
        assert!(status.last_backup_at.is_none());

        let service = bare
            .with_postgres_backup(super::super::postgres::PostgresBackup {
                pool,
                bin_dir: dir.path().to_path_buf(),
                passfile,
                destination: root.clone(),
                attachments: None,
                app_id: "test".into(),
                app_version: "1".into(),
                database_id,
                max_bytes: 100,
                timeout: std::time::Duration::from_secs(5),
            })
            .await
            .unwrap();
        set(&root, Uuid::from_u128(2), database_id);
        let newer = set(&root, Uuid::from_u128(3), database_id).join("history.json");
        let index = std::fs::read_to_string(&newer)
            .unwrap()
            .replace("2026-12-13", "2026-12-15");
        std::fs::write(&newer, index).unwrap();
        // Another database's set does not count.
        let foreign = set(&root, Uuid::from_u128(4), Uuid::from_u128(9)).join("history.json");
        let index = std::fs::read_to_string(&foreign)
            .unwrap()
            .replace("2026-12-13", "2026-12-19");
        std::fs::write(&foreign, index).unwrap();

        let status = service.reminder_status_at(now, 5).await.unwrap();
        assert_eq!(
            status.last_backup_at.as_deref(),
            Some("2026-12-15 01:02:03")
        );
        assert_eq!(status.elapsed_days, Some(5));
        assert!(status.available && status.due);
        assert!(!service.reminder_status_at(now, 6).await.unwrap().due);

        // A history that cannot be read is not "no backup".
        std::fs::remove_dir_all(&root).unwrap();
        let status = service.reminder_status_at(now, 1).await.unwrap();
        assert!(status.available && status.history_unavailable && !status.due);
        assert!(status.last_backup_at.is_none() && status.elapsed_days.is_none());
    }

    #[tokio::test]
    async fn clones_share_conflict_and_interrupted_worker_releases_slot() {
        let jobs = Jobs::default();
        let first = jobs.reserve().unwrap();
        let Err(BantoError::Conflict {
            current: Some(active),
            ..
        }) = jobs.clone().reserve()
        else {
            panic!("expected conflict")
        };
        assert_eq!(active["id"], first.id());
        drop(first);
        assert_eq!(
            jobs.state.borrow().latest.as_ref().unwrap().phase,
            Phase::Interrupted
        );
        let next = jobs.reserve().unwrap();
        jobs.state.send_modify(|s| s.stopping = true);
        assert!(jobs.reserve().is_err());
        next.finish(true).await;
        assert_eq!(
            jobs.state.borrow().latest.as_ref().unwrap().phase,
            Phase::Completed
        );
    }
}
