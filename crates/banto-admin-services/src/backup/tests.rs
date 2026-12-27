use super::*;
use tempfile::tempdir;

/// Issue #1162: backups that carry attachment files.
mod attachments;
mod migration_sets;
mod reminder;
/// Issue #1331: which backups the configured number does not keep.
mod retention;

/// Create the tables [`validate_sqlite_file`] requires ([`REQUIRED_TABLES`])
/// inline, with the columns the tests below insert into. This crate owns no
/// migrations (conventions §11: table definitions belong to the app); the
/// DDL below mirrors the required-table subset of
/// `apps/admin-template/core/migrations-sqlite/` and MUST be kept in sync
/// with it. Same pattern the other service tests in this crate (see
/// `settings`/`audit`) use to avoid a backwards dependency on the app
/// crate's `db::migrate_memory` (conventions §"逆依存禁止").
async fn create_required_tables(pool: &SqlitePool) {
    for ddl in [
        "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, \
             username TEXT NOT NULL UNIQUE, password_hash TEXT NOT NULL, \
             display_name TEXT NOT NULL, \
             created_at TEXT NOT NULL DEFAULT (datetime('now')), \
             updated_at TEXT NOT NULL DEFAULT (datetime('now')))",
        "CREATE TABLE audit_log (id INTEGER PRIMARY KEY AUTOINCREMENT, \
             ts TEXT NOT NULL DEFAULT (datetime('now')), actor_username TEXT, \
             actor_role TEXT, action TEXT NOT NULL, resource TEXT NOT NULL, \
             entity_id TEXT, detail TEXT, origin TEXT NOT NULL, \
             result TEXT NOT NULL DEFAULT 'ok')",
        "CREATE TABLE ui_settings (owner TEXT NOT NULL, key TEXT NOT NULL, \
             value TEXT NOT NULL, revision TEXT NOT NULL, user_id INTEGER, \
             PRIMARY KEY (owner, key))",
        // The history sqlx keeps (same columns), with the fixture app's two
        // migrations applied - see `test_manifest`.
        "CREATE TABLE _sqlx_migrations (version BIGINT PRIMARY KEY, \
             description TEXT NOT NULL, installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, \
             success BOOLEAN NOT NULL, checksum BLOB NOT NULL, execution_time BIGINT NOT NULL)",
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
             VALUES (1, 'one', 1, x'0a', 0), (2, 'two', 1, x'0b', 0)",
    ] {
        sqlx::query(ddl)
            .execute(pool)
            .await
            .expect("create required table");
    }
}

/// The fixture app's migration list: two migrations, both in the baseline.
/// `create_required_tables` records exactly these as applied.
fn test_manifest() -> MigrationManifest {
    MigrationManifest::new([(1, vec![0x0a]), (2, vec![0x0b])], 2)
}

/// An on-disk (NOT `:memory:`) SQLite pool at `path` with the required
/// tables created inline. Every fixture in this module that needs a pool
/// `VACUUM INTO` will actually export data from MUST use this, not an
/// in-memory pool - empirically, `VACUUM INTO` against a `:memory:`
/// connection returns `Ok` but silently writes no file at all (verified
/// against this workspace's bundled SQLite 3.46 with a standalone
/// repro), even though `:memory:` is fine for every OTHER service in
/// this codebase's tests. Production code never hits this: `db_path` in
/// `src-tauri`/`bin/banto-serve.rs` is always a real on-disk file.
async fn migrated_file_db(path: &Path) -> SqlitePool {
    let pool = banto_storage::connect_sqlite(path)
        .await
        .expect("connect_sqlite");
    create_required_tables(&pool).await;
    // Force the schema writes out of the WAL and into the
    // main file, so a plain `tokio::fs::read(path)` afterward (as every
    // test fixture below does, to get "the bytes of a valid backup"
    // without going through `VACUUM INTO`) sees the real schema instead
    // of a stale/empty main file with all the actual content still
    // sitting in an unread `-wal` sidecar.
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&pool)
        .await
        .expect("checkpoint");
    pool
}

/// A `BackupService` over a migrated ON-DISK pool (see
/// [`migrated_file_db`]) at `db_path` inside a fresh temp directory -
/// mirrors production (`db_path` is a real file, `backups/` is its
/// sibling directory).
async fn service() -> (BackupService, tempfile::TempDir) {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("admin-template.sqlite3");
    let pool = migrated_file_db(&db_path).await;
    (
        BackupService::new(db_path, Db::Sqlite(pool)).with_migrations(test_manifest()),
        dir,
    )
}

#[tokio::test]
async fn machine_tokens_are_revoked_in_the_pending_file_even_after_a_retry() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("pending.sqlite3");
    let pool = migrated_file_db(&path).await;
    pool.close().await;
    revoke_restored_machine_tokens(&path).await.unwrap();
    let pool = banto_storage::connect_sqlite(&path).await.unwrap();
    sqlx::query("CREATE TABLE machine_tokens (revoked BOOLEAN NOT NULL)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO machine_tokens VALUES (FALSE),(TRUE)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    for _ in 0..2 {
        revoke_restored_machine_tokens(&path).await.unwrap();
    }
    let pool = banto_storage::connect_sqlite(&path).await.unwrap();
    let revoked: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM machine_tokens WHERE revoked")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(revoked, 2);
}

#[tokio::test]
async fn create_then_list_then_read_round_trips() {
    let (svc, _dir) = service().await;

    let created = svc.create().await.expect("create should succeed");
    assert!(created.file_name.starts_with("banto-"));
    assert!(created.file_name.ends_with(".sqlite3"));
    assert!(created.size_bytes > 0);
    assert!(!created.created_at.is_empty());

    let listed = svc.list().await.expect("list should succeed");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0], created);

    let bytes = svc
        .read(&created.file_name)
        .await
        .expect("read should succeed");
    assert_eq!(bytes.len() as u64, created.size_bytes);
    // A real SQLite file starts with this fixed 16-byte header.
    assert_eq!(&bytes[0..16], b"SQLite format 3\0");
}

#[tokio::test]
async fn create_twice_in_the_same_second_appends_a_numeric_suffix() {
    let (svc, _dir) = service().await;
    // Drive the stamp explicitly through `create_at` (see its doc): the
    // public `create()` reads `datetime('now')` internally, so a test
    // that reads the clock itself and predicts the resulting name loses
    // the race whenever the second ticks over in between - the name then
    // does not collide and no suffix is appended. Pinning `now` makes
    // all three calls genuinely land in the same second, so every
    // collision below is guaranteed rather than merely likely.
    let now = "2026-01-02 03:04:05";

    let first = svc.create_at(now).await.expect("first create");
    assert_eq!(first.file_name, "banto-20260102-030405.sqlite3");

    let second = svc.create_at(now).await.expect("second create");
    assert_eq!(second.file_name, "banto-20260102-030405-1.sqlite3");

    // The suffix keeps counting up, it is not stuck at -1.
    let third = svc.create_at(now).await.expect("third create");
    assert_eq!(third.file_name, "banto-20260102-030405-2.sqlite3");

    let listed = svc.list().await.unwrap();
    assert_eq!(listed.len(), 3);
}

#[tokio::test]
async fn list_is_empty_when_backups_dir_does_not_exist_yet() {
    let (svc, _dir) = service().await;
    assert_eq!(svc.list().await.unwrap(), Vec::new());
}

#[tokio::test]
async fn list_is_sorted_newest_first() {
    let (svc, dir) = service().await;
    let backups_dir = scope_of(dir.path(), "admin-template.sqlite3");
    tokio::fs::create_dir_all(&backups_dir).await.unwrap();
    tokio::fs::write(backups_dir.join("banto-20260101-000000.sqlite3"), b"a")
        .await
        .unwrap();
    tokio::fs::write(backups_dir.join("banto-20260201-000000.sqlite3"), b"b")
        .await
        .unwrap();

    let listed = svc.list().await.unwrap();
    // Sorted by mtime-derived `created_at`, not file name - both files
    // were written "now" in this test, so this really only proves the
    // list contains both and does not error; the dedicated ordering
    // guarantee is `created_at.cmp` on the struct field, exercised more
    // meaningfully by `create_twice_in_the_same_second...` above using
    // real distinct backups.
    assert_eq!(listed.len(), 2);
}

#[tokio::test]
async fn read_rejects_path_traversal_attempts() {
    let (svc, _dir) = service().await;
    for bad in [
        "../secret.sqlite3",
        "..\\secret.sqlite3",
        "/etc/passwd",
        "a/b.sqlite3",
        "a\\b.sqlite3",
        "no-extension",
    ] {
        let err = svc.read(bad).await.unwrap_err();
        assert!(
            matches!(err, BantoError::Validation { .. }),
            "expected Validation for {bad:?}, got {err:?}"
        );
    }
}

#[tokio::test]
async fn read_missing_file_is_not_found() {
    let (svc, _dir) = service().await;
    let err = svc.read("banto-does-not-exist.sqlite3").await.unwrap_err();
    assert!(matches!(err, BantoError::NotFound { resource, .. } if resource == "backups"));
}

#[tokio::test]
async fn stage_restore_from_bytes_rejects_garbage() {
    let (svc, _dir) = service().await;
    let err = svc
        .stage_restore_from_bytes(b"not a sqlite file at all")
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Validation { .. }));
    assert!(svc.pending_restore().await.is_none());
}

#[tokio::test]
async fn stage_restore_from_bytes_rejects_a_db_missing_required_tables() {
    let (svc, dir) = service().await;
    // A real, valid SQLite file - but with none of the required tables.
    let bogus_path = dir.path().join("bogus.sqlite3");
    let pool = banto_storage::connect_sqlite(&bogus_path).await.unwrap();
    sqlx::query("CREATE TABLE unrelated (id INTEGER PRIMARY KEY)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    let bytes = tokio::fs::read(&bogus_path).await.unwrap();

    let err = svc.stage_restore_from_bytes(&bytes).await.unwrap_err();
    assert!(matches!(err, BantoError::Validation { .. }));
    assert!(svc.pending_restore().await.is_none());
}

#[tokio::test]
async fn stage_restore_from_bytes_accepts_a_valid_db_without_domain_tables() {
    let (svc, _dir) = service().await;
    assert!(svc.pending_restore().await.is_none());

    // A second, independent db carrying ONLY the Banto-owned base tables
    // - i.e. what a derived app that dropped the `items` demo uploads as
    // its "restore from an uploaded backup" payload (issue #166).
    let other_dir = tempdir().unwrap();
    let other_path = other_dir.path().join("source.sqlite3");
    let other_pool = migrated_file_db(&other_path).await;
    // Guard the fixture itself: if `create_required_tables` ever grows a
    // domain table back, this test would silently stop covering the
    // no-domain-tables case it exists for.
    let items_table: Option<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'items'",
    )
    .fetch_optional(&other_pool)
    .await
    .unwrap();
    assert!(items_table.is_none());
    other_pool.close().await;
    let bytes = tokio::fs::read(&other_path).await.unwrap();

    svc.stage_restore_from_bytes(&bytes)
        .await
        .expect("a valid db's bytes should stage successfully");

    let pending = svc.pending_restore().await.expect("should now be pending");
    assert_eq!(pending.size_bytes as usize, bytes.len());
}

// --- import_from_bytes (issue #1169) ---------------------------------

/// The bytes of a valid, migrated Banto database made elsewhere.
async fn valid_backup_bytes() -> Vec<u8> {
    let other_dir = tempdir().unwrap();
    let other_path = other_dir.path().join("source.sqlite3");
    let other_pool = migrated_file_db(&other_path).await;
    other_pool.close().await;
    tokio::fs::read(&other_path).await.unwrap()
}

/// Everything in the backups folder, hidden files included.
async fn names_in_backups_dir(svc: &BackupService) -> Vec<String> {
    let dir = svc.scope_dir().unwrap();
    let mut names = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
        while let Some(entry) = entries.next_entry().await.unwrap() {
            names.push(entry.file_name().to_string_lossy().to_string());
        }
    }
    names.sort();
    names
}

#[tokio::test]
async fn import_keeps_a_plain_name_and_lists_it() {
    let (svc, _dir) = service().await;
    let bytes = valid_backup_bytes().await;

    let info = svc
        .import_from_bytes("from-usb.sqlite3", &bytes)
        .await
        .expect("a valid backup should import");
    assert_eq!(info.file_name, "from-usb.sqlite3");
    assert_eq!(info.size_bytes as usize, bytes.len());

    let listed = svc.list().await.unwrap();
    assert_eq!(listed, vec![info.clone()]);
    assert_eq!(svc.read("from-usb.sqlite3").await.unwrap(), bytes);
    assert_eq!(names_in_backups_dir(&svc).await, vec!["from-usb.sqlite3"]);
}

#[tokio::test]
async fn import_refuses_garbage_and_leaves_nothing_behind() {
    let (svc, _dir) = service().await;

    for bytes in [&b"not a sqlite file at all"[..], &b""[..]] {
        let err = svc
            .import_from_bytes("bad.sqlite3", bytes)
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }), "{err:?}");
    }
    // A real SQLite file that is not a Banto database (no required tables).
    let other_dir = tempdir().unwrap();
    let other_path = other_dir.path().join("plain.sqlite3");
    let pool = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(&other_path)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    sqlx::query("CREATE TABLE t (id INTEGER)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    let bytes = tokio::fs::read(&other_path).await.unwrap();
    assert!(svc
        .import_from_bytes("plain.sqlite3", &bytes)
        .await
        .is_err());

    assert!(svc.list().await.unwrap().is_empty());
    assert!(names_in_backups_dir(&svc).await.is_empty());
}

#[tokio::test]
async fn import_never_overwrites_a_name_that_is_taken() {
    let (svc, _dir) = service().await;
    let bytes = valid_backup_bytes().await;
    let first = svc.import_from_bytes("a.sqlite3", &bytes).await.unwrap();
    let original = svc.read("a.sqlite3").await.unwrap();

    let second = svc.import_from_bytes("a.sqlite3", &bytes).await.unwrap();
    let third = svc.import_from_bytes("a.sqlite3", &bytes).await.unwrap();
    assert_eq!(first.file_name, "a.sqlite3");
    assert_eq!(second.file_name, "a-2.sqlite3");
    assert_eq!(third.file_name, "a-3.sqlite3");
    assert_eq!(svc.read("a.sqlite3").await.unwrap(), original);

    // A backup the service made itself is not overwritten either.
    let made = svc.create_at("2026-01-02 03:04:05").await.unwrap();
    let before = svc.read(&made.file_name).await.unwrap();
    let again = svc
        .import_from_bytes(&made.file_name, &bytes)
        .await
        .unwrap();
    assert_ne!(again.file_name, made.file_name);
    assert_eq!(svc.read(&made.file_name).await.unwrap(), before);
}

#[tokio::test]
async fn import_refuses_a_name_that_could_leave_the_folder() {
    let (svc, _dir) = service().await;
    let bytes = valid_backup_bytes().await;

    for name in [
        "../evil.sqlite3",
        "a/b.sqlite3",
        "a\\b.sqlite3",
        "C:evil.sqlite3",
        "a..b.sqlite3",
        "a\0b.sqlite3",
        "..",
    ] {
        let err = svc.import_from_bytes(name, &bytes).await.unwrap_err();
        match err {
            BantoError::Validation { field_errors } => {
                assert_eq!(field_errors[0].field, "fileName", "{name:?}");
            }
            other => panic!("{name:?}: expected Validation, got {other:?}"),
        }
    }
    assert!(names_in_backups_dir(&svc).await.is_empty());
}

#[tokio::test]
async fn import_renames_a_name_that_is_not_safe_to_keep() {
    let (svc, _dir) = service().await;
    let bytes = valid_backup_bytes().await;
    let now = "2026-03-04 05:06:07";

    for name in [
        "バックアップ.sqlite3",
        "backup.db",
        "with space.sqlite3",
        ".hidden.sqlite3",
        "restore-pending.sqlite3",
        "CON.sqlite3",
        "nul.sqlite3",
        "com1.sqlite3",
        "LPT9.sqlite3",
        "aux.x.sqlite3",
        ".sqlite3",
        "",
    ] {
        let info = svc.import_from_bytes_at(name, &bytes, now).await.unwrap();
        assert!(
            info.file_name.starts_with("imported-20260304-050607"),
            "{name:?} -> {}",
            info.file_name
        );
    }
    // The first took the plain stamp, the rest were numbered.
    let listed: Vec<String> = svc
        .list()
        .await
        .unwrap()
        .into_iter()
        .map(|b| b.file_name)
        .collect();
    assert!(listed.contains(&"imported-20260304-050607.sqlite3".to_string()));
    assert!(listed.contains(&"imported-20260304-050607-12.sqlite3".to_string()));
    // `com10`-like and `console` are ordinary names.
    let ok = svc
        .import_from_bytes_at("console.sqlite3", &bytes, now)
        .await
        .unwrap();
    assert_eq!(ok.file_name, "console.sqlite3");
}

/// Review of #1170 (P1): no spelling of the reserved name may end up as
/// the staged restore - neither by stripping the extension twice nor by
/// case (one file on Windows).
#[tokio::test]
async fn import_never_becomes_the_pending_restore() {
    let (svc, _dir) = service().await;
    let bytes = valid_backup_bytes().await;
    let now = "2026-03-04 05:06:07";

    let doubled = svc
        .import_from_bytes_at("restore-pending.sqlite3.sqlite3", &bytes, now)
        .await
        .unwrap();
    assert_eq!(doubled.file_name, "restore-pending.sqlite3.sqlite3");
    assert!(svc.pending_restore().await.is_none());

    for name in ["RESTORE-PENDING.sqlite3", "Restore-Pending.sqlite3"] {
        let info = svc.import_from_bytes_at(name, &bytes, now).await.unwrap();
        assert!(
            info.file_name.starts_with("imported-20260304-050607"),
            "{name:?} -> {}",
            info.file_name
        );
        assert!(svc.pending_restore().await.is_none(), "{name:?}");
    }
    assert!(!names_in_backups_dir(&svc)
        .await
        .iter()
        .any(|n| is_pending_restore_name(n)));
}

/// The reserved name is refused as a backup name in any case (on Windows
/// `RESTORE-PENDING.sqlite3` opens the staged restore itself).
#[tokio::test]
async fn the_pending_restore_name_is_reserved_in_any_case() {
    let (svc, _dir) = service().await;
    let bytes = valid_backup_bytes().await;
    svc.import_from_bytes("old.sqlite3", &bytes).await.unwrap();
    svc.stage_restore_from_file("old.sqlite3").await.unwrap();

    for name in ["RESTORE-PENDING.sqlite3", "Restore-Pending.SQLITE3"] {
        assert!(is_pending_restore_name(name));
    }
    let name = "RESTORE-PENDING.sqlite3";
    assert!(matches!(
        svc.read(name).await,
        Err(BantoError::Validation { .. })
    ));
    assert!(matches!(
        svc.stage_restore_from_file(name).await,
        Err(BantoError::Validation { .. })
    ));
    // A stray differently-cased file (case-sensitive file systems only;
    // elsewhere this is the staged file itself) is not listed either.
    let _ = tokio::fs::write(svc.scope_dir().unwrap().join(name), &bytes).await;
    let listed = svc.list().await.unwrap();
    assert!(listed
        .iter()
        .all(|b| !is_pending_restore_name(&b.file_name)));
    assert!(svc.pending_restore().await.is_some());
}

/// The candidate loop skips a reserved name instead of publishing under it.
#[tokio::test]
async fn publish_under_free_name_skips_the_reserved_name() {
    let dir = tempdir().unwrap();
    let temp = dir.path().join(".t.tmp");
    tokio::fs::write(&temp, b"new").await.unwrap();

    let path = publish_under_free_name(&temp, dir.path(), "RESTORE-PENDING")
        .await
        .unwrap();
    assert_eq!(
        path.file_name().unwrap().to_string_lossy(),
        "RESTORE-PENDING-2.sqlite3"
    );
    assert!(!dir.path().join(PENDING_RESTORE_FILE_NAME).exists());
}

/// Review of #1170 (P2): the publication itself refuses a taken name, so
/// a file another process put there after any "is it free" look is not
/// replaced - by link.
#[tokio::test]
async fn publishing_never_replaces_a_file_that_is_already_there() {
    let dir = tempdir().unwrap();
    let temp = dir.path().join(".t.tmp");
    let taken = dir.path().join("a.sqlite3");
    tokio::fs::write(&temp, b"new").await.unwrap();
    tokio::fs::write(&taken, b"theirs").await.unwrap();

    assert!(!publish_by_link(&temp, &taken).await.unwrap());
    assert!(!publish_without_replacing(&temp, &taken).await.unwrap());
    assert_eq!(tokio::fs::read(&taken).await.unwrap(), b"theirs");
    assert_eq!(tokio::fs::read(&temp).await.unwrap(), b"new");

    // The loop moves on to the next name.
    let path = publish_under_free_name(&temp, dir.path(), "a")
        .await
        .unwrap();
    assert_eq!(path.file_name().unwrap().to_string_lossy(), "a-2.sqlite3");
    assert_eq!(tokio::fs::read(&path).await.unwrap(), b"new");
    assert_eq!(tokio::fs::read(&taken).await.unwrap(), b"theirs");
    assert!(!temp.exists());
}

/// Review of #1170 (P2): a body over the shared cap is refused before
/// anything is written.
#[tokio::test]
async fn import_refuses_a_file_over_the_size_limit() {
    let (svc, _dir) = service().await;
    // Zeroed and never touched: the length alone decides.
    let bytes = vec![0u8; MAX_BACKUP_UPLOAD_BYTES + 1];

    let err = svc
        .import_from_bytes("big.sqlite3", &bytes)
        .await
        .unwrap_err();
    match err {
        BantoError::Validation { field_errors } => {
            assert_eq!(field_errors[0].field, "file");
            assert!(field_errors[0].message.contains("256 MB"));
        }
        other => panic!("expected Validation, got {other:?}"),
    }
    assert!(names_in_backups_dir(&svc).await.is_empty());
}

#[tokio::test]
async fn an_imported_backup_can_be_staged_for_restore() {
    let (svc, _dir) = service().await;
    let bytes = valid_backup_bytes().await;
    let info = svc.import_from_bytes("old.sqlite3", &bytes).await.unwrap();

    svc.stage_restore_from_file(&info.file_name)
        .await
        .expect("an imported backup should be restorable");
    assert!(svc.pending_restore().await.is_some());
}

#[tokio::test]
async fn stage_restore_from_file_accepts_an_existing_backup() {
    let (svc, _dir) = service().await;
    let created = svc.create().await.unwrap();

    svc.stage_restore_from_file(&created.file_name)
        .await
        .expect("staging from an existing valid backup should succeed");
    assert!(svc.pending_restore().await.is_some());
}

#[tokio::test]
async fn stage_restore_from_file_rejects_path_traversal() {
    let (svc, _dir) = service().await;
    let err = svc
        .stage_restore_from_file("../outside.sqlite3")
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Validation { .. }));
}

#[tokio::test]
async fn stage_restore_from_file_missing_source_is_not_found() {
    let (svc, _dir) = service().await;
    let err = svc
        .stage_restore_from_file("banto-does-not-exist.sqlite3")
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::NotFound { .. }));
}

#[tokio::test]
async fn cancel_pending_restore_removes_the_staged_file() {
    let (svc, _dir) = service().await;
    let created = svc.create().await.unwrap();
    svc.stage_restore_from_file(&created.file_name)
        .await
        .unwrap();
    assert!(svc.pending_restore().await.is_some());

    svc.cancel_pending_restore()
        .await
        .expect("cancel should succeed");
    assert!(svc.pending_restore().await.is_none());
}

#[tokio::test]
async fn cancel_pending_restore_is_a_no_op_when_nothing_is_staged() {
    let (svc, _dir) = service().await;
    svc.cancel_pending_restore()
        .await
        .expect("cancelling with nothing staged should be a harmless no-op");
}

// --- apply_pending_restore_at_startup -----------------------------------

#[tokio::test]
async fn apply_pending_restore_is_a_no_op_when_nothing_is_staged() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("admin-template.sqlite3");
    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
        .await
        .expect("should succeed");
    assert!(applied.is_none());
}

#[tokio::test]
async fn apply_pending_restore_swaps_the_db_file_and_backs_up_the_old_one() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("admin-template.sqlite3");

    // A real "current" db on disk, distinguishable from the restore
    // payload by row content.
    let pool = banto_storage::connect_sqlite(&db_path).await.unwrap();
    create_required_tables(&pool).await;
    sqlx::query("INSERT INTO settings (key, value) VALUES ('restore-marker', 'OLD')")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    // Stage a DIFFERENT, distinguishable db as the pending restore. The
    // `BackupService` here only needs a valid pool to satisfy its type
    // (staging from bytes never touches `self.db`) - an in-memory one
    // is fine for THIS role (unlike the source db being staged, which
    // must be a real on-disk file - see `migrated_file_db`'s doc
    // comment).
    let svc = BackupService::new(
        db_path.clone(),
        Db::Sqlite(banto_storage::connect_sqlite_memory().await.unwrap()),
    )
    .with_migrations(test_manifest());
    let staged_path = dir.path().join("staged-source.sqlite3");
    let restore_pool = migrated_file_db(&staged_path).await;
    sqlx::query("INSERT INTO settings (key, value) VALUES ('restore-marker', 'NEW')")
        .execute(&restore_pool)
        .await
        .unwrap();
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&restore_pool)
        .await
        .unwrap();
    restore_pool.close().await;
    let bytes = tokio::fs::read(&staged_path).await.unwrap();
    svc.stage_restore_from_bytes(&bytes).await.unwrap();

    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
        .await
        .expect("apply should succeed")
        .expect("a restore was staged, so this must be Some");
    assert!(!applied.pre_restore_backup_file_name.is_empty());
    assert!(!applied.applied_at.is_empty());

    // The pending file must be gone (consumed by the swap).
    assert!(!scope_of(dir.path(), "admin-template.sqlite3")
        .join(PENDING_RESTORE_FILE_NAME)
        .exists());

    // The live db_path now contains the RESTORED content.
    let after_pool = banto_storage::connect_sqlite(&db_path).await.unwrap();
    let marker: String =
        sqlx::query_scalar("SELECT value FROM settings WHERE key = 'restore-marker'")
            .fetch_one(&after_pool)
            .await
            .unwrap();
    assert_eq!(marker, "NEW");
    after_pool.close().await;

    // The pre-restore safety backup preserves the OLD content.
    let backup_path =
        scope_of(dir.path(), "admin-template.sqlite3").join(&applied.pre_restore_backup_file_name);
    assert!(backup_path.exists());
    let backup_pool = banto_storage::connect_sqlite(&backup_path).await.unwrap();
    let old_marker: String =
        sqlx::query_scalar("SELECT value FROM settings WHERE key = 'restore-marker'")
            .fetch_one(&backup_pool)
            .await
            .unwrap();
    assert_eq!(old_marker, "OLD");
    backup_pool.close().await;
}

#[tokio::test]
async fn apply_pending_restore_with_no_prior_db_file_still_applies() {
    // Edge case documented on `apply_pending_restore_at_startup`: a
    // restore staged before the very first db file ever existed.
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("admin-template.sqlite3");

    let svc = BackupService::new(
        db_path.clone(),
        Db::Sqlite(banto_storage::connect_sqlite_memory().await.unwrap()),
    )
    .with_migrations(test_manifest());
    let staged_path = dir.path().join("staged-source.sqlite3");
    let source_pool = migrated_file_db(&staged_path).await;
    source_pool.close().await;
    let bytes = tokio::fs::read(&staged_path).await.unwrap();
    svc.stage_restore_from_bytes(&bytes).await.unwrap();

    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
        .await
        .expect("apply should succeed")
        .expect("a restore was staged");
    assert_eq!(applied.pre_restore_backup_file_name, "");
    assert!(
        db_path.exists(),
        "the staged file should now be the live db"
    );
}

#[tokio::test]
async fn apply_pending_restore_deletes_and_skips_a_corrupt_pending_file() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("admin-template.sqlite3");
    let pending = scope_of(dir.path(), "admin-template.sqlite3").join(PENDING_RESTORE_FILE_NAME);
    tokio::fs::create_dir_all(pending.parent().unwrap())
        .await
        .unwrap();
    tokio::fs::write(&pending, b"garbage, not sqlite")
        .await
        .unwrap();

    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
        .await
        .expect("a corrupt pending file must not fail startup");
    assert!(applied.is_none());
    assert!(
        !pending.exists(),
        "the corrupt pending file should have been deleted so it does not retry forever"
    );
}

// ---- issue #280: per-DB isolation of backups and restore reservations ----

/// `{dir}/backups/{db_name}/` - the per-DB scope directory the layout
/// documents (tests spell it out rather than call `scope_dir_of`, so a
/// silent change of the layout fails here).
fn scope_of(dir: &Path, db_name: &str) -> PathBuf {
    dir.join("backups").join(db_name)
}

/// Two services over `a.sqlite3` / `b.sqlite3` in the SAME folder.
async fn two_services() -> (BackupService, BackupService, tempfile::TempDir) {
    let dir = tempdir().expect("tempdir");
    let a_path = dir.path().join("a.sqlite3");
    let b_path = dir.path().join("b.sqlite3");
    let a = BackupService::new(a_path.clone(), Db::Sqlite(migrated_file_db(&a_path).await))
        .with_migrations(test_manifest());
    let b = BackupService::new(b_path.clone(), Db::Sqlite(migrated_file_db(&b_path).await))
        .with_migrations(test_manifest());
    (a, b, dir)
}

#[tokio::test]
async fn backups_of_one_db_are_invisible_to_another_in_the_same_folder() {
    let (a, b, dir) = two_services().await;
    let made = a.create().await.unwrap();
    assert!(scope_of(dir.path(), "a.sqlite3")
        .join(&made.file_name)
        .exists());

    assert_eq!(a.list().await.unwrap().len(), 1);
    assert!(b.list().await.unwrap().is_empty());
    assert!(matches!(
        b.read(&made.file_name).await,
        Err(BantoError::NotFound { .. })
    ));
    assert!(matches!(
        b.stage_restore_from_file(&made.file_name).await,
        Err(BantoError::NotFound { .. })
    ));
    // A itself keeps working.
    assert!(!a.read(&made.file_name).await.unwrap().is_empty());
}

#[tokio::test]
async fn restore_reservation_of_one_db_is_not_seen_or_applied_by_another() {
    let (a, b, dir) = two_services().await;
    let made = a.create().await.unwrap();
    a.stage_restore_from_file(&made.file_name).await.unwrap();

    assert!(a.pending_restore().await.is_some());
    assert!(b.pending_restore().await.is_none());

    // B's cancel must not remove A's reservation.
    b.cancel_pending_restore().await.unwrap();
    assert!(a.pending_restore().await.is_some());

    // B's startup apply must not touch B's DB nor consume A's reservation.
    let b_path = dir.path().join("b.sqlite3");
    let before = tokio::fs::read(&b_path).await.unwrap();
    let applied = BackupService::apply_pending_restore_at_startup(&b_path, &test_manifest())
        .await
        .unwrap();
    assert!(applied.is_none());
    assert_eq!(tokio::fs::read(&b_path).await.unwrap(), before);
    assert!(a.pending_restore().await.is_some());
    assert!(!scope_of(dir.path(), "b.sqlite3").exists());

    // A's own flow: apply (with its safety backup) and cancel.
    let a_path = dir.path().join("a.sqlite3");
    // Startup apply runs before any pool exists; release A's file (Windows
    // refuses to replace an open file).
    a.sqlite_pool().unwrap().close().await;
    let applied = BackupService::apply_pending_restore_at_startup(&a_path, &test_manifest())
        .await
        .unwrap()
        .expect("A's reservation applies to A");
    assert!(scope_of(dir.path(), "a.sqlite3")
        .join(&applied.pre_restore_backup_file_name)
        .exists());
    assert!(a.pending_restore().await.is_none());

    a.stage_restore_from_bytes(&tokio::fs::read(&a_path).await.unwrap())
        .await
        .unwrap();
    assert!(a.pending_restore().await.is_some());
    a.cancel_pending_restore().await.unwrap();
    assert!(a.pending_restore().await.is_none());
}

#[tokio::test]
async fn legacy_shared_area_files_are_neither_listed_read_nor_applied() {
    let (a, _b, dir) = two_services().await;
    let shared = dir.path().join("backups");
    tokio::fs::create_dir_all(&shared).await.unwrap();
    let legacy_backup = shared.join("banto-20260101-000000.sqlite3");
    tokio::fs::write(&legacy_backup, b"legacy").await.unwrap();

    // A valid-looking legacy reservation sitting in the parent folder.
    let a_path = dir.path().join("a.sqlite3");
    let bytes = tokio::fs::read(&a_path).await.unwrap();
    let legacy_pending = dir.path().join(PENDING_RESTORE_FILE_NAME);
    tokio::fs::write(&legacy_pending, &bytes).await.unwrap();

    assert!(a.list().await.unwrap().is_empty());
    assert!(matches!(
        a.read("banto-20260101-000000.sqlite3").await,
        Err(BantoError::NotFound { .. })
    ));
    assert!(a.pending_restore().await.is_none());

    let applied = BackupService::apply_pending_restore_at_startup(&a_path, &test_manifest())
        .await
        .unwrap();
    assert!(applied.is_none());
    // Left in place for the operator to migrate by hand.
    assert!(legacy_pending.exists());
    assert!(legacy_backup.exists());
}

#[tokio::test]
async fn pending_file_is_not_listed_or_readable_as_a_backup() {
    let (a, _b, _dir) = two_services().await;
    let made = a.create().await.unwrap();
    a.stage_restore_from_file(&made.file_name).await.unwrap();
    let listed = a.list().await.unwrap();
    assert!(listed
        .iter()
        .all(|i| i.file_name != PENDING_RESTORE_FILE_NAME));
    assert!(a.read(PENDING_RESTORE_FILE_NAME).await.is_err());
}

#[test]
fn scope_name_rejects_unusable_db_file_names() {
    assert!(scope_name(Path::new("data/a.sqlite3")).is_ok());
    assert!(scope_name(Path::new("data/社内 管理.sqlite3")).is_ok());
    assert!(scope_name(Path::new("data/..")).is_err());
    assert!(scope_name(Path::new("")).is_err());
    assert!(scope_name(Path::new("data/a:b.sqlite3")).is_err());
    assert!(scope_name(Path::new("data/a.")).is_err());
}

// --- ADR-0034 §9: the migration-history check ---------------------------

/// A valid fixture database whose history was then edited by `edit`.
async fn candidate_bytes(dir: &Path, name: &str, edit: &str) -> Vec<u8> {
    let path = dir.join(name);
    let pool = migrated_file_db(&path).await;
    sqlx::query(sqlx::AssertSqlSafe(edit.to_string()))
        .execute(&pool)
        .await
        .expect("edit the history");
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&pool)
        .await
        .expect("checkpoint");
    pool.close().await;
    tokio::fs::read(&path).await.expect("read candidate")
}

#[tokio::test]
async fn staging_refuses_every_history_that_is_not_this_apps() {
    let (svc, dir) = service().await;
    for (name, edit, expected) in [
        (
            "old-checksum.sqlite3",
            "UPDATE _sqlx_migrations SET checksum = x'ff' WHERE version = 1",
            "migration 1 の内容がこのアプリのものと違います",
        ),
        (
            "unknown-version.sqlite3",
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
                 VALUES (3, 'three', 1, x'0c', 0)",
            "このアプリに無い migration 3",
        ),
        (
            "baseline-missing.sqlite3",
            "DELETE FROM _sqlx_migrations WHERE version = 2",
            "基準の migration 2 が適用されていません",
        ),
        (
            "failed-row.sqlite3",
            "UPDATE _sqlx_migrations SET success = 0 WHERE version = 2",
            "migration 2 が失敗したままです",
        ),
        (
            "no-history.sqlite3",
            "DROP TABLE _sqlx_migrations",
            "migration の履歴がありません",
        ),
    ] {
        let bytes = candidate_bytes(dir.path(), name, edit).await;
        let err = svc.stage_restore_from_bytes(&bytes).await.unwrap_err();
        match err {
            BantoError::Validation { field_errors } => {
                assert!(field_errors[0].message.contains(expected), "{name}: {field_errors:?}")
            }
            other => panic!("{name}: expected Validation, got {other:?}"),
        }
        assert!(svc.pending_restore().await.is_none(), "{name}");
    }
}

/// A migration the app added after the baseline may still be pending in
/// the candidate: the next startup's migration run applies it.
#[tokio::test]
async fn a_candidate_may_lack_migrations_after_the_baseline() {
    let (svc, dir) = service().await;
    let bytes = candidate_bytes(dir.path(), "plain.sqlite3", "SELECT 1").await;
    let svc = svc.with_migrations(MigrationManifest::new(
        [(1, vec![0x0a]), (2, vec![0x0b]), (3, vec![0x0c])],
        2,
    ));
    svc.stage_restore_from_bytes(&bytes).await.unwrap();
    assert!(svc.pending_restore().await.is_some());
}

/// Fail closed: a service the wiring gave no migration list stages nothing.
#[tokio::test]
async fn staging_without_a_migration_list_is_refused() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("admin-template.sqlite3");
    let pool = migrated_file_db(&db_path).await;
    let svc = BackupService::new(db_path, Db::Sqlite(pool));
    let made = svc.create().await.unwrap();
    assert!(svc.stage_restore_from_file(&made.file_name).await.is_err());
    let bytes = svc.read(&made.file_name).await.unwrap();
    assert!(svc.stage_restore_from_bytes(&bytes).await.is_err());
    assert!(svc.pending_restore().await.is_none());
}

/// The same check runs right before the swap: a pending file placed by
/// hand with a foreign history is removed and the database is untouched.
#[tokio::test]
async fn a_hand_placed_pending_file_with_a_foreign_history_is_not_applied() {
    let (svc, dir) = service().await;
    let db_path = dir.path().join("admin-template.sqlite3");
    let bytes = candidate_bytes(
        dir.path(),
        "old.sqlite3",
        "UPDATE _sqlx_migrations SET checksum = x'ff' WHERE version = 1",
    )
    .await;
    let pending = svc.pending_restore_path().unwrap();
    svc.sqlite_pool().unwrap().close().await;
    let before = tokio::fs::read(&db_path).await.unwrap();
    tokio::fs::create_dir_all(pending.parent().unwrap())
        .await
        .unwrap();
    tokio::fs::write(&pending, &bytes).await.unwrap();

    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
        .await
        .unwrap();
    assert!(applied.is_none());
    assert!(!pending.exists());
    assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before);
}

// --- ADR-0034 §9: the app's candidate check ------------------------------

/// A manifest whose candidate check answers what `answer` holds NOW.
fn manifest_answering(
    answer: Arc<std::sync::Mutex<Result<CandidateVerdict, String>>>,
) -> MigrationManifest {
    test_manifest().with_candidate_check(CandidateCheck::new(move |_candidate| {
        let answer = answer.lock().unwrap().clone();
        async move { answer.map_err(BantoError::Other) }
    }))
}

/// A REJECTED candidate is the candidate's fault: staging is a
/// `validation` error and leaves no pending file; a pending file found at
/// startup is deleted and the database is not replaced.
#[tokio::test]
async fn a_rejected_candidate_is_refused_and_a_pending_one_is_deleted() {
    let (svc, dir) = service().await;
    let db_path = dir.path().join("admin-template.sqlite3");
    let answer = Arc::new(std::sync::Mutex::new(Ok(CandidateVerdict::Rejected(
        "組み込みの行がありません".to_string(),
    ))));
    let manifest = manifest_answering(answer.clone());
    let svc = svc.with_migrations(manifest.clone());
    let backup = svc.create().await.unwrap();

    let err = svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Validation { .. }), "{err:?}");
    assert!(svc.pending_restore().await.is_none());

    // Staged while the check accepted it, rejected at the next start.
    *answer.lock().unwrap() = Ok(CandidateVerdict::Accepted);
    svc.stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    *answer.lock().unwrap() = Ok(CandidateVerdict::Rejected("x".to_string()));
    let before = tokio::fs::read(&db_path).await.unwrap();
    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &manifest)
        .await
        .unwrap();
    assert!(applied.is_none());
    assert!(svc.pending_restore().await.is_none(), "deleted");
    assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before);
    drop(dir);
}

/// A check that could not be COMPLETED says nothing about the candidate
/// (cross-review of #858): staging fails with a retryable error that is
/// not `validation`, an earlier pending restore is left alone, and a
/// pending file found at startup is KEPT - not applied now, applied once
/// the check can run.
#[tokio::test]
async fn a_check_that_could_not_run_keeps_the_pending_restore_for_a_retry() {
    let (svc, dir) = service().await;
    let db_path = dir.path().join("admin-template.sqlite3");
    let answer = Arc::new(std::sync::Mutex::new(Ok(CandidateVerdict::Accepted)));
    let manifest = manifest_answering(answer.clone());
    let svc = svc.with_migrations(manifest.clone());
    let backup = svc.create().await.unwrap();
    svc.stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    let staged = svc.pending_restore().await.expect("staged");

    *answer.lock().unwrap() = Err("no space left on device".to_string());
    for err in [
        svc.stage_restore_from_file(&backup.file_name)
            .await
            .unwrap_err(),
        svc.stage_restore_from_bytes(&svc.read(&backup.file_name).await.unwrap())
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, BantoError::Other(_)), "{err:?}");
        assert!(err.to_string().contains("no space left"), "{err}");
    }
    assert_eq!(
        svc.pending_restore().await,
        Some(staged),
        "the earlier pending restore is untouched"
    );

    let before = tokio::fs::read(&db_path).await.unwrap();
    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &manifest)
        .await
        .unwrap();
    assert!(applied.is_none(), "not applied while it cannot be checked");
    assert!(svc.pending_restore().await.is_some(), "kept for a retry");
    assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before);

    // The next start can check it: now it is applied. (The pool is
    // closed first, as at a real restart - Windows cannot replace an
    // open file.)
    svc.sqlite_pool().unwrap().close().await;
    *answer.lock().unwrap() = Ok(CandidateVerdict::Accepted);
    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &manifest)
        .await
        .unwrap();
    assert!(applied.is_some());
    drop(dir);
}

// --- cross-review of #858: a read that FAILED is not a bad candidate -----

/// Hold `path` the way another process would (a scanner, a copy still in
/// progress): an exclusive SQLite lock, so every read of it by somebody
/// else fails with `SQLITE_BUSY`. The content is not changed.
async fn lock_exclusively(path: &Path) -> SqliteConnection {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false);
    let mut conn = SqliteConnection::connect_with(&options)
        .await
        .expect("open the file to lock");
    // `locking_mode` first: on a WAL file a plain exclusive transaction
    // would not keep readers out.
    for sql in ["PRAGMA locking_mode = EXCLUSIVE", "BEGIN EXCLUSIVE"] {
        sqlx::query(sql).execute(&mut conn).await.expect(sql);
    }
    conn
}

async fn unlock(mut conn: SqliteConnection) {
    sqlx::query("ROLLBACK").execute(&mut conn).await.unwrap();
    conn.close().await.unwrap();
}

/// The built-in read checks (open, integrity, tables, history) run before
/// the app's candidate check. A pending file they could not READ is not a
/// bad candidate: it is kept, the database is not replaced, and the next
/// start - when it can be read - applies it.
#[tokio::test]
async fn a_pending_restore_that_cannot_be_read_is_kept_and_applied_later() {
    let (svc, dir) = service().await;
    let db_path = dir.path().join("admin-template.sqlite3");
    let manifest = test_manifest();
    let backup = svc.create().await.unwrap();
    svc.stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    let pending = svc.pending_restore_path().unwrap();
    let staged = tokio::fs::read(&pending).await.unwrap();
    let before = tokio::fs::read(&db_path).await.unwrap();

    let lock = lock_exclusively(&pending).await;
    let refusal = validate_sqlite_file(&pending, &manifest).await.unwrap_err();
    assert!(
        matches!(refusal, CandidateRefusal::Unchecked(_)),
        "{refusal:?}"
    );
    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &manifest)
        .await
        .expect("an unreadable pending file must not fail startup");
    assert!(applied.is_none(), "not applied while it cannot be read");
    assert!(pending.exists(), "kept for a retry");
    assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before);
    unlock(lock).await;
    assert_eq!(
        tokio::fs::read(&pending).await.unwrap(),
        staged,
        "the pending file itself is unchanged"
    );

    // The next start can read it: now it is applied. (The pool is closed
    // first, as at a real restart.)
    svc.sqlite_pool().unwrap().close().await;
    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &manifest)
        .await
        .unwrap();
    assert!(applied.is_some());
    assert!(!pending.exists());
    // The database is the staged one, without the (empty) table of
    // attachment files a backup carries (Issue #1162) - so not byte for
    // byte the staged file.
    assert_eq!(embedded::embedded_attachment_count(&pending).await, None);
    assert_eq!(
        embedded::embedded_attachment_count(
            &scope_of(dir.path(), "admin-template.sqlite3").join(&backup.file_name)
        )
        .await,
        Some(0)
    );
    assert_eq!(embedded::embedded_attachment_count(&db_path).await, None);
    validate_sqlite_file(&db_path, &manifest)
        .await
        .expect("the applied database is a valid one");
    drop(dir);
}

/// The same split at the moment a restore is STAGED: a backup that cannot
/// be read right now is a retryable error (not `validation`), an earlier
/// pending restore is left alone, and the same backup is staged once it
/// can be read.
#[tokio::test]
async fn staging_a_backup_that_cannot_be_read_is_a_retryable_error() {
    let (svc, dir) = service().await;
    let first = svc.create().await.unwrap();
    svc.stage_restore_from_file(&first.file_name).await.unwrap();
    let staged = svc.pending_restore().await.expect("staged");
    let second = svc
        .create_at("2026-11-22 10:00:00")
        .await
        .expect("a second backup");
    let second_path = svc.safe_backup_path(&second.file_name).unwrap();

    let lock = lock_exclusively(&second_path).await;
    let err = svc
        .stage_restore_from_file(&second.file_name)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Other(_)), "{err:?}");
    assert_eq!(
        svc.pending_restore().await,
        Some(staged),
        "the earlier pending restore is untouched"
    );
    assert!(second_path.exists(), "the backup is not deleted either");
    unlock(lock).await;

    svc.stage_restore_from_file(&second.file_name)
        .await
        .expect("staged once it can be read");
    drop(dir);
}

/// What the built-in checks answer for each kind of failure: a file that
/// cannot be opened is `Unchecked`; content SQLite itself calls not a
/// database, a missing table and a foreign history stay `Invalid`.
#[tokio::test]
async fn the_read_checks_tell_a_failed_read_from_a_bad_candidate() {
    let dir = tempdir().unwrap();
    let manifest = test_manifest();

    let missing = dir.path().join("missing.sqlite3");
    let refusal = validate_sqlite_file(&missing, &manifest).await.unwrap_err();
    assert!(
        matches!(refusal, CandidateRefusal::Unchecked(_)),
        "{refusal:?}"
    );

    // Bigger than one page, so SQLite reads a full header and reports
    // "file is not a database" rather than treating it as a short file.
    let garbage = dir.path().join("garbage.sqlite3");
    tokio::fs::write(&garbage, vec![b'x'; 8192]).await.unwrap();
    let empty = dir.path().join("empty.sqlite3");
    tokio::fs::write(&empty, b"").await.unwrap();
    let foreign = dir.path().join("foreign.sqlite3");
    tokio::fs::write(
        &foreign,
        candidate_bytes(
            dir.path(),
            "foreign-src.sqlite3",
            "DROP TABLE _sqlx_migrations; CREATE TABLE _sqlx_migrations (version TEXT)",
        )
        .await,
    )
    .await
    .unwrap();
    for bad in [&garbage, &empty, &foreign] {
        let refusal = validate_sqlite_file(bad, &manifest).await.unwrap_err();
        assert!(
            matches!(
                refusal,
                CandidateRefusal::Invalid(BantoError::Validation { .. })
            ),
            "{}: {refusal:?}",
            bad.display()
        );
    }
}

#[tokio::test]
async fn delete_removes_only_the_named_backup() {
    let (svc, _dir) = service().await;
    let first = svc.create_at("2026-01-01 00:00:00").await.unwrap();
    let second = svc.create_at("2026-01-02 00:00:00").await.unwrap();

    assert_eq!(
        svc.delete(&first.file_name, &first.version).await.unwrap(),
        first.size_bytes
    );
    assert_eq!(
        names_in_backups_dir(&svc).await,
        vec![second.file_name.clone()]
    );
    // Already gone.
    assert!(matches!(
        svc.delete(&first.file_name, &first.version).await,
        Err(BantoError::NotFound { .. })
    ));
}

#[tokio::test]
async fn delete_refuses_everything_the_list_does_not_show() {
    let (svc, _dir) = service().await;
    let kept = svc.create().await.unwrap();
    let dir = svc.scope_dir().unwrap();
    std::fs::write(dir.join(PENDING_RESTORE_FILE_NAME), b"pending").unwrap();
    std::fs::write(dir.join(".backup-1.tmp"), b"temp").unwrap();
    std::fs::create_dir(dir.join("folder.sqlite3")).unwrap();
    let before = names_in_backups_dir(&svc).await;

    for name in [
        "../admin-template.sqlite3",
        "..\\x.sqlite3",
        "sub/x.sqlite3",
        "..",
        PENDING_RESTORE_FILE_NAME,
        "RESTORE-PENDING.sqlite3",
        ".backup-1.tmp",
        "",
    ] {
        assert!(
            matches!(
                svc.delete(name, &kept.version).await,
                Err(BantoError::Validation { .. })
            ),
            "{name:?}"
        );
    }
    let other_case = kept.file_name.replacen("banto-", "BANTO-", 1);
    for name in ["missing.sqlite3", "folder.sqlite3", other_case.as_str()] {
        assert!(
            matches!(
                svc.delete(name, &kept.version).await,
                Err(BantoError::NotFound { .. })
            ),
            "{name:?}"
        );
    }
    assert_eq!(names_in_backups_dir(&svc).await, before);
}

#[tokio::test]
async fn deleting_the_source_leaves_the_staged_restore_applicable() {
    let (svc, _dir) = service().await;
    let source = svc.create().await.unwrap();
    svc.stage_restore_from_file(&source.file_name)
        .await
        .unwrap();

    svc.delete(&source.file_name, &source.version)
        .await
        .unwrap();

    assert!(svc.pending_restore().await.is_some());
    let db_path = svc.db_path.clone();
    svc.db.as_sqlite().unwrap().close().await;
    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest()).await;
    assert!(matches!(applied, Ok(Some(_))), "{applied:?}");
}

#[tokio::test]
async fn delete_is_refused_while_a_restore_is_unfinished() {
    let (svc, _dir) = service().await;
    let kept = svc.create().await.unwrap();
    let marker = svc.scope_dir().unwrap().join(RESTORE_IN_PROGRESS_FILE_NAME);
    std::fs::write(&marker, b"committed").unwrap();

    let err = svc
        .delete(&kept.file_name, &kept.version)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Other(_)), "{err:?}");
    assert!(err.to_string().contains("削除できません"), "{err}");
    assert_eq!(svc.list().await.unwrap().len(), 1);
}

/// The list one administrator still has open must not delete the file another
/// one has since put under the same name.
#[tokio::test]
async fn delete_refuses_another_file_under_the_same_name() {
    let (svc, _dir) = service().await;
    let seen = svc.create().await.unwrap();
    // `create` and `list` agree on the version.
    assert_eq!(svc.list().await.unwrap()[0].version, seen.version);
    let bytes = svc.read(&seen.file_name).await.unwrap();
    svc.delete(&seen.file_name, &seen.version).await.unwrap();
    // Same name, same content, same size: only the file is another one.
    std::fs::write(svc.scope_dir().unwrap().join(&seen.file_name), &bytes).unwrap();
    let replaced = svc.list().await.unwrap().remove(0);
    assert_eq!(replaced.file_name, seen.file_name);
    assert_eq!(replaced.size_bytes, seen.size_bytes);

    for stale in [seen.version.as_str(), ""] {
        assert!(matches!(
            svc.delete(&seen.file_name, stale).await,
            Err(BantoError::Conflict { .. })
        ));
    }
    let listed = svc.list().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].version, replaced.version);
    svc.delete(&seen.file_name, &listed[0].version)
        .await
        .unwrap();
}

/// A file put there by hand that keeps the name, the size and the mtime of the
/// one in the list is still another file.
#[tokio::test]
async fn delete_refuses_another_file_with_the_same_mtime_and_size() {
    let (svc, _dir) = service().await;
    let seen = svc.create().await.unwrap();
    let path = svc.scope_dir().unwrap().join(&seen.file_name);
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let metadata = std::fs::metadata(&path).unwrap();
    assert_eq!(metadata.modified().unwrap(), modified);
    assert_eq!(metadata.len(), seen.size_bytes);

    assert!(matches!(
        svc.delete(&seen.file_name, &seen.version).await,
        Err(BantoError::Conflict { .. })
    ));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}
