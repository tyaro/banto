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
        .set_backup_config(
            &BackupSettings {
                keep_count: Some(keep_count),
                ..Default::default()
            }
            .into(),
        )
        .await
        .unwrap();
}

/// What the clean-up after `CREATED` would delete, oldest first.
async fn expired(svc: &BackupService, keep: u32) -> Vec<String> {
    svc.expired_files(CREATED, keep).await.unwrap_or_default()
}

/// Run the clean-up as the callers do and answer what it deleted.
async fn sweep(svc: &BackupService, created: &str) -> Vec<String> {
    let mut tried = Vec::new();
    while let Some(step) = svc.delete_next_expired(created, &tried).await {
        step.result.unwrap();
        tried.push(step.name);
    }
    tried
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
    "Banto-20260109-000000.sqlite3",
    "banto-20260101-000000.sqlite3.bak",
];

#[tokio::test]
async fn unlimited_by_default_and_on_a_broken_value() {
    let (svc, dir) = service().await;
    let backups = scope_of(dir.path(), "admin-template.sqlite3");
    put(&backups, OLD, 1);
    put(&backups, CREATED, 2);
    assert!(sweep(&svc, CREATED).await.is_empty());
    for stored in ["0", "-1", "1001", "one"] {
        svc.settings()
            .set("backup.keep_count", stored)
            .await
            .unwrap();
        assert!(sweep(&svc, CREATED).await.is_empty(), "{stored}");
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

    assert!(expired(&svc, 4).await.is_empty());
    // Oldest first.
    assert_eq!(expired(&svc, 2).await, [OLD, MIDDLE]);
    assert_eq!(expired(&svc, 1).await, [OLD, MIDDLE, NEW]);

    let before = names_in_backups_dir(&svc).await.len();
    keep(&svc, 2).await;
    assert_eq!(sweep(&svc, CREATED).await, [OLD, MIDDLE]);
    let left = names_in_backups_dir(&svc).await;
    assert_eq!(left.len(), before - 2);
    assert!(OTHERS.iter().all(|name| left.iter().any(|l| l == name)));
}

/// A file dated in the future (a clock that went back) does not take the place
/// of the backup just made, and is not deleted by it: another process may have
/// made it a moment ago.
#[tokio::test]
async fn the_new_backup_is_kept_whatever_the_times_say() {
    let (svc, dir) = service().await;
    let backups = scope_of(dir.path(), "admin-template.sqlite3");
    put(&backups, OLD, 4_000_000_000);
    put(&backups, CREATED, 10);
    put(&backups, MIDDLE, 5);
    assert_eq!(expired(&svc, 1).await, [MIDDLE]);
}

#[tokio::test]
async fn nothing_is_taken_during_an_unfinished_restore_or_without_the_new_file() {
    let (svc, dir) = service().await;
    let backups = scope_of(dir.path(), "admin-template.sqlite3");
    put(&backups, OLD, 10);
    put(&backups, NEW, 20);
    assert!(expired(&svc, 1).await.is_empty());
    put(&backups, CREATED, 30);
    std::fs::write(backups.join(RESTORE_IN_PROGRESS_FILE_NAME), b"swapping").unwrap();
    assert!(expired(&svc, 1).await.is_empty());
    std::fs::remove_file(backups.join(RESTORE_IN_PROGRESS_FILE_NAME)).unwrap();
    assert_eq!(expired(&svc, 1).await, [OLD, NEW]);
}

/// The names `create` gives are the ones the retention counts.
#[tokio::test]
async fn created_names_are_counted() {
    let (svc, _dir) = service().await;
    let first = svc.create_at("2026-01-02 03:04:05").await.unwrap();
    let second = svc.create_at("2026-01-02 03:04:05").await.unwrap();
    keep(&svc, 1).await;
    assert_eq!(sweep(&svc, &second.file_name).await, [first.file_name]);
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

/// The clean-up looks again before every delete: another administrator deletes
/// the new backup, or changes the number, between two steps.
#[tokio::test]
async fn a_change_between_two_steps_stops_the_clean_up() {
    for change in ["created is deleted", "unlimited", "more", "unreadable"] {
        let (svc, dir) = service().await;
        let backups = scope_of(dir.path(), "admin-template.sqlite3");
        put(&backups, OLD, 10);
        put(&backups, MIDDLE, 20);
        put(&backups, NEW, 30);
        put(&backups, CREATED, 40);
        keep(&svc, 1).await;
        let first = svc.delete_next_expired(CREATED, &[]).await.unwrap();
        assert_eq!(first.name, OLD);
        match change {
            "created is deleted" => {
                let listed = svc.list().await.unwrap();
                let created = listed.iter().find(|b| b.file_name == CREATED).unwrap();
                svc.delete(CREATED, &created.version).await.unwrap();
            }
            "unreadable" => svc.settings().set("backup.keep_count", "?").await.unwrap(),
            _ => {
                let keep_count = Some(if change == "more" { 3 } else { 0 });
                svc.save_backup_config(
                    &BackupSettings {
                        keep_count,
                        ..Default::default()
                    }
                    .into(),
                )
                .await
                .unwrap();
            }
        }
        assert!(sweep(&svc, CREATED).await.is_empty(), "{change}");
        assert!(backups.join(MIDDLE).exists(), "{change}");
        assert!(backups.join(NEW).exists(), "{change}");
    }
}

/// A delete by hand and a change of the number wait for the step that runs.
#[tokio::test]
async fn deletes_and_saves_take_turns() {
    let (svc, _dir) = service().await;
    let made = svc.create().await.unwrap();
    let guard = svc.delete_guard().await.unwrap();
    let wait = Duration::from_millis(100);
    let config = BackupSettings::default().into();
    assert!(tokio::time::timeout(wait, svc.save_backup_config(&config))
        .await
        .is_err());
    let delete = svc.delete(&made.file_name, &made.version);
    assert!(tokio::time::timeout(wait, delete).await.is_err());
    drop(guard);
    svc.delete(&made.file_name, &made.version).await.unwrap();
}
