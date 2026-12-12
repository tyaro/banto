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
        let (history, partial_count, history_unavailable) = match &self.pg_jobs.backend {
            Some(backend) => {
                match tokio::time::timeout(std::time::Duration::from_secs(5), backend.history())
                    .await
                {
                    Ok(Ok((history, count))) => (history, count, false),
                    _ => (vec![], 0, true),
                }
            }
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
    pub async fn finish(mut self, success: bool) {
        #[cfg(feature = "postgres")]
        if success {
            if let Some(worker) = &self.jobs.backend {
                if worker.finish_index(self.id).await.is_err() {
                    return;
                }
            }
        }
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
