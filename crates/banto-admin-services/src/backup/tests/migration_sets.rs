//! Restore validation per migration set, and the guard that keeps a pending
//! restore away from an existing database of another set (ADR-0042 段 B6b).
//!
//! This crate owns no migrations (conventions §11), so the two sets are
//! fixtures: the "standard" one is `create_required_tables` + `test_manifest`
//! (with `users`), the "joiner" one is made here - the foundation tables
//! without `users`, and a history of its own. The real joiner set is 段 B6c.

use super::*;

const JOINER_TABLES: [&str; 3] = ["settings", "audit_log", "ui_settings"];

/// The joiner fixture's migration list: two migrations, numbered from 1 like
/// the standard fixture's, with other checksums.
fn joiner_manifest() -> MigrationManifest {
    MigrationManifest::new([(1, vec![0x1a]), (2, vec![0x1b])], 2)
        .with_required_tables(JOINER_TABLES)
}

const ATTACHMENTS_DDL: &str = "CREATE TABLE attachments (\
     id INTEGER PRIMARY KEY AUTOINCREMENT, resource TEXT NOT NULL, \
     resource_id TEXT NOT NULL, file_name TEXT NOT NULL, mime TEXT NOT NULL, \
     size_bytes INTEGER NOT NULL, sha256 TEXT NOT NULL, \
     has_thumbnail INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, \
     created_by TEXT)";

/// An on-disk database of the joiner fixture set: no `users`.
async fn joiner_file_db(path: &Path) -> SqlitePool {
    let pool = banto_storage::connect_sqlite(path)
        .await
        .expect("connect_sqlite");
    for ddl in [
        "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
        "CREATE TABLE audit_log (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         ts TEXT NOT NULL DEFAULT (datetime('now')), actor_uid TEXT, \
         action TEXT NOT NULL, resource TEXT NOT NULL, origin TEXT NOT NULL)",
        "CREATE TABLE ui_settings (owner TEXT NOT NULL, key TEXT NOT NULL, \
         value TEXT NOT NULL, revision TEXT NOT NULL, account_uid TEXT, \
         PRIMARY KEY (owner, key))",
        "CREATE TABLE _sqlx_migrations (version BIGINT PRIMARY KEY, \
         description TEXT NOT NULL, installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, \
         success BOOLEAN NOT NULL, checksum BLOB NOT NULL, execution_time BIGINT NOT NULL)",
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
         VALUES (1, 'one', 1, x'1a', 0), (2, 'two', 1, x'1b', 0)",
    ] {
        sqlx::query(ddl).execute(&pool).await.expect("joiner ddl");
    }
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&pool)
        .await
        .expect("checkpoint");
    pool
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Set {
    Standard,
    Joiner,
}

impl Set {
    fn manifest(self) -> MigrationManifest {
        match self {
            Set::Standard => test_manifest(),
            Set::Joiner => joiner_manifest(),
        }
    }

    async fn file_db(self, path: &Path) -> SqlitePool {
        match self {
            Set::Standard => migrated_file_db(path).await,
            Set::Joiner => joiner_file_db(path).await,
        }
    }
}

/// One installation: a database of `set` with one attachment (row + file),
/// and a service wired with the manifest of the same set.
struct Site {
    svc: BackupService,
    dir: tempfile::TempDir,
    db_path: PathBuf,
    attachments: PathBuf,
}

async fn site(set: Set, body: &[u8]) -> Site {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("admin-template.sqlite3");
    let pool = set.file_db(&db_path).await;
    sqlx::query(ATTACHMENTS_DDL).execute(&pool).await.unwrap();
    let attachments = dir.path().join("attachments");
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO attachments (resource, resource_id, file_name, mime, size_bytes, sha256, \
         has_thumbnail, created_at) VALUES ('items', '1', 'a.bin', 'application/octet-stream', \
         ?, ?, 0, '2026-12-12T00:00:00Z') RETURNING id",
    )
    .bind(body.len() as i64)
    .bind(embedded::sha256_hex(body))
    .fetch_one(&pool)
    .await
    .unwrap();
    tokio::fs::create_dir_all(&attachments).await.unwrap();
    tokio::fs::write(attachments.join(id.to_string()), body)
        .await
        .unwrap();
    let svc = BackupService::new(db_path.clone(), Db::Sqlite(pool))
        .with_migrations(set.manifest())
        .with_attachments_dir(attachments.clone());
    Site {
        svc,
        dir,
        db_path,
        attachments,
    }
}

impl Site {
    fn pending(&self) -> PathBuf {
        scope_of(self.dir.path(), "admin-template.sqlite3").join(PENDING_RESTORE_FILE_NAME)
    }

    async fn close(&self) {
        self.svc.sqlite_pool().unwrap().close().await;
    }

    /// Every file of the attachments directory with its bytes, sorted.
    fn attachment_files(&self) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&self.attachments)
            .unwrap()
            .flatten()
            .map(|e| {
                (
                    e.file_name().to_string_lossy().to_string(),
                    std::fs::read(e.path()).unwrap(),
                )
            })
            .collect();
        files.sort();
        files
    }

    /// The names next to the database that a restore would add: `-wal` /
    /// `-shm` sidecars, `attachments.*` siblings.
    fn dir_names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }
}

/// A backup of a `reservation_set` installation - valid for that set's
/// manifest, attachment file included - placed as the pending restore of a
/// `target_set` installation, and a start of a build that selected
/// `reservation_set`. Returns what the start answered and the target site,
/// with the target's bytes from before.
async fn start_on_another_sets_database(
    target_set: Set,
    reservation_set: Set,
) -> (
    Result<Option<AppliedRestoreInfo>, StartupRestoreError>,
    Site,
    Vec<u8>,
    Vec<(String, Vec<u8>)>,
    Vec<u8>,
) {
    let source = site(reservation_set, b"from the backup").await;
    let backup = source.svc.create().await.unwrap();
    assert_eq!(backup.attachment_count, Some(1));
    let backup_bytes = source.svc.read(&backup.file_name).await.unwrap();
    source.close().await;

    let target = site(target_set, b"the target's own file").await;
    target.close().await;
    tokio::fs::create_dir_all(target.pending().parent().unwrap())
        .await
        .unwrap();
    tokio::fs::write(target.pending(), &backup_bytes)
        .await
        .unwrap();
    let db_before = tokio::fs::read(&target.db_path).await.unwrap();
    let files_before = target.attachment_files();

    let result = BackupService::apply_pending_restore_at_startup_with_attachments(
        &target.db_path,
        &reservation_set.manifest(),
        Some(&target.attachments),
    )
    .await;
    (result, target, db_before, files_before, backup_bytes)
}

async fn assert_refused_and_untouched(target_set: Set, reservation_set: Set) {
    let (result, target, db_before, files_before, backup_bytes) =
        start_on_another_sets_database(target_set, reservation_set).await;
    let err = result.expect_err("a restore onto another set's database is refused");
    assert!(!err.must_stop_startup(), "nothing is out of place: {err}");
    let StartupRestoreError::NotApplied(BantoError::Validation {
        field_errors: fields,
    }) = err
    else {
        panic!("expected NotApplied(Validation)");
    };
    assert!(
        fields[0]
            .message
            .contains("migration の組のものではありません"),
        "{}",
        fields[0].message
    );
    // The database: the same bytes, and no sidecar or pre-restore copy made.
    assert_eq!(tokio::fs::read(&target.db_path).await.unwrap(), db_before);
    assert_eq!(
        target.dir_names(),
        ["admin-template.sqlite3", "attachments", "backups"]
    );
    // The attachments: the same files with the same bytes.
    assert_eq!(target.attachment_files(), files_before);
    // The reservation is kept as it was, and no pre-restore backup was taken.
    assert_eq!(
        tokio::fs::read(target.pending()).await.unwrap(),
        backup_bytes
    );
    let scope = target.pending().parent().unwrap().to_path_buf();
    assert_eq!(
        std::fs::read_dir(scope).unwrap().count(),
        1,
        "only the pending file is in the backup area"
    );
}

/// 受け入れ（ADR-0042 段 B6b）: a build that selected the joiner set points at
/// a standard database by mistake, with a reservation that is valid for the
/// joiner set.
#[tokio::test]
async fn a_joiner_reservation_is_not_applied_onto_a_standard_database() {
    assert_refused_and_untouched(Set::Standard, Set::Joiner).await;
}

/// The other direction: a standard build, a joiner database.
#[tokio::test]
async fn a_standard_reservation_is_not_applied_onto_a_joiner_database() {
    assert_refused_and_untouched(Set::Joiner, Set::Standard).await;
}

/// The same set is restored over as before - the attachment file included.
#[tokio::test]
async fn a_reservation_is_applied_onto_a_database_of_the_same_set() {
    for set in [Set::Standard, Set::Joiner] {
        let (result, target, _, _, _) = start_on_another_sets_database(set, set).await;
        let applied = result.expect("apply").expect("applied");
        assert_eq!(applied.restored_attachment_count, Some(1), "{set:?}");
        assert!(!target.pending().exists());
        assert_eq!(
            target.attachment_files(),
            [("1".to_string(), b"from the backup".to_vec())]
        );
    }
}

/// The same set at another version is not "another set": one shared migration
/// is enough (here the target recorded another checksum for migration 2 and
/// has a migration this build does not know - a database the normal start
/// would refuse, and a restore repairs).
#[tokio::test]
async fn a_database_that_shares_one_migration_is_restored_over() {
    let (svc, dir) = service().await;
    let db_path = dir.path().join("admin-template.sqlite3");
    let backup = svc.create().await.unwrap();
    svc.stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    sqlx::query("UPDATE _sqlx_migrations SET checksum = x'ff' WHERE version = 2")
        .execute(svc.sqlite_pool().unwrap())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
         VALUES (3, 'three', 1, x'0c', 0)",
    )
    .execute(svc.sqlite_pool().unwrap())
    .await
    .unwrap();
    svc.sqlite_pool().unwrap().close().await;

    assert_eq!(
        target_set(&db_path, &test_manifest()).await,
        TargetSet::NotKnownToDiffer
    );
    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
        .await
        .unwrap();
    assert!(applied.is_some());
}

/// What cannot be told is not refused: no file, a file that is not a
/// database, a database without a history, an empty history.
#[tokio::test]
async fn a_target_that_cannot_be_told_apart_is_not_another_set() {
    let dir = tempdir().unwrap();
    let manifest = test_manifest();

    let missing = dir.path().join("missing.sqlite3");
    assert_eq!(
        target_set(&missing, &manifest).await,
        TargetSet::NotKnownToDiffer
    );

    let garbage = dir.path().join("garbage.sqlite3");
    tokio::fs::write(&garbage, b"this is not a database")
        .await
        .unwrap();
    assert_eq!(
        target_set(&garbage, &manifest).await,
        TargetSet::NotKnownToDiffer
    );

    let no_history = dir.path().join("no-history.sqlite3");
    let pool = banto_storage::connect_sqlite(&no_history).await.unwrap();
    sqlx::query("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    assert_eq!(
        target_set(&no_history, &manifest).await,
        TargetSet::NotKnownToDiffer
    );

    let empty_history = dir.path().join("empty-history.sqlite3");
    let pool = migrated_file_db(&empty_history).await;
    sqlx::query("DELETE FROM _sqlx_migrations")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    assert_eq!(
        target_set(&empty_history, &manifest).await,
        TargetSet::NotKnownToDiffer
    );

    // And the one that can be told.
    let joiner = dir.path().join("joiner.sqlite3");
    joiner_file_db(&joiner).await.close().await;
    assert_eq!(
        target_set(&joiner, &manifest).await,
        TargetSet::AnotherSet { first_version: 1 }
    );
}

/// A damaged current database is still what a restore repairs (unchanged).
#[tokio::test]
async fn a_damaged_database_is_still_restored_over() {
    let (svc, dir) = service().await;
    let db_path = dir.path().join("admin-template.sqlite3");
    let backup = svc.create().await.unwrap();
    svc.stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    svc.sqlite_pool().unwrap().close().await;
    tokio::fs::write(&db_path, b"damaged beyond opening")
        .await
        .unwrap();

    let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
        .await
        .unwrap();
    assert!(applied.is_some());
    assert!(validate_sqlite_file(&db_path, &test_manifest())
        .await
        .is_ok());
}

/// The required tables are the manifest's: a joiner database (no `users`) is
/// a valid candidate for the joiner manifest, and the default list still
/// refuses it for the missing `users`.
#[tokio::test]
async fn the_required_tables_are_those_of_the_manifest() {
    let dir = tempdir().unwrap();
    let joiner = dir.path().join("joiner.sqlite3");
    joiner_file_db(&joiner).await.close().await;

    assert!(validate_sqlite_file(&joiner, &joiner_manifest())
        .await
        .is_ok());

    // The same history with the default list of tables.
    let default_tables = MigrationManifest::new([(1, vec![0x1a]), (2, vec![0x1b])], 2);
    let Err(CandidateRefusal::Invalid(BantoError::Validation {
        field_errors: fields,
    })) = validate_sqlite_file(&joiner, &default_tables).await
    else {
        panic!("expected the candidate to be refused");
    };
    assert!(
        fields[0].message.contains("必須テーブル 'users'"),
        "{}",
        fields[0].message
    );

    // A standard database is not a candidate for a set that needs a table it
    // lacks.
    let standard = dir.path().join("standard.sqlite3");
    migrated_file_db(&standard).await.close().await;
    let needs_more = test_manifest().with_required_tables(["settings", "identity_keys"]);
    let Err(CandidateRefusal::Invalid(BantoError::Validation {
        field_errors: fields,
    })) = validate_sqlite_file(&standard, &needs_more).await
    else {
        panic!("expected the candidate to be refused");
    };
    assert!(fields[0].message.contains("必須テーブル 'identity_keys'"));
}

/// The default list is the standard set's, unchanged.
#[test]
fn the_default_required_tables_are_unchanged() {
    assert_eq!(
        REQUIRED_TABLES,
        ["settings", "users", "audit_log", "ui_settings"]
    );
    assert_eq!(
        MigrationManifest::new([], 0).required_tables,
        ["settings", "users", "audit_log", "ui_settings"]
    );
}
