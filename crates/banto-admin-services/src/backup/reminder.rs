//! How old the last backup is, and whether the administrators should be told
//! (Issue #1356). Reads only: names and times of files (SQLite) or the history
//! of completed sets (PostgreSQL). No backup is opened.

use super::retention::is_created_name;
use super::{io_err, listed_metadata, BackupService};
use banto_core::datetime::iso_datetime_from_system_time;
use banto_core::BantoError;
use serde::Serialize;
use std::time::SystemTime;

const SECONDS_PER_DAY: u64 = 24 * 60 * 60;

/// The answer of [`BackupService::reminder_status`]. Days are counted here, so
/// that a screen does not depend on its own clock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupReminderStatus {
    /// Can backups be taken here? `false` on PostgreSQL without a configured
    /// backup, and then nothing else is told.
    pub available: bool,
    /// The history could not be read: there may or may not be backups.
    pub history_unavailable: bool,
    /// When the last backup the app created was made (UTC, the format of
    /// `BackupInfo::created_at`); `None` when there is none.
    pub last_backup_at: Option<String>,
    /// Whole days since then, `0` for a time in the future.
    pub elapsed_days: Option<u64>,
    /// The configured number of days; `0` = never tell.
    pub reminder_days: i64,
    /// Should the administrators be told?
    pub due: bool,
}

/// The newest backup the app created, or that there is none to be had.
#[cfg_attr(not(feature = "postgres"), allow(dead_code))]
enum Last {
    Unavailable,
    Unknown,
    None,
    At(SystemTime),
}

fn days_since(time: SystemTime, now: SystemTime) -> u64 {
    now.duration_since(time)
        .map_or(0, |age| age.as_secs() / SECONDS_PER_DAY)
}

impl BackupService {
    /// The age of the last backup, by the server's clock.
    pub async fn reminder_status(&self) -> Result<BackupReminderStatus, BantoError> {
        let reminder_days = self.settings().backup_config().await?.reminder_days;
        self.reminder_status_at(SystemTime::now(), reminder_days)
            .await
    }

    /// [`reminder_status`](Self::reminder_status) at `now`. While there is no
    /// backup yet, the days are counted from when the database was first set
    /// up; when that cannot be read, it is due.
    pub(super) async fn reminder_status_at(
        &self,
        now: SystemTime,
        reminder_days: i64,
    ) -> Result<BackupReminderStatus, BantoError> {
        let last = match &self.db {
            banto_storage::Db::Sqlite(_) => self.last_created_file().await?,
            #[cfg(feature = "postgres")]
            banto_storage::Db::Postgres(_) => self.last_postgres_set().await,
        };
        let mut status = BackupReminderStatus {
            available: !matches!(last, Last::Unavailable),
            history_unavailable: matches!(last, Last::Unknown),
            last_backup_at: None,
            elapsed_days: None,
            reminder_days,
            due: false,
        };
        // `None` when the administrators are never told.
        let limit = u64::try_from(reminder_days).ok().filter(|days| *days > 0);
        match last {
            Last::Unavailable | Last::Unknown => {}
            Last::At(time) => {
                let days = days_since(time, now);
                status.last_backup_at = Some(iso_datetime_from_system_time(time));
                status.elapsed_days = Some(days);
                status.due = limit.is_some_and(|limit| days >= limit);
            }
            Last::None => {
                if let Some(limit) = limit {
                    status.due = self
                        .database_set_up_at()
                        .await
                        .is_none_or(|time| days_since(time, now) >= limit);
                }
            }
        }
        Ok(status)
    }

    /// The newest of the files [`create`](Self::create) names, among those
    /// [`list`](Self::list) shows, by modification time.
    async fn last_created_file(&self) -> Result<Last, BantoError> {
        const CONTEXT: &str = "バックアップ一覧の読み取りに失敗しました";
        let dir = self.scope_dir()?;
        let mut entries = match tokio::fs::read_dir(&dir).await {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Last::None),
            Err(err) => return Err(io_err(CONTEXT, err)),
        };
        let mut newest = None;
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|err| io_err(CONTEXT, err))?
        {
            if !entry.file_name().to_str().is_some_and(is_created_name) {
                continue;
            }
            let Some(metadata) = listed_metadata(&entry).await else {
                continue;
            };
            newest = newest.max(Some(metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
        }
        Ok(newest.map_or(Last::None, Last::At))
    }

    #[cfg(feature = "postgres")]
    async fn last_postgres_set(&self) -> Last {
        match self.pg_jobs.sets_for_reminder().await {
            None => Last::Unavailable,
            Some(None) => Last::Unknown,
            Some(Some(history)) if history.is_empty() => Last::None,
            // Newest first. A set whose time cannot be read says nothing.
            Some(Some(history)) => history
                .iter()
                .find_map(|entry| {
                    banto_core::datetime::system_time_from_iso_datetime(&entry.finished_utc)
                })
                .map_or(Last::Unknown, Last::At),
        }
    }

    /// When the first migration was applied to this database.
    async fn database_set_up_at(&self) -> Option<SystemTime> {
        let seconds: Option<i64> = match &self.db {
            banto_storage::Db::Sqlite(pool) => sqlx::query_scalar(
                "SELECT CAST(strftime('%s', MIN(installed_on)) AS INTEGER) FROM _sqlx_migrations",
            )
            .fetch_one(pool)
            .await
            .ok()?,
            #[cfg(feature = "postgres")]
            banto_storage::Db::Postgres(pool) => sqlx::query_scalar(
                "SELECT CAST(FLOOR(EXTRACT(EPOCH FROM MIN(installed_on))) AS BIGINT) \
                 FROM _sqlx_migrations",
            )
            .fetch_one(pool)
            .await
            .ok()?,
        };
        let seconds = u64::try_from(seconds?).ok()?;
        SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_secs(seconds))
    }
}
