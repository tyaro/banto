use super::*;
use crate::settings::BackupSettings;
use std::time::{Duration, SystemTime};

/// Write `name` into the backup folder, modified `secs` after the epoch.
fn put(dir: &Path, name: &str, secs: u64) {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, b"x").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
        .unwrap();
}

async fn keep(svc: &BackupService, keep_count: i64) {
    svc.settings()
        .set_backup_config(&BackupSettings {
            keep_count: Some(keep_count),
        })
        .await
        .unwrap();
}

fn names(plan: Option<RetentionPlan>) -> Vec<String> {
    plan.map_or_else(Vec::new, |plan| {
        plan.targets.into_iter().map(|target| target.name).collect()
    })
}

const OLD: &str = "banto-20260101-000000.sqlite3";
const MIDDLE: &str = "banto-20260101-000000-1.sqlite3";
const NEW: &str = "banto-20260102-000000.sqlite3";
const CREATED: &str = "banto-20260103-000000.sqlite3";

/// Names that only look like the app's own.
const OTHERS: [&str; 9] = [
    "pre-restore-20260101-000000.sqlite3",
    "imported-banto-20260101-000000.sqlite3",
    "banto-mine.sqlite3",
    "banto-20260101-000000-x.sqlite3",
    "banto-20260101-000000-copy.sqlite3",
    "banto-20260101-000000-1-1.sqlite3",
    "banto-2026011-000000.sqlite3",
    "Banto-20260101-000000.sqlite3",
    "banto-20260101-000000.sqlite3.bak",
];

#[tokio::test]
async fn unlimited_by_default_and_on_a_broken_value() {
    let (svc, dir) = service().await;
    let backups = scope_of(dir.path(), "admin-template.sqlite3");
    put(&backups, OLD, 1);
    put(&backups, CREATED, 2);
    assert!(svc.retention_plan(CREATED).await.is_none());
    for stored in ["0", "-1", "1001", "one"] {
        svc.settings()
            .set("backup.keep_count", stored)
            .await
            .unwrap();
        assert!(svc.retention_plan(CREATED).await.is_none(), "{stored}");
    }
}

#[tokio::test]
async fn keeps_the_newest_of_the_apps_own_names_and_nothing_else_counts() {
    let (svc, dir) = service().await;
    let backups = scope_of(dir.path(), "admin-template.sqlite3");
    put(&backups, OLD, 10);
    put(&backups, MIDDLE, 20);
    put(&backups, NEW, 30);
    put(&backups, CREATED, 40);
    for name in OTHERS {
        put(&backups, name, 1);
    }
    std::fs::create_dir(backups.join("banto-20250101-000000.sqlite3")).unwrap();

    keep(&svc, 4).await;
    assert!(svc.retention_plan(CREATED).await.is_none());
    keep(&svc, 2).await;
    // Oldest first.
    assert_eq!(names(svc.retention_plan(CREATED).await), [OLD, MIDDLE]);
    keep(&svc, 1).await;
    assert_eq!(names(svc.retention_plan(CREATED).await), [OLD, MIDDLE, NEW]);
}

/// A file dated in the future (a clock that went back) does not take the place
/// of the backup just made.
#[tokio::test]
async fn the_new_backup_is_kept_whatever_the_times_say() {
    let (svc, dir) = service().await;
    let backups = scope_of(dir.path(), "admin-template.sqlite3");
    put(&backups, OLD, 4_000_000_000);
    put(&backups, CREATED, 10);
    keep(&svc, 1).await;
    assert_eq!(names(svc.retention_plan(CREATED).await), [OLD]);
}

#[tokio::test]
async fn nothing_is_taken_during_an_unfinished_restore_or_without_the_new_file() {
    let (svc, dir) = service().await;
    let backups = scope_of(dir.path(), "admin-template.sqlite3");
    put(&backups, OLD, 10);
    put(&backups, NEW, 20);
    keep(&svc, 1).await;
    assert!(svc.retention_plan(CREATED).await.is_none());
    put(&backups, CREATED, 30);
    std::fs::write(backups.join(RESTORE_IN_PROGRESS_FILE_NAME), b"swapping").unwrap();
    assert!(svc.retention_plan(CREATED).await.is_none());
    std::fs::remove_file(backups.join(RESTORE_IN_PROGRESS_FILE_NAME)).unwrap();
    assert_eq!(names(svc.retention_plan(CREATED).await), [OLD, NEW]);
}

/// The names `create` gives are the ones the retention counts.
#[tokio::test]
async fn created_names_are_counted() {
    let (svc, _dir) = service().await;
    let first = svc.create_at("2026-01-02 03:04:05").await.unwrap();
    let second = svc.create_at("2026-01-02 03:04:05").await.unwrap();
    keep(&svc, 1).await;
    assert_eq!(
        names(svc.retention_plan(&second.file_name).await),
        [first.file_name]
    );
}

/// An import keeps a name of the user's, but not one of the app's own: the
/// retention would delete it.
#[tokio::test]
async fn an_import_never_takes_a_name_the_retention_deletes() {
    let (svc, _dir) = service().await;
    let created = svc.create_at("2026-01-02 03:04:05").await.unwrap();
    let bytes = svc.read(&created.file_name).await.unwrap();
    let imported = svc.import_from_bytes(OLD, &bytes).await.unwrap();
    assert_eq!(imported.file_name, format!("imported-{OLD}"));
}
