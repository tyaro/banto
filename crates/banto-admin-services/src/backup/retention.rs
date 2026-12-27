//! Which backups the configured number does not keep (Issue #1331). Deciding
//! only: the caller deletes them one by one through the same checks as a
//! delete by hand, and records each. Whatever cannot be told for sure is kept.

use super::{file_version, listed_metadata, BackupService};
use crate::settings::SettingsService;
use std::time::SystemTime;

/// What to delete after one backup was created, oldest first.
#[derive(Debug)]
pub struct RetentionPlan {
    /// The configured number, the new backup included.
    pub keep: u32,
    pub targets: Vec<RetentionTarget>,
}

#[derive(Debug)]
pub struct RetentionTarget {
    /// The file name (SQLite) or the set's id (PostgreSQL).
    pub name: String,
    /// SQLite only: [`super::BackupInfo::version`], for [`BackupService::delete`].
    pub version: Option<String>,
}

/// Is `file_name` one that [`BackupService::create`] gives:
/// `banto-YYYYMMDD-HHMMSS(-N)?.sqlite3`, exactly?
pub(super) fn is_created_name(file_name: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let Some(rest) = file_name
        .strip_prefix("banto-")
        .and_then(|rest| rest.strip_suffix(".sqlite3"))
    else {
        return false;
    };
    let parts: Vec<&str> = rest.split('-').collect();
    matches!(parts.len(), 2 | 3)
        && parts.iter().all(|part| digits(part))
        && parts[0].len() == 8
        && parts[1].len() == 6
}

impl BackupService {
    /// The settings store of this service's database.
    pub fn settings(&self) -> SettingsService {
        SettingsService::new(self.db.clone())
    }

    /// Hold this from before [`create`](Self::create) until its clean-up is
    /// over. Two runs that overlapped could each delete the other's new
    /// backup and, keeping one, leave none.
    pub async fn lock_retention(&self) -> tokio::sync::OwnedMutexGuard<()> {
        self.retention_lock.clone().lock_owned().await
    }

    /// The configured number; `None` (unlimited) also when it cannot be read.
    async fn keep_count(&self) -> Option<u32> {
        let config = self.settings().backup_config().await.ok()?;
        config.keep_count.and_then(|keep| u32::try_from(keep).ok())
    }

    /// Is the backup `name` (a SQLite file name or a PostgreSQL set id) there?
    pub async fn is_backup_there(&self, name: &str) -> bool {
        let path = match &self.db {
            banto_storage::Db::Sqlite(_) => self.safe_backup_path(name).ok(),
            #[cfg(feature = "postgres")]
            banto_storage::Db::Postgres(_) => self.pg_jobs.destination().map(|d| d.join(name)),
        };
        match path {
            Some(path) => matches!(tokio::fs::try_exists(path).await, Ok(true)),
            None => false,
        }
    }

    /// What to delete now that `created` (a file name) exists. `None` when
    /// nothing is to be deleted.
    pub async fn retention_plan(&self, created: &str) -> Option<RetentionPlan> {
        let keep = self.keep_count().await?;
        self.retention_targets(created, keep).await
    }

    /// The names are the ones [`create`](Self::create) gives, and the files
    /// those [`list`](Self::list) shows; newest by the full-resolution mtime.
    /// `created` is kept whatever its mtime says, and counts as one of `keep`.
    /// Without opening any file (`list` opens each to count its attachments).
    async fn retention_targets(&self, created: &str, keep: u32) -> Option<RetentionPlan> {
        // The unfinished restore may still need its copies.
        if self.unfinished_restore_marker().await.ok()?.is_some() {
            return None;
        }
        let dir = self.scope_dir().ok()?;
        let mut entries = tokio::fs::read_dir(&dir).await.ok()?;
        let mut found_created = false;
        let mut others: Vec<(SystemTime, String, String)> = Vec::new();
        // A listing that fails part way would count wrong: delete nothing.
        while let Some(entry) = entries.next_entry().await.ok()? {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !is_created_name(&name) {
                continue;
            }
            let Some(metadata) = listed_metadata(&entry).await else {
                continue;
            };
            if name == created {
                found_created = true;
                continue;
            }
            let Ok(modified) = metadata.modified() else {
                continue;
            };
            let version = file_version(&entry.path(), &metadata).await;
            others.push((modified, name, version));
        }
        if !found_created {
            return None;
        }
        others.sort_by(|a, b| (b.0, &b.1).cmp(&(a.0, &a.1)));
        let targets = others
            .into_iter()
            .skip(keep.saturating_sub(1) as usize)
            .rev()
            .map(|(_, name, version)| RetentionTarget {
                name,
                version: Some(version),
            })
            .collect::<Vec<_>>();
        (!targets.is_empty()).then_some(RetentionPlan { keep, targets })
    }

    /// [`retention_plan`](Self::retention_plan) for the PostgreSQL set
    /// `created` (its id), over the sets the history shows.
    pub async fn postgres_retention_plan(&self, created: &str) -> Option<RetentionPlan> {
        let keep = self.keep_count().await?;
        self.postgres_retention_targets(created, keep).await
    }

    pub(super) async fn postgres_retention_targets(
        &self,
        created: &str,
        keep: u32,
    ) -> Option<RetentionPlan> {
        #[cfg(feature = "postgres")]
        {
            // Newest first.
            let history = self.pg_jobs.history().await?;
            if !history.iter().any(|entry| entry.id == created) {
                return None;
            }
            let mut targets = history
                .into_iter()
                .filter(|entry| entry.id != created)
                .skip(keep.saturating_sub(1) as usize)
                .map(|entry| RetentionTarget {
                    name: entry.id,
                    version: None,
                })
                .collect::<Vec<_>>();
            targets.reverse();
            (!targets.is_empty()).then_some(RetentionPlan { keep, targets })
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (created, keep);
            None
        }
    }
}
