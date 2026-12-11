//! `banto-serve backup --out <path>` (Issue #1176): write a backup of the
//! database `BANTO_DB` names to a file of the operator's choice, without a
//! running app and without logging in.
//!
//! The file is the built-in backup, made by the same code
//! (`BackupService::create_to`, which shares its writer with `create`): the
//! `VACUUM INTO` snapshot plus the attachment files its rows point at. It
//! passes the import and restores like a backup made on the settings screen.
//!
//! What this does to the database, exactly:
//!
//! - It opens the file as it is. No migration, no seed: a database of an
//!   older version is backed up as that version. A file that does not exist
//!   is an error, not a new database.
//! - The app may be running. `VACUUM INTO` reads one consistent state of a
//!   WAL database and does not stop writers - the settings screen's backup
//!   does the same next to a live pool. The attachment files are read after
//!   the snapshot, and each is checked against its row (size, SHA-256): one
//!   deleted meanwhile fails the run with `create`'s own message (run it
//!   again), one uploaded meanwhile is simply not in the snapshot.
//! - It writes ONE audit row, like `create-admin` does for what it changes
//!   (ADR-0034 section 7): `action: "backup"`, `resource: "backups"`, as the
//!   built-in `admin` through the CLI (`actor_kind`/`origin` `cli`) - the row
//!   the REST and desktop entry points write, with its `failed` twin when the
//!   backup could not be made. The row goes in after the snapshot, so the
//!   file does not carry it (the same order as the other entry points).
//!
//! A staged restore does not stop it (it is not applied either: this backs up
//! the database as it is now). An unfinished restore does - see `create_to`.
//! PostgreSQL is refused with the service's own words, before connecting.

use std::path::Path;

use banto_core::BantoError;
use banto_storage::Db;

use crate::audit::{AuditEntry, ACTOR_KIND_CLI};
use crate::backup::{BackupInfo, BackupService};
use crate::first_account::ORIGIN_CLI;
use crate::startup::sqlite_attachments_dir;
use crate::users::{Role, BUILTIN_ADMIN_USERNAME};

/// What [`backup_to_file`] did.
#[derive(Debug)]
pub struct OfflineBackup {
    pub info: BackupInfo,
    /// The backup was written but its audit row was not (a database of an
    /// older version whose `audit_log` lacks today's columns, a database that
    /// cannot be written). The file is complete either way; the caller says
    /// so.
    pub audit_error: Option<BantoError>,
}

/// Back up the database `target` names (`BANTO_DB`'s value) to `out`.
/// `out` is never replaced, and a run that fails leaves nothing there.
pub async fn backup_to_file(target: &str, out: &Path) -> Result<OfflineBackup, BantoError> {
    if crate::db::is_postgres_url(target) {
        return Err(BackupService::unsupported_on_postgres());
    }
    let db_path = Path::new(target);
    // `connect_sqlite` creates a missing file; a backup of that would be an
    // empty database under a name that promises data.
    if !tokio::fs::metadata(db_path)
        .await
        .is_ok_and(|meta| meta.is_file())
    {
        return Err(BantoError::Other(format!(
            "DB のファイル {} がありません（BANTO_DB を確かめてください）。何も作っていません",
            db_path.display()
        )));
    }
    let db = Db::connect_sqlite(db_path).await?;
    let service = BackupService::new(db_path.to_path_buf(), db.clone())
        .with_attachments_dir(sqlite_attachments_dir(db_path));
    let created = service.create_to(out).await;
    let audit_error = record(&db, &created).await.err();
    // Close before the process (or a test) moves on: Windows keeps an open
    // SQLite file locked.
    if let Some(pool) = db.as_sqlite() {
        pool.close().await;
    }
    created.map(|info| OfflineBackup { info, audit_error })
}

/// The audit row of one run: the one `POST /api/backups` writes (conventions
/// section 1: `entity_id` is the file's name), by the actor `create-admin`
/// writes its rows as.
async fn record(db: &Db, created: &Result<BackupInfo, BantoError>) -> Result<(), BantoError> {
    let Some(pool) = db.as_sqlite() else {
        return Ok(());
    };
    let mut conn = pool.acquire().await.map_err(banto_storage::storage_error)?;
    let builtin_admin_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM users WHERE kind = 'builtin' ORDER BY id LIMIT 1")
            .fetch_optional(&mut *conn)
            .await
            .map_err(banto_storage::storage_error)?;
    let (entity_id, detail, result) = match created {
        Ok(info) => (
            Some(info.file_name.as_str()),
            serde_json::json!({ "sizeBytes": info.size_bytes }),
            "ok",
        ),
        Err(err) => (
            None,
            serde_json::json!({ "error": err.to_string() }),
            "failed",
        ),
    };
    crate::audit::record_on_sqlite(
        &mut conn,
        &AuditEntry {
            actor_username: Some(BUILTIN_ADMIN_USERNAME),
            actor_id: builtin_admin_id,
            actor_role: Some(Role::Admin.as_str()),
            actor_kind: Some(ACTOR_KIND_CLI),
            actor_uid: None,
            action: "backup",
            resource: "backups",
            entity_id,
            detail: Some(detail),
            origin: ORIGIN_CLI,
            result,
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{init_db, sqlite_migration_manifest};

    /// A started database at `{dir}/app.sqlite3`, closed again.
    async fn started_db(dir: &Path) -> std::path::PathBuf {
        let db_path = dir.join("app.sqlite3");
        let db = init_db(&db_path).await.unwrap();
        db.as_sqlite().unwrap().close().await;
        db_path
    }

    async fn audit_rows(db_path: &Path) -> Vec<(String, String, Option<String>, String, String)> {
        let db = Db::connect_sqlite(db_path).await.unwrap();
        let pool = db.as_sqlite().unwrap();
        let rows = sqlx::query_as(
            "SELECT action, resource, entity_id, origin, result FROM audit_log \
             WHERE resource = 'backups' ORDER BY id",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        pool.close().await;
        rows
    }

    /// The file passes the checks of the import (the same as a restore's) on
    /// the real migrations, and the run is in the audit log as the CLI's.
    #[tokio::test]
    async fn the_file_passes_the_import_and_the_run_is_audited() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = started_db(dir.path()).await;
        let out = dir.path().join("out").join("demo.sqlite3");
        tokio::fs::create_dir_all(out.parent().unwrap())
            .await
            .unwrap();

        let done = backup_to_file(db_path.to_str().unwrap(), &out)
            .await
            .expect("backup");
        assert!(done.audit_error.is_none(), "{:?}", done.audit_error);
        assert_eq!(done.info.file_name, "demo.sqlite3");
        // Complete: with the attachments feature the (empty) table is there,
        // and without it (`pnpm scaffold`) a database has no rows to carry.
        assert_eq!(done.info.attachment_count, Some(0));
        let bytes = tokio::fs::read(&out).await.unwrap();
        assert_eq!(done.info.size_bytes, bytes.len() as u64);

        let db = Db::connect_sqlite(&db_path).await.unwrap();
        let service = BackupService::new(db_path.clone(), db.clone())
            .with_migrations(sqlite_migration_manifest())
            .with_attachments_dir(sqlite_attachments_dir(&db_path));
        let imported = service.import_from_bytes("demo.sqlite3", &bytes).await;
        let actor: (Option<String>, Option<String>, Option<String>) = sqlx::query_as(
            "SELECT actor_username, actor_kind, detail FROM audit_log WHERE resource = 'backups'",
        )
        .fetch_one(db.as_sqlite().unwrap())
        .await
        .unwrap();
        db.as_sqlite().unwrap().close().await;
        imported.expect("the import accepts the file");

        assert_eq!(
            audit_rows(&db_path).await,
            vec![(
                "backup".to_string(),
                "backups".to_string(),
                Some("demo.sqlite3".to_string()),
                "cli".to_string(),
                "ok".to_string()
            )]
        );
        assert_eq!(actor.0.as_deref(), Some(BUILTIN_ADMIN_USERNAME));
        assert_eq!(actor.1.as_deref(), Some("cli"));
        assert_eq!(
            actor.2,
            Some(format!("{{\"sizeBytes\":{}}}", done.info.size_bytes))
        );
    }

    /// It works next to an open pool with writes that are still in the WAL -
    /// a running app - and the snapshot has them.
    #[tokio::test]
    async fn a_database_in_use_is_backed_up_with_what_it_holds_now() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("app.sqlite3");
        let live = init_db(&db_path).await.unwrap();
        let pool = live.as_sqlite().unwrap();
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES ('test.offline_backup', '\"in the wal\"')",
        )
        .execute(pool)
        .await
        .unwrap();
        let out = dir.path().join("live.sqlite3");

        backup_to_file(db_path.to_str().unwrap(), &out)
            .await
            .expect("backup of a database in use");
        // The live pool still writes afterwards.
        sqlx::query("DELETE FROM settings WHERE key = 'test.offline_backup'")
            .execute(pool)
            .await
            .unwrap();
        pool.close().await;

        let copy = Db::connect_sqlite(&out).await.unwrap();
        let value: String =
            sqlx::query_scalar("SELECT value FROM settings WHERE key = 'test.offline_backup'")
                .fetch_one(copy.as_sqlite().unwrap())
                .await
                .unwrap();
        copy.as_sqlite().unwrap().close().await;
        assert_eq!(value, "\"in the wal\"");
    }

    #[tokio::test]
    async fn an_existing_file_is_not_replaced_and_the_refusal_is_audited() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = started_db(dir.path()).await;
        let out = dir.path().join("demo.sqlite3");
        tokio::fs::write(&out, b"mine").await.unwrap();

        let err = backup_to_file(db_path.to_str().unwrap(), &out)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("既にあります"), "{err}");
        assert_eq!(tokio::fs::read(&out).await.unwrap(), b"mine");
        assert_eq!(
            audit_rows(&db_path).await,
            vec![(
                "backup".to_string(),
                "backups".to_string(),
                None,
                "cli".to_string(),
                "failed".to_string()
            )]
        );
    }

    /// A path with no database is an error - and still no file afterwards.
    #[tokio::test]
    async fn a_missing_database_is_refused_and_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("typo.sqlite3");
        let out = dir.path().join("demo.sqlite3");

        let err = backup_to_file(db_path.to_str().unwrap(), &out)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("がありません"), "{err}");
        assert!(!db_path.exists());
        assert!(!out.exists());
    }

    /// PostgreSQL: the service's own refusal, with no connection attempted
    /// (the host below does not exist) and whatever features the build has.
    #[tokio::test]
    async fn postgres_is_refused_with_the_services_words() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("demo.sqlite3");

        let err = backup_to_file("postgres://user:secret@host.invalid/app", &out)
            .await
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            BackupService::unsupported_on_postgres().to_string()
        );
        assert!(err.to_string().contains("PostgreSQL"), "{err}");
        assert!(!out.exists());
    }
}
