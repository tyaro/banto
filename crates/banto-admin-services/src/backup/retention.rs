//! Deleting the backups the configured number does not keep (Issue #1331), one
//! at a time. Nothing is decided ahead: each step holds the lock every delete
//! and every change of the number takes, looks at the setting and the backups
//! again, and deletes one. Whatever cannot be told for sure is kept.

use super::{file_version, listed_metadata, BackupService};
use crate::settings::{BackupSettings, BackupSettingsUpdate, SettingsService};
use banto_core::BantoError;
use std::time::SystemTime;

/// One step of the clean-up.
#[derive(Debug)]
pub struct ExpiredBackup {
    /// The file name (SQLite) or the set's id (PostgreSQL).
    pub name: String,
    /// The configured number it was deleted for, the new backup included.
    pub keep: u32,
    /// Its size, or why it is still there.
    pub result: Result<u64, BantoError>,
}

/// Held while a backup is deleted or the number to keep is saved.
pub(super) struct DeleteGuard<'a> {
    _here: tokio::sync::MutexGuard<'a, ()>,
    /// The same for every process on this PostgreSQL database: the advisory
    /// lock goes with this transaction.
    #[cfg(feature = "postgres")]
    _everywhere: Option<sqlx::Transaction<'static, sqlx::Postgres>>,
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
    /// over, so that the clean-up of one run cannot take the backup another
    /// has just made.
    pub async fn lock_retention(&self) -> tokio::sync::OwnedMutexGuard<()> {
        self.retention_lock.clone().lock_owned().await
    }

    pub(super) async fn delete_guard(&self) -> Result<DeleteGuard<'_>, BantoError> {
        let here = self.delete_lock.lock().await;
        #[cfg(feature = "postgres")]
        let everywhere = match &self.db {
            banto_storage::Db::Sqlite(_) => None,
            banto_storage::Db::Postgres(pool) => {
                // A connection of its own, like a running dump: the lock must
                // not take a slot the work under it needs.
                let own = sqlx::postgres::PgPoolOptions::new()
                    .max_connections(1)
                    .acquire_timeout(std::time::Duration::from_secs(10))
                    .connect_lazy_with((*pool.connect_options()).clone());
                let mut tx = own.begin().await.map_err(banto_storage::storage_error)?;
                sqlx::query("SET LOCAL lock_timeout = '10s'")
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                // Key 1 is the dump's own, held for its whole run.
                sqlx::query("SELECT pg_advisory_xact_lock(1650552436, 2)")
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                Some(tx)
            }
        };
        Ok(DeleteGuard {
            _here: here,
            #[cfg(feature = "postgres")]
            _everywhere: everywhere,
        })
    }

    /// Save what `update` names and answer what is stored. Once this returns,
    /// no clean-up deletes by the number before it.
    pub async fn save_backup_config(
        &self,
        update: &BackupSettingsUpdate,
    ) -> Result<BackupSettings, BantoError> {
        let _guard = self.delete_guard().await?;
        self.settings().set_backup_config(update).await?;
        self.settings().backup_config().await
    }

    /// Delete the oldest backup the configured number does not keep, now that
    /// `created` (a file name or a set id) exists. `None` when there is none
    /// left, and whenever it cannot be told: `created` is gone, the number
    /// became unlimited or cannot be read, a restore is unfinished. `skip`
    /// names what an earlier step already tried.
    pub async fn delete_next_expired(
        &self,
        created: &str,
        skip: &[String],
    ) -> Option<ExpiredBackup> {
        let _guard = self.delete_guard().await.ok()?;
        // `None` (unlimited) also when the number cannot be read.
        let keep = self.settings().backup_config().await.ok()?.keep_count?;
        let keep = u32::try_from(keep).ok()?;
        let expired = match &self.db {
            banto_storage::Db::Sqlite(_) => self.expired_files(created, keep).await?,
            #[cfg(feature = "postgres")]
            banto_storage::Db::Postgres(_) => self.expired_postgres_sets(created, keep).await?,
        };
        let name = expired.into_iter().find(|name| !skip.contains(name))?;
        let result = match &self.db {
            banto_storage::Db::Sqlite(_) => {
                let path = self.safe_backup_path(&name).ok()?;
                let metadata = tokio::fs::symlink_metadata(&path).await.ok()?;
                let version = file_version(&path, &metadata).await;
                self.delete_file(&name, &version).await
            }
            #[cfg(feature = "postgres")]
            banto_storage::Db::Postgres(_) => self.delete_postgres_set(&name).await,
        };
        Some(ExpiredBackup { name, keep, result })
    }

    /// The backup files `keep` does not keep, oldest first. The names are the
    /// ones [`create`](Self::create) gives, and the files those
    /// [`list`](Self::list) shows; newest by the full-resolution mtime.
    /// `created` is kept whatever its mtime says and counts as one of `keep`.
    /// One dated after `created` is kept too: another process may just have
    /// made it. Opens no file (`list` opens each to count its attachments).
    pub(super) async fn expired_files(&self, created: &str, keep: u32) -> Option<Vec<String>> {
        // The unfinished restore may still need its copies.
        if self.unfinished_restore_marker().await.ok()?.is_some() {
            return None;
        }
        let dir = self.scope_dir().ok()?;
        let mut entries = tokio::fs::read_dir(&dir).await.ok()?;
        let mut created_at = None;
        let mut others: Vec<(SystemTime, String)> = Vec::new();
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
            let Ok(modified) = metadata.modified() else {
                continue;
            };
            if name == created {
                created_at = Some(modified);
            } else {
                others.push((modified, name));
            }
        }
        let created_at = created_at?;
        others.sort_by(|a, b| b.cmp(a));
        Some(
            others
                .into_iter()
                .skip(keep.saturating_sub(1) as usize)
                .filter(|(modified, _)| *modified <= created_at)
                .rev()
                .map(|(_, name)| name)
                .collect(),
        )
    }

    /// [`expired_files`](Self::expired_files) for the PostgreSQL set `created`
    /// (its id), over the sets the history shows.
    #[cfg(feature = "postgres")]
    pub(super) async fn expired_postgres_sets(
        &self,
        created: &str,
        keep: u32,
    ) -> Option<Vec<String>> {
        if self.postgres_backups_stopping() {
            return None;
        }
        // Newest first.
        let history = self.pg_jobs.history().await?;
        let created_at = history
            .iter()
            .find(|entry| entry.id == created)?
            .finished_utc
            .clone();
        let mut expired: Vec<String> = history
            .into_iter()
            .filter(|entry| entry.id != created)
            .skip(keep.saturating_sub(1) as usize)
            .filter(|entry| entry.finished_utc <= created_at)
            .map(|entry| entry.id)
            .collect();
        expired.reverse();
        Some(expired)
    }
}
