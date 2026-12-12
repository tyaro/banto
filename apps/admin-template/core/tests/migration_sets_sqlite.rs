//! One database, one migration set (ADR-0042 段 B6b): a pending restore is not
//! applied onto an existing database of ANOTHER set, on the real migrations
//! of this app.
//!
//! The app's own set is `db::MIGRATION_SET` (the standard one, with `users`).
//! The other set here is a stand-in made by the test - three foundation
//! tables without `users`, numbered from 0001 - read from a temporary
//! directory at run time, with a manifest built the way
//! `MigrationSet::sqlite_manifest` builds the app's. It stands for ANY other
//! set, through the public entry points only. The real second set
//! (`MigrationSet::Joiner`, `migrations-joiner-sqlite/`, 段 B6c) is tested
//! against the standard one inside the crate, in `src/joiner_set_tests.rs`.
//!
//! The service-level cases (attachment files in the backup, the same set at
//! another version, a damaged or missing target) are tested next to the
//! service, in `banto-admin-services`'s `backup` tests.

use std::path::{Path, PathBuf};

use admin_template_core::backup::{BackupService, MigrationManifest, StartupRestoreError};
use admin_template_core::db::{
    init_db, sqlite_migration_manifest, MigrationSet, BASELINE_MIGRATION_VERSION, MIGRATION_SET,
};
use banto_core::BantoError;
use banto_storage::Db;
use sqlx::migrate::Migrator;

const STAND_IN_TABLES: [&str; 3] = ["settings", "audit_log", "ui_settings"];

/// The stand-in set: the smallest database the restore validation accepts for
/// a manifest that names [`STAND_IN_TABLES`].
async fn stand_in_migrator(dir: &Path) -> Migrator {
    for (name, sql) in [
        (
            "0001_settings.sql",
            "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);\n",
        ),
        (
            "0002_audit_log.sql",
            "CREATE TABLE audit_log (id INTEGER PRIMARY KEY AUTOINCREMENT, actor_uid TEXT, \
             action TEXT NOT NULL);\n",
        ),
        (
            "0003_ui_settings.sql",
            "CREATE TABLE ui_settings (owner TEXT NOT NULL, key TEXT NOT NULL, \
             value TEXT NOT NULL, PRIMARY KEY (owner, key));\n",
        ),
    ] {
        std::fs::write(dir.join(name), sql).unwrap();
    }
    Migrator::new(dir).await.expect("the stand-in migrations")
}

fn stand_in_manifest(migrator: &Migrator) -> MigrationManifest {
    MigrationManifest::new(
        migrator
            .iter()
            .map(|migration| (migration.version, migration.checksum.to_vec())),
        3,
    )
    .with_required_tables(STAND_IN_TABLES)
}

/// A database of the stand-in set at `db_path`, and the bytes of a backup of
/// it. The pool is closed.
async fn stand_in_database(db_path: &Path, migrator: &Migrator) -> Vec<u8> {
    let db = Db::connect_sqlite(db_path).await.unwrap();
    migrator.run(db.as_sqlite().unwrap()).await.unwrap();
    let backup = BackupService::new(db_path.to_path_buf(), db.clone())
        .with_migrations(stand_in_manifest(migrator));
    let info = backup.create().await.expect("backup of the stand-in set");
    let bytes = backup.read(&info.file_name).await.unwrap();
    db.as_sqlite().unwrap().close().await;
    bytes
}

/// A database of the app's own set at `db_path`, and the bytes of a backup of
/// it. The pool is closed.
async fn standard_database(db_path: &Path) -> Vec<u8> {
    let db = init_db(db_path).await.unwrap();
    let backup = BackupService::new(db_path.to_path_buf(), db.clone())
        .with_migrations(sqlite_migration_manifest());
    let info = backup.create().await.expect("backup of the standard set");
    let bytes = backup.read(&info.file_name).await.unwrap();
    db.as_sqlite().unwrap().close().await;
    bytes
}

/// Put `reservation` in place as the pending restore of `db_path`, write one
/// file into the attachments directory, start with `manifest`, and check that
/// nothing was applied and nothing changed.
async fn assert_not_applied(db_path: &Path, reservation: &[u8], manifest: &MigrationManifest) {
    let pending = BackupService::pending_restore_file(db_path).unwrap();
    std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
    std::fs::write(&pending, reservation).unwrap();
    let attachments: PathBuf = db_path.parent().unwrap().join("attachments");
    std::fs::create_dir_all(&attachments).unwrap();
    std::fs::write(attachments.join("1"), b"a file of the existing database").unwrap();
    let db_before = std::fs::read(db_path).unwrap();

    let err = BackupService::apply_pending_restore_at_startup_with_attachments(
        db_path,
        manifest,
        Some(&attachments),
    )
    .await
    .expect_err("the restore is not applied onto another set's database");

    assert!(!err.must_stop_startup(), "{err}");
    let StartupRestoreError::NotApplied(BantoError::Validation { field_errors }) = err else {
        panic!("expected NotApplied(Validation)");
    };
    assert!(
        field_errors[0]
            .message
            .contains("migration の組のものではありません"),
        "{}",
        field_errors[0].message
    );
    assert_eq!(std::fs::read(db_path).unwrap(), db_before);
    assert_eq!(
        std::fs::read(attachments.join("1")).unwrap(),
        b"a file of the existing database"
    );
    assert_eq!(std::fs::read_dir(&attachments).unwrap().count(), 1);
    // The reservation stays, for the start on the right database.
    assert_eq!(std::fs::read(&pending).unwrap(), reservation);
}

/// 受け入れ: a standard database, and a reservation that is valid for the
/// other set - what a build that selected the other set finds when its
/// database path points at a standard database by mistake.
#[tokio::test]
async fn another_sets_reservation_is_not_applied_onto_a_standard_database() {
    let migrations = tempfile::tempdir().unwrap();
    let migrator = stand_in_migrator(migrations.path()).await;
    let other = tempfile::tempdir().unwrap();
    let reservation =
        stand_in_database(&other.path().join("admin-template.sqlite3"), &migrator).await;

    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("admin-template.sqlite3");
    standard_database(&db_path).await;

    assert_not_applied(&db_path, &reservation, &stand_in_manifest(&migrator)).await;

    // The standard database is still the app's own: it opens as before.
    let db = init_db(&db_path).await.expect("the database still opens");
    let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(db.as_sqlite().unwrap())
        .await
        .unwrap();
    assert_eq!(users, 1, "the built-in admin row is still there");
}

/// 受け入れ（逆の向き）: a database of the other set, and a reservation that
/// is valid for this app's set. The start then stops at the normal migration
/// check, on a database that was not replaced.
#[tokio::test]
async fn a_standard_reservation_is_not_applied_onto_another_sets_database() {
    let source = tempfile::tempdir().unwrap();
    let reservation = standard_database(&source.path().join("admin-template.sqlite3")).await;

    let migrations = tempfile::tempdir().unwrap();
    let migrator = stand_in_migrator(migrations.path()).await;
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("admin-template.sqlite3");
    stand_in_database(&db_path, &migrator).await;
    // (The backup `stand_in_database` took is not a reservation.)
    std::fs::remove_dir_all(dir.path().join("backups")).unwrap();

    assert_not_applied(&db_path, &reservation, &sqlite_migration_manifest()).await;

    // What the entry points do next: the normal start, which refuses the
    // database without changing it (the history is not this set's).
    let err = init_db(&db_path)
        .await
        .expect_err("a database of another set does not start");
    // (Which migration the message names depends on the app's own files -
    // `pnpm scaffold --preset display` removes 0001 - so only the kind is
    // checked here.)
    assert!(matches!(err, BantoError::Storage(_)), "{err}");
}

/// The same set is restored as before (and the default selection is the
/// standard set, with the baseline and the tables every release has checked).
#[tokio::test]
async fn the_default_set_is_the_standard_one_and_restores_as_before() {
    assert_eq!(MIGRATION_SET, MigrationSet::Standard);
    assert_eq!(MIGRATION_SET.baseline_version(), BASELINE_MIGRATION_VERSION);
    assert_eq!(
        MIGRATION_SET.required_tables(),
        ["settings", "users", "audit_log", "ui_settings"]
    );
    assert_eq!(sqlite_migration_manifest(), MIGRATION_SET.sqlite_manifest());

    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("admin-template.sqlite3");
    let reservation = standard_database(&db_path).await;
    let pending = BackupService::pending_restore_file(&db_path).unwrap();
    std::fs::write(&pending, &reservation).unwrap();
    let applied =
        BackupService::apply_pending_restore_at_startup(&db_path, &sqlite_migration_manifest())
            .await
            .unwrap();
    assert!(applied.is_some());
    init_db(&db_path)
        .await
        .expect("the restored database opens");
}
