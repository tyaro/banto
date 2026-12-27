//! Issue #1356: the age of the last backup.

use super::*;
use std::time::{Duration, SystemTime};

const DAY: u64 = 24 * 60 * 60;
/// The fixed "now" of these tests, in seconds since the epoch.
const NOW: u64 = 1_800_000_000;

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

/// Write `name` into the backup folder, modified `secs` after the epoch.
fn put(dir: &Path, name: &str, secs: u64) {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, b"x").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(at(secs))
        .unwrap();
}

/// Pretend the database was set up at `secs`.
async fn set_up_at(svc: &BackupService, secs: u64) {
    let pool = svc.sqlite_pool().unwrap();
    sqlx::query("UPDATE _sqlx_migrations SET installed_on = datetime(?, 'unixepoch')")
        .bind(i64::try_from(secs).unwrap())
        .execute(pool)
        .await
        .unwrap();
}

async fn status(svc: &BackupService, reminder_days: i64) -> BackupReminderStatus {
    svc.reminder_status_at(at(NOW), reminder_days)
        .await
        .unwrap()
}

#[tokio::test]
async fn without_a_backup_the_days_count_from_the_setup_of_the_database() {
    let (svc, _dir) = service().await;
    set_up_at(&svc, NOW - 7 * DAY + 1).await;
    let young = status(&svc, 7).await;
    assert!(young.available && !young.history_unavailable);
    assert!(young.last_backup_at.is_none() && young.elapsed_days.is_none());
    assert!(!young.due);

    set_up_at(&svc, NOW - 7 * DAY).await;
    assert!(status(&svc, 7).await.due);
    assert!(!status(&svc, 8).await.due);
    assert!(!status(&svc, 0).await.due);
}

#[tokio::test]
async fn an_unreadable_setup_date_is_due() {
    let (svc, _dir) = service().await;
    let pool = svc.sqlite_pool().unwrap();
    sqlx::query("DELETE FROM _sqlx_migrations")
        .execute(pool)
        .await
        .unwrap();
    assert!(status(&svc, 7).await.due);
    assert!(!status(&svc, 0).await.due);
}

#[tokio::test]
async fn only_the_backups_the_app_created_count_and_the_newest_wins() {
    let (svc, _dir) = service().await;
    set_up_at(&svc, NOW - 100 * DAY).await;
    let dir = svc.scope_dir().unwrap();
    for other in [
        "pre-restore-20270101-000000.sqlite3",
        "imported-20270101-000000.sqlite3",
        "mine.sqlite3",
    ] {
        put(&dir, other, NOW);
    }
    std::fs::create_dir(dir.join("banto-20270101-000000.sqlite3")).unwrap();
    let none = status(&svc, 7).await;
    assert!(none.last_backup_at.is_none() && none.due);

    put(&dir, "banto-20261201-000000.sqlite3", NOW - 30 * DAY);
    put(&dir, "banto-20261220-000000.sqlite3", NOW - 7 * DAY);
    let last = status(&svc, 7).await;
    assert_eq!(
        last.last_backup_at,
        Some(iso_datetime_from_system_time(at(NOW - 7 * DAY)))
    );
    assert_eq!((last.elapsed_days, last.due), (Some(7), true));
    assert!(!status(&svc, 8).await.due);
    assert!(!status(&svc, 0).await.due);

    // One second short of the seventh day.
    put(&dir, "banto-20261221-000000.sqlite3", NOW - 7 * DAY + 1);
    let short = status(&svc, 7).await;
    assert_eq!((short.elapsed_days, short.due), (Some(6), false));

    // A time in the future is zero days.
    put(&dir, "banto-20270301-000000.sqlite3", NOW + 3 * DAY);
    let future = status(&svc, 1).await;
    assert_eq!((future.elapsed_days, future.due), (Some(0), false));
}

#[tokio::test]
async fn the_status_uses_the_configured_days() {
    let (svc, _dir) = service().await;
    assert_eq!(svc.reminder_status().await.unwrap().reminder_days, 7);
    svc.save_backup_config(
        &crate::settings::BackupSettings {
            keep_count: None,
            reminder_days: 0,
        }
        .into(),
    )
    .await
    .unwrap();
    assert_eq!(svc.reminder_status().await.unwrap().reminder_days, 0);
}
