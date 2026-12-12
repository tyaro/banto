//! Backups that carry attachment files (Issue #1162,
//! `docs/design/backup-attachments-design.md`). The `attachments` table is
//! created inline: this crate owns no migrations (conventions §11), and the
//! DDL mirrors `apps/admin-template/core/migrations-sqlite/0006_attachments.sql`.
//! The round trip through the real `AttachmentsService` is tested where both
//! crates meet (`apps/admin-template/core/tests/backup_attachments_sqlite.rs`).

use super::*;

const ATTACHMENTS_DDL: &str = "CREATE TABLE attachments (\
     id INTEGER PRIMARY KEY AUTOINCREMENT, resource TEXT NOT NULL, \
     resource_id TEXT NOT NULL, file_name TEXT NOT NULL, mime TEXT NOT NULL, \
     size_bytes INTEGER NOT NULL, sha256 TEXT NOT NULL, \
     has_thumbnail INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, \
     created_by TEXT)";

struct Fixture {
    svc: BackupService,
    dir: tempfile::TempDir,
    db_path: PathBuf,
    attachments: PathBuf,
}

impl Fixture {
    fn pool(&self) -> &SqlitePool {
        self.svc.sqlite_pool().unwrap()
    }

    fn scope(&self) -> PathBuf {
        scope_of(self.dir.path(), "admin-template.sqlite3")
    }

    fn backup_path(&self, info: &BackupInfo) -> PathBuf {
        self.scope().join(&info.file_name)
    }

    /// The start after a restore was staged: the pool is closed first, as at
    /// a real restart.
    async fn restart(&self) -> Option<AppliedRestoreInfo> {
        self.try_restart().await.expect("apply")
    }

    async fn try_restart(&self) -> Result<Option<AppliedRestoreInfo>, StartupRestoreError> {
        self.pool().close().await;
        BackupService::apply_pending_restore_at_startup_with_attachments(
            &self.db_path,
            &test_manifest(),
            Some(&self.attachments),
        )
        .await
    }

    fn pending(&self) -> PathBuf {
        self.scope().join(PENDING_RESTORE_FILE_NAME)
    }

    fn marker(&self) -> PathBuf {
        self.scope().join(RESTORE_IN_PROGRESS_FILE_NAME)
    }

    fn staging_dir(&self) -> PathBuf {
        self.dir.path().join("attachments.restore-staging")
    }

    fn old_dir(&self) -> PathBuf {
        self.dir.path().join("attachments.restore-old")
    }

    /// The ids of the `attachments` rows of the database file as it is now
    /// (the pool is closed first).
    async fn row_ids(&self) -> Vec<i64> {
        self.pool().close().await;
        let options = SqliteConnectOptions::new().filename(&self.db_path);
        let mut conn = SqliteConnection::connect_with(&options).await.unwrap();
        let ids = sqlx::query_scalar("SELECT id FROM attachments ORDER BY id")
            .fetch_all(&mut conn)
            .await
            .unwrap();
        conn.close().await.unwrap();
        ids
    }
}

/// Removes this test's injected rename failures when it ends, pass or fail.
struct RenameFaults<'a>(&'a Path);

impl RenameFaults<'_> {
    fn fail(&self, from: &Path, to: &Path) {
        rename_faults::fail(from, to);
    }

    fn fail_from(&self, from: &Path) {
        rename_faults::fail_from(from);
    }

    fn clear(&self) {
        rename_faults::clear(self.0);
    }
}

impl Drop for RenameFaults<'_> {
    fn drop(&mut self) {
        self.clear();
    }
}

fn other_message(err: BantoError) -> String {
    match err {
        BantoError::Other(message) => message,
        other => panic!("expected BantoError::Other, got {other:?}"),
    }
}

/// A database with the required tables and an `attachments` table, and a
/// service that was handed `{dir}/attachments`.
async fn fixture() -> Fixture {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("admin-template.sqlite3");
    let pool = migrated_file_db(&db_path).await;
    sqlx::query(ATTACHMENTS_DDL).execute(&pool).await.unwrap();
    let attachments = dir.path().join("attachments");
    let svc = BackupService::new(db_path.clone(), Db::Sqlite(pool))
        .with_migrations(test_manifest())
        .with_attachments_dir(attachments.clone());
    Fixture {
        svc,
        dir,
        db_path,
        attachments,
    }
}

/// Insert a row and write its files, the way the attachments service leaves
/// them: `{id}` and, with a thumbnail, `{id}.thumb.jpg`.
async fn add_attachment(
    pool: &SqlitePool,
    attachments: &Path,
    body: &[u8],
    thumb: Option<&[u8]>,
) -> i64 {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO attachments (resource, resource_id, file_name, mime, size_bytes, sha256, \
         has_thumbnail, created_at) VALUES ('items', '1', 'a.bin', 'application/octet-stream', \
         ?, ?, ?, '2026-12-06T00:00:00Z') RETURNING id",
    )
    .bind(body.len() as i64)
    .bind(embedded::sha256_hex(body))
    .bind(thumb.is_some())
    .fetch_one(pool)
    .await
    .unwrap();
    tokio::fs::create_dir_all(attachments).await.unwrap();
    tokio::fs::write(attachments.join(id.to_string()), body)
        .await
        .unwrap();
    if let Some(thumb) = thumb {
        tokio::fs::write(attachments.join(format!("{id}.thumb.jpg")), thumb)
            .await
            .unwrap();
    }
    id
}

async fn delete_attachment(pool: &SqlitePool, attachments: &Path, id: i64) {
    sqlx::query("DELETE FROM attachments WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    tokio::fs::remove_file(attachments.join(id.to_string()))
        .await
        .unwrap();
    let _ = tokio::fs::remove_file(attachments.join(format!("{id}.thumb.jpg"))).await;
}

/// Sorted file names directly inside `dir` (empty when it does not exist).
fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The attachments directory and whatever a swap left next to it
/// (`attachments.restore-staging`, `.restore-old`, `.pre-restore-*`).
fn attachment_dirs(dir: &Path) -> Vec<String> {
    names_in(dir)
        .into_iter()
        .filter(|name| name.starts_with("attachments"))
        .collect()
}

/// Run one statement on the backup file at `path` with a connection of its
/// own (closed before returning).
async fn edit_file(path: &Path, sql: &'static str) {
    let options = SqliteConnectOptions::new().filename(path);
    let mut conn = SqliteConnection::connect_with(&options).await.unwrap();
    sqlx::query(sql).execute(&mut conn).await.unwrap();
    conn.close().await.unwrap();
}

async fn has_embedded_table(db_path: &Path) -> bool {
    let options = SqliteConnectOptions::new().filename(db_path);
    let mut conn = SqliteConnection::connect_with(&options).await.unwrap();
    let found: Option<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE name = 'banto_backup_attachment_files'",
    )
    .fetch_optional(&mut conn)
    .await
    .unwrap();
    conn.close().await.unwrap();
    found.is_some()
}

fn validation_message(err: BantoError) -> String {
    match err {
        BantoError::Validation { field_errors } => field_errors[0].message.clone(),
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[tokio::test]
async fn a_backup_carries_the_files_its_rows_point_at() {
    let fx = fixture().await;
    let with_thumb =
        add_attachment(fx.pool(), &fx.attachments, b"first body", Some(b"thumb")).await;
    let plain = add_attachment(fx.pool(), &fx.attachments, b"second", None).await;
    // A file no row points at is not part of the backup.
    tokio::fs::write(fx.attachments.join("999"), b"orphan")
        .await
        .unwrap();

    let created = fx.svc.create().await.expect("create");
    assert_eq!(created.attachment_count, Some(2));
    let listed = fx.svc.list().await.unwrap();
    assert_eq!(listed, vec![created.clone()]);
    // Nothing in-progress is left next to it.
    assert_eq!(names_in(&fx.scope()), vec![created.file_name.clone()]);

    let pool = banto_storage::connect_sqlite(&fx.backup_path(&created))
        .await
        .unwrap();
    let entries: Vec<(i64, String, i64, Vec<u8>)> = sqlx::query_as(
        "SELECT attachment_id, kind, size_bytes, content FROM banto_backup_attachment_files \
         ORDER BY attachment_id, kind",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    pool.close().await;
    assert_eq!(
        entries,
        vec![
            (with_thumb, "body".to_string(), 10, b"first body".to_vec()),
            (with_thumb, "thumb".to_string(), 5, b"thumb".to_vec()),
            (plain, "body".to_string(), 6, b"second".to_vec()),
        ]
    );
    // The live database never gets the table.
    assert!(!has_embedded_table(&fx.db_path).await);
}

#[tokio::test]
async fn a_backup_of_a_database_without_attachments_is_complete_and_empty() {
    // With a directory and no rows...
    let fx = fixture().await;
    assert_eq!(fx.svc.create().await.unwrap().attachment_count, Some(0));
    // ...and without a directory or even the table (the scaffold removes the
    // feature with its migration).
    let (svc, _dir) = service().await;
    let created = svc.create().await.unwrap();
    assert_eq!(created.attachment_count, Some(0));
    assert_eq!(svc.list().await.unwrap()[0].attachment_count, Some(0));
}

#[tokio::test]
async fn a_backup_fails_and_is_not_listed_when_a_file_does_not_match_its_row() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"the body", None).await;
    let body_path = fx.attachments.join(id.to_string());

    // Missing.
    tokio::fs::remove_file(&body_path).await.unwrap();
    let err = fx.svc.create().await.unwrap_err();
    assert!(err.to_string().contains("実体がありません"), "{err}");
    // Another size.
    tokio::fs::write(&body_path, b"short").await.unwrap();
    let err = fx.svc.create().await.unwrap_err();
    assert!(err.to_string().contains("サイズ"), "{err}");
    // The same size, another content.
    tokio::fs::write(&body_path, b"THE BODY").await.unwrap();
    let err = fx.svc.create().await.unwrap_err();
    assert!(err.to_string().contains("SHA-256"), "{err}");

    // None of the three runs left a backup, or anything else, behind.
    assert_eq!(fx.svc.list().await.unwrap(), Vec::new());
    assert_eq!(names_in(&fx.scope()), Vec::<String>::new());

    // Once the file is right again, the backup goes through.
    tokio::fs::write(&body_path, b"the body").await.unwrap();
    assert_eq!(fx.svc.create().await.unwrap().attachment_count, Some(1));
}

#[tokio::test]
async fn a_thumbnail_the_directory_lacks_does_not_fail_the_backup() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", Some(b"thumb")).await;
    tokio::fs::remove_file(fx.attachments.join(format!("{id}.thumb.jpg")))
        .await
        .unwrap();
    let created = fx.svc.create().await.unwrap();
    assert_eq!(created.attachment_count, Some(1));
    // And such a backup is still restorable.
    fx.svc
        .stage_restore_from_file(&created.file_name)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_service_without_the_directory_backs_up_the_database_only() {
    let fx = fixture().await;
    add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let unwired =
        BackupService::new(fx.db_path.clone(), fx.svc.db.clone()).with_migrations(test_manifest());

    let created = unwired.create().await.unwrap();
    assert_eq!(created.attachment_count, None);
    assert!(!has_embedded_table(&fx.backup_path(&created)).await);
    assert_eq!(unwired.list().await.unwrap()[0].attachment_count, None);
}

#[tokio::test]
async fn restoring_puts_the_database_and_its_files_back_together() {
    let fx = fixture().await;
    let kept = add_attachment(
        fx.pool(),
        &fx.attachments,
        b"kept body",
        Some(b"kept thumb"),
    )
    .await;
    let deleted_later = add_attachment(fx.pool(), &fx.attachments, b"deleted later", None).await;
    let backup = fx.svc.create().await.unwrap();

    // After the backup: one attachment is deleted, another is added.
    delete_attachment(fx.pool(), &fx.attachments, deleted_later).await;
    let added_later = add_attachment(fx.pool(), &fx.attachments, b"added later", None).await;

    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    assert_eq!(
        fx.svc.pending_restore().await.unwrap().attachment_count,
        Some(2)
    );
    let applied = fx.restart().await.expect("a restore was staged");
    assert_eq!(applied.restored_attachment_count, Some(2));

    // The directory holds exactly the backup's files...
    assert_eq!(
        names_in(&fx.attachments),
        vec![
            kept.to_string(),
            format!("{kept}.thumb.jpg"),
            deleted_later.to_string()
        ]
    );
    assert_eq!(
        std::fs::read(fx.attachments.join(deleted_later.to_string())).unwrap(),
        b"deleted later"
    );
    assert_eq!(
        std::fs::read(fx.attachments.join(format!("{kept}.thumb.jpg"))).unwrap(),
        b"kept thumb"
    );
    // ...the database has the backup's rows and no embedded table...
    assert!(!has_embedded_table(&fx.db_path).await);
    let pool = banto_storage::connect_sqlite(&fx.db_path).await.unwrap();
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM attachments ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    pool.close().await;
    assert_eq!(ids, vec![kept, deleted_later]);
    // ...and nothing of the swap is left.
    assert_eq!(attachment_dirs(fx.dir.path()), vec!["attachments"]);
    assert!(!fx.scope().join(RESTORE_IN_PROGRESS_FILE_NAME).exists());

    // The pre-restore backup holds what was current: the kept and the added
    // attachment, with their files.
    let pre_restore = fx.scope().join(&applied.pre_restore_backup_file_name);
    assert_eq!(
        embedded::embedded_attachment_count(&pre_restore).await,
        Some(2)
    );
    let pool = banto_storage::connect_sqlite(&pre_restore).await.unwrap();
    let content: Vec<u8> = sqlx::query_scalar(
        "SELECT content FROM banto_backup_attachment_files WHERE attachment_id = ? AND kind = 'body'",
    )
    .bind(added_later)
    .fetch_one(&pool)
    .await
    .unwrap();
    pool.close().await;
    assert_eq!(content, b"added later");
}

#[tokio::test]
async fn a_backup_without_attachments_restores_the_database_and_leaves_the_files() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    // The pre-#1162 format: made by a service that embeds nothing.
    let old_format = BackupService::new(fx.db_path.clone(), fx.svc.db.clone())
        .with_migrations(test_manifest())
        .create()
        .await
        .unwrap();
    assert_eq!(old_format.attachment_count, None);
    let later = add_attachment(fx.pool(), &fx.attachments, b"later", None).await;

    fx.svc
        .stage_restore_from_file(&old_format.file_name)
        .await
        .expect("the old format is still accepted");
    assert_eq!(
        fx.svc.pending_restore().await.unwrap().attachment_count,
        None
    );
    let applied = fx.restart().await.expect("applied");
    assert_eq!(applied.restored_attachment_count, None);

    // The database is the backup's; the directory was not touched.
    let pool = banto_storage::connect_sqlite(&fx.db_path).await.unwrap();
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM attachments ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    pool.close().await;
    assert_eq!(ids, vec![id]);
    assert_eq!(
        names_in(&fx.attachments),
        vec![id.to_string(), later.to_string()]
    );
    // The pre-restore backup still carries the files that were current.
    let pre_restore = fx.scope().join(&applied.pre_restore_backup_file_name);
    assert_eq!(
        embedded::embedded_attachment_count(&pre_restore).await,
        Some(2)
    );
}

/// Cross-review of #1164: without a directory the files of the backup have
/// nowhere to go, and the rows must not come back without them.
#[tokio::test]
async fn the_plain_startup_entry_point_refuses_a_backup_that_carries_files() {
    let fx = fixture().await;
    add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    let later = add_attachment(fx.pool(), &fx.attachments, b"later", None).await;
    let before = names_in(&fx.attachments);
    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();

    fx.pool().close().await;
    let db_before = std::fs::read(&fx.db_path).unwrap();
    let err = BackupService::apply_pending_restore_at_startup(&fx.db_path, &test_manifest())
        .await
        .unwrap_err();
    assert!(other_message(err).contains("添付フォルダを渡していない"));

    // Nothing changed, and the reservation is still there.
    assert_eq!(std::fs::read(&fx.db_path).unwrap(), db_before);
    assert_eq!(names_in(&fx.attachments), before);
    assert!(before.contains(&later.to_string()));
    assert!(fx.pending().exists());
    assert!(!fx.marker().exists());
    // The same through the entry point that takes the directory.
    let err = BackupService::apply_pending_restore_at_startup_with_attachments(
        &fx.db_path,
        &test_manifest(),
        None,
    )
    .await
    .unwrap_err();
    assert!(!err.must_stop_startup());
    assert!(fx.pending().exists());
}

/// What stays as it was for a wiring without a directory: a backup with an
/// empty set of files, and the format without any.
#[tokio::test]
async fn the_plain_startup_entry_point_still_applies_backups_without_files() {
    // An empty set (the table is there, zero rows).
    let fx = fixture().await;
    let backup = fx.svc.create().await.unwrap();
    assert_eq!(backup.attachment_count, Some(0));
    tokio::fs::create_dir_all(&fx.attachments).await.unwrap();
    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    fx.pool().close().await;
    let applied = BackupService::apply_pending_restore_at_startup(&fx.db_path, &test_manifest())
        .await
        .unwrap()
        .expect("applied");
    assert_eq!(applied.restored_attachment_count, None);
    // The embedded table does not stay in the live database either way.
    assert!(!has_embedded_table(&fx.db_path).await);
    assert!(!fx.marker().exists());

    // The format without the table, with rows and files in place.
    let fx = fixture().await;
    add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let unwired =
        BackupService::new(fx.db_path.clone(), fx.svc.db.clone()).with_migrations(test_manifest());
    let backup = unwired.create().await.unwrap();
    assert_eq!(backup.attachment_count, None);
    let later = add_attachment(fx.pool(), &fx.attachments, b"later", None).await;
    let before = names_in(&fx.attachments);
    unwired
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    fx.pool().close().await;
    let applied = BackupService::apply_pending_restore_at_startup(&fx.db_path, &test_manifest())
        .await
        .unwrap()
        .expect("applied");
    assert_eq!(applied.restored_attachment_count, None);
    assert_eq!(names_in(&fx.attachments), before);
    assert!(before.contains(&later.to_string()));
}

/// Cross-review of #1164: a service that was handed no directory refuses to
/// reserve a backup that carries files - by selection and by upload - and
/// leaves nothing pending.
#[tokio::test]
async fn a_service_without_the_directory_refuses_to_stage_a_backup_that_carries_files() {
    let fx = fixture().await;
    add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let with_files = fx.svc.create().await.unwrap();
    assert_eq!(with_files.attachment_count, Some(1));
    let unwired =
        BackupService::new(fx.db_path.clone(), fx.svc.db.clone()).with_migrations(test_manifest());

    let err = unwired
        .stage_restore_from_file(&with_files.file_name)
        .await
        .unwrap_err();
    assert!(other_message(err).contains("添付ファイルを 1 件含みます"));
    let bytes = std::fs::read(fx.backup_path(&with_files)).unwrap();
    let err = unwired.stage_restore_from_bytes(&bytes).await.unwrap_err();
    assert!(other_message(err).contains("添付フォルダを渡していない"));
    assert!(unwired.pending_restore().await.is_none());
    assert_eq!(
        names_in(&fx.scope()),
        vec![with_files.file_name.clone()],
        "no temp file is left"
    );

    // Its own (DB-only) backups are still accepted.
    let own = unwired.create().await.unwrap();
    assert_eq!(own.attachment_count, None);
    unwired
        .stage_restore_from_file(&own.file_name)
        .await
        .unwrap();
}

/// Cross-review of #1164 (owner decision): two SQLite databases in one folder
/// share `{folder}/attachments`, and both can have a row with the same id -
/// the directory alone cannot tell whose file is whose. So a restore that
/// replaces the directory is refused while the database's folder holds
/// another SQLite file: whether the ids differ, or A and B both point at the
/// same `1`. Not even a backup of zero files goes through.
#[tokio::test]
async fn a_restore_is_refused_when_another_database_is_in_the_folder() {
    for same_id in [true, false] {
        let fx = fixture().await;
        // The same id in both: A's row 1 and B's row 1 are the one file `1`.
        // Different ids: A has no attachments, B has `1`.
        if same_id {
            add_attachment(fx.pool(), &fx.attachments, b"shared body", None).await;
        }
        let b_path = fx.dir.path().join("other.sqlite3");
        let b_pool = migrated_file_db(&b_path).await;
        sqlx::query(ATTACHMENTS_DDL).execute(&b_pool).await.unwrap();
        let b_id = add_attachment(&b_pool, &fx.attachments, b"shared body", None).await;
        assert_eq!(b_id, 1);
        b_pool.close().await;

        let backup = fx.svc.create().await.unwrap();
        assert_eq!(backup.attachment_count, Some(u64::from(same_id)));
        // After the backup A drops its attachment (the row and - as far as A
        // knows - its file), which is what restoring A alone would undo...
        // and what, applied, would leave B's row 1 at the mercy of A.
        if same_id {
            sqlx::query("DELETE FROM attachments")
                .execute(fx.pool())
                .await
                .unwrap();
        }

        // Reserving it is refused, by selection and by upload, and the
        // message names the file.
        let err = fx
            .svc
            .stage_restore_from_file(&backup.file_name)
            .await
            .unwrap_err();
        let message = other_message(err);
        assert!(message.contains("ほかの SQLite ファイル"), "{message}");
        assert!(message.contains("other.sqlite3"), "{message}");
        assert!(message.contains("もう一度予約してください"), "{message}");
        assert!(!message.contains("予約は残っています"), "{message}");
        let bytes = std::fs::read(fx.backup_path(&backup)).unwrap();
        let err = fx.svc.stage_restore_from_bytes(&bytes).await.unwrap_err();
        assert_eq!(other_message(err), message);
        assert!(fx.svc.pending_restore().await.is_none());
        assert_eq!(names_in(&fx.scope()), vec![backup.file_name.clone()]);

        // A reservation that is there all the same (placed by hand, or made
        // before B arrived) is not applied: nothing changes, and it stays.
        tokio::fs::copy(fx.backup_path(&backup), fx.pending())
            .await
            .unwrap();
        // A failed replacement describes this attempt, leaving the old reservation alone.
        let replacement = fixture().await;
        add_attachment(
            replacement.pool(),
            &replacement.attachments,
            b"new body",
            None,
        )
        .await;
        let new_backup = replacement.svc.create().await.unwrap();
        let new_bytes = std::fs::read(replacement.backup_path(&new_backup)).unwrap();
        let err = fx
            .svc
            .stage_restore_from_bytes(&new_bytes)
            .await
            .unwrap_err();
        assert_eq!(other_message(err), message);
        assert!(std::fs::read(fx.pending()).unwrap() == bytes);
        fx.pool().close().await;
        let db_before = std::fs::read(&fx.db_path).unwrap();
        let err = fx.try_restart().await.unwrap_err();
        assert!(!err.must_stop_startup(), "{err}");
        assert!(err.to_string().contains("other.sqlite3"), "{err}");
        assert!(err.to_string().contains("予約は残っています"), "{err}");
        assert!(!err.to_string().contains("もう一度予約"), "{err}");
        assert_eq!(std::fs::read(&fx.db_path).unwrap(), db_before);
        assert_eq!(names_in(&fx.attachments), vec!["1"]);
        assert_eq!(
            std::fs::read(fx.attachments.join("1")).unwrap(),
            b"shared body"
        );
        assert!(fx.pending().exists());
        assert_eq!(attachment_dirs(fx.dir.path()), vec!["attachments"]);
        assert!(!fx.marker().exists());
        assert_eq!(names_in(&fx.scope()).len(), 2, "no pre-restore backup");

        // Once the other database is moved out of the folder, the same
        // reservation is applied.
        let elsewhere = tempdir().unwrap();
        tokio::fs::rename(&b_path, elsewhere.path().join("other.sqlite3"))
            .await
            .unwrap();
        assert!(fx.try_restart().await.unwrap().is_some());
    }
}

/// What counts as "another SQLite file" is the header, not the name: a copy
/// kept under any name counts; text, an empty file, a `*.lock` file and
/// sub-directories do not.
#[tokio::test]
async fn only_files_with_the_sqlite_header_count_as_another_database() {
    let fx = fixture().await;
    add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    let header = b"SQLite format 3\0 and whatever follows";

    std::fs::write(fx.dir.path().join("notes.txt"), b"SQLite format 2").unwrap();
    std::fs::write(fx.dir.path().join("empty.sqlite3"), b"").unwrap();
    std::fs::write(fx.dir.path().join("app.lock"), header).unwrap();
    std::fs::create_dir(fx.dir.path().join("sub.sqlite3")).unwrap();
    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    fx.svc.cancel_pending_restore().await.unwrap();

    std::fs::write(fx.dir.path().join("copy of the database.bak"), header).unwrap();
    let err = fx
        .svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap_err();
    assert!(other_message(err).contains("copy of the database.bak"));
}

/// A file next to the database that cannot be read may be a database: the
/// restore is refused (nothing is touched) and the message names the file and
/// the reason.
#[tokio::test]
async fn a_file_next_to_the_database_that_cannot_be_read_refuses_the_restore() {
    let fx = fixture().await;
    add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    let locked = fx.dir.path().join("locked.bin");
    std::fs::write(&locked, b"who knows").unwrap();

    // Held so that nobody else can read it.
    #[cfg(windows)]
    let _held = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&locked)
            .unwrap()
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    if std::fs::read(&locked).is_ok() {
        // Running as a user no permission stops (root): nothing to test.
        return;
    }

    let err = fx
        .svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap_err();
    let message = other_message(err);
    assert!(message.contains("確かめられないファイル"), "{message}");
    assert!(message.contains("locked.bin"), "{message}");
    assert!(message.contains("もう一度予約してください"), "{message}");
    assert!(!message.contains("予約は残っています"), "{message}");
    assert!(!fx.pending().exists());

    tokio::fs::copy(fx.backup_path(&backup), fx.pending())
        .await
        .unwrap();
    let err = fx.try_restart().await.unwrap_err();
    assert!(!err.must_stop_startup(), "{err}");
    assert!(err.to_string().contains("予約は残っています"), "{err}");
    assert!(fx.pending().exists());
    assert_eq!(names_in(&fx.attachments), vec!["1"]);
    assert_eq!(attachment_dirs(fx.dir.path()), vec!["attachments"]);
}

/// Owner decision on #1164: what the current database has no row for (a file
/// a failed delete left, an import's temporary file, any other name, a
/// sub-directory, a thumbnail of an id it does not have) neither stops the
/// restore nor is deleted - it is moved to `attachments.pre-restore-<stamp>`.
#[tokio::test]
async fn entries_without_a_row_are_moved_aside_and_the_restore_goes_on() {
    for stray in [
        "999",
        "notes.txt",
        "sub/",
        "999.thumb.jpg",
        "01",
        ".import-1.tmp",
    ] {
        let fx = fixture().await;
        let id = add_attachment(fx.pool(), &fx.attachments, b"body", Some(b"thumb")).await;
        assert_eq!(id, 1);
        let backup = fx.svc.create().await.unwrap();

        match stray.strip_suffix('/') {
            Some(sub) => {
                std::fs::create_dir(fx.attachments.join(sub)).unwrap();
                std::fs::write(fx.attachments.join(sub).join("inner"), b"stray").unwrap();
            }
            None => std::fs::write(fx.attachments.join(stray), b"stray").unwrap(),
        }
        let name = stray.trim_end_matches('/');

        // Reserving does not look at them (and moves nothing).
        fx.svc
            .stage_restore_from_file(&backup.file_name)
            .await
            .unwrap();
        assert!(fx.attachments.join(name).exists(), "{stray}");

        let applied = fx.restart().await.expect("applied");
        assert_eq!(applied.restored_attachment_count, Some(1), "{stray}");
        assert_eq!(
            names_in(&fx.attachments),
            vec!["1".to_string(), "1.thumb.jpg".to_string()],
            "{stray}"
        );
        let dirs = attachment_dirs(fx.dir.path());
        assert_eq!(dirs.len(), 2, "{stray}: {dirs:?}");
        assert!(dirs[1].starts_with("attachments.pre-restore-"), "{dirs:?}");
        let aside = fx.dir.path().join(&dirs[1]);
        // Only the stray: the files of the rows are in the pre-restore backup.
        assert_eq!(names_in(&aside), vec![name.to_string()], "{stray}");
        let moved = if stray.ends_with('/') {
            aside.join(name).join("inner")
        } else {
            aside.join(name)
        };
        assert_eq!(std::fs::read(moved).unwrap(), b"stray", "{stray}");
        assert!(!fx.marker().exists());
    }
}

/// A thumbnail the row does not promise (`has_thumbnail` false) is not in a
/// backup either, so it counts as an entry without a row: moved aside, not
/// deleted by the swap.
#[tokio::test]
async fn a_thumbnail_the_row_does_not_promise_is_moved_aside() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    assert_eq!(id, 1);
    let backup = fx.svc.create().await.unwrap();
    std::fs::write(fx.attachments.join("1.thumb.jpg"), b"old thumb").unwrap();

    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    let applied = fx.restart().await.expect("applied");
    assert_eq!(applied.restored_attachment_count, Some(1));
    assert_eq!(names_in(&fx.attachments), vec!["1".to_string()]);
    let dirs = attachment_dirs(fx.dir.path());
    assert_eq!(dirs.len(), 2, "{dirs:?}");
    assert!(dirs[1].starts_with("attachments.pre-restore-"), "{dirs:?}");
    let aside = fx.dir.path().join(&dirs[1]);
    assert_eq!(names_in(&aside), vec!["1.thumb.jpg".to_string()]);
    assert_eq!(
        std::fs::read(aside.join("1.thumb.jpg")).unwrap(),
        b"old thumb"
    );
}

/// When an entry without a row cannot be moved aside, the restore is refused:
/// the ones already moved go back, nothing is deleted, the reservation stays.
#[tokio::test]
async fn a_restore_is_refused_when_an_entry_without_a_row_cannot_be_moved_aside() {
    let fx = fixture().await;
    add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    std::fs::write(fx.attachments.join("998"), b"first stray").unwrap();
    std::fs::write(fx.attachments.join("999"), b"second stray").unwrap();
    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    fx.pool().close().await;
    let db_before = std::fs::read(&fx.db_path).unwrap();

    let faults = RenameFaults(fx.dir.path());
    faults.fail_from(&fx.attachments.join("999"));
    let err = fx.try_restart().await.unwrap_err();
    assert!(!err.must_stop_startup(), "{err}");
    assert!(err.to_string().contains("退避に失敗"), "{err}");
    assert_eq!(std::fs::read(&fx.db_path).unwrap(), db_before);
    assert_eq!(names_in(&fx.attachments), vec!["1", "998", "999"]);
    assert_eq!(
        std::fs::read(fx.attachments.join("998")).unwrap(),
        b"first stray"
    );
    assert_eq!(attachment_dirs(fx.dir.path()), vec!["attachments"]);
    assert!(fx.pending().exists());
    assert!(!fx.marker().exists());

    // The cause gone, the next start applies it.
    faults.clear();
    assert!(fx.try_restart().await.unwrap().is_some());
    assert_eq!(names_in(&fx.attachments), vec!["1"]);
}

#[tokio::test]
async fn staging_refuses_a_backup_whose_files_do_not_match_its_rows() {
    for (edit, expected) in [
        (
            "DELETE FROM banto_backup_attachment_files WHERE kind = 'body'",
            "記録 1 件に対して実体が 0 件",
        ),
        (
            "UPDATE banto_backup_attachment_files SET content = x'00112233'",
            "内容が壊れています",
        ),
        (
            "UPDATE banto_backup_attachment_files SET size_bytes = 3, sha256 = 'beef'",
            "サイズまたは SHA-256 が記録と違います",
        ),
        (
            "INSERT INTO banto_backup_attachment_files VALUES (999, 'body', 1, 'x', x'00')",
            "添付 999 の記録がデータベースにありません",
        ),
        (
            "INSERT INTO banto_backup_attachment_files \
             SELECT attachment_id, 'thumb', size_bytes, sha256, content \
             FROM banto_backup_attachment_files",
            "サムネイルの記録がありません",
        ),
        ("DELETE FROM attachments", "記録がデータベースにありません"),
    ] {
        let fx = fixture().await;
        add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
        let backup = fx.svc.create().await.unwrap();
        edit_file(&fx.backup_path(&backup), edit).await;

        let err = fx
            .svc
            .stage_restore_from_file(&backup.file_name)
            .await
            .expect_err(edit);
        let message = validation_message(err);
        assert!(message.contains(expected), "{edit}: {message}");
        assert!(fx.svc.pending_restore().await.is_none(), "{edit}");

        // The same file, uploaded.
        let bytes = tokio::fs::read(fx.backup_path(&backup)).await.unwrap();
        let err = fx
            .svc
            .stage_restore_from_bytes(&bytes)
            .await
            .expect_err(edit);
        assert!(validation_message(err).contains(expected), "{edit}");
        assert!(fx.svc.pending_restore().await.is_none(), "{edit}");
    }
}

#[tokio::test]
async fn a_pending_restore_tampered_with_after_staging_is_not_applied() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    let pending = fx.svc.pending_restore_path().unwrap();
    edit_file(
        &pending,
        "UPDATE banto_backup_attachment_files SET content = x'00'",
    )
    .await;

    assert!(fx.restart().await.is_none());
    assert!(!pending.exists(), "the bad pending file is deleted");
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
    assert_eq!(attachment_dirs(fx.dir.path()), vec!["attachments"]);
}

#[tokio::test]
async fn current_files_that_cannot_go_into_the_pre_restore_backup_are_kept_aside() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    // Now the current state is broken: a row whose file is gone, next to one
    // that is fine.
    let broken = add_attachment(fx.pool(), &fx.attachments, b"broken", None).await;
    let fine = add_attachment(fx.pool(), &fx.attachments, b"fine", None).await;
    tokio::fs::remove_file(fx.attachments.join(broken.to_string()))
        .await
        .unwrap();

    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    let applied = fx.restart().await.expect("the restore is not held up");

    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
    // The safety backup is the database alone...
    let pre_restore = fx.scope().join(&applied.pre_restore_backup_file_name);
    assert_eq!(
        embedded::embedded_attachment_count(&pre_restore).await,
        None
    );
    assert!(!has_embedded_table(&pre_restore).await);
    // ...and the files that were current are in a directory of their own.
    let dirs = attachment_dirs(fx.dir.path());
    assert_eq!(dirs.len(), 2, "{dirs:?}");
    assert!(dirs[1].starts_with("attachments.pre-restore-"), "{dirs:?}");
    assert_eq!(
        names_in(&fx.dir.path().join(&dirs[1])),
        vec![id.to_string(), fine.to_string()]
    );
}

/// The process died after the attachments directory was swapped and before
/// the database was: the next start moves the old directory back and applies
/// the restore from the start.
#[tokio::test]
async fn a_swap_interrupted_before_the_database_is_rolled_back_and_applied_again() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    let current = add_attachment(fx.pool(), &fx.attachments, b"current", None).await;
    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();

    // What the killed process left: the marker, the live directory moved to
    // `.restore-old`, and the (here: half-right) new files in its place.
    let old = fx.dir.path().join("attachments.restore-old");
    tokio::fs::write(fx.scope().join(RESTORE_IN_PROGRESS_FILE_NAME), "swapping")
        .await
        .unwrap();
    tokio::fs::rename(&fx.attachments, &old).await.unwrap();
    tokio::fs::create_dir_all(&fx.attachments).await.unwrap();
    tokio::fs::write(fx.attachments.join("half"), b"written")
        .await
        .unwrap();

    let applied = fx.restart().await.expect("applied on the retry");
    assert_eq!(applied.restored_attachment_count, Some(1));
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
    assert_eq!(attachment_dirs(fx.dir.path()), vec!["attachments"]);
    // The rollback put the CURRENT files back before the pre-restore backup
    // was taken, so it holds both of them.
    let pre_restore = fx.scope().join(&applied.pre_restore_backup_file_name);
    assert_eq!(
        embedded::embedded_attachment_count(&pre_restore).await,
        Some(2)
    );
    let pool = banto_storage::connect_sqlite(&pre_restore).await.unwrap();
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT attachment_id FROM banto_backup_attachment_files ORDER BY attachment_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    pool.close().await;
    assert_eq!(ids, vec![id, current]);
}

/// The process died right after the database was swapped: the next start
/// keeps the new directory, drops the embedded table and removes the old
/// directory.
#[tokio::test]
async fn a_restore_interrupted_after_the_database_swap_is_finished_at_the_next_start() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    fx.pool().close().await;

    // What the killed process left: the backup as the database (table and
    // all), the old directory, the marker - and no pending file.
    tokio::fs::copy(fx.backup_path(&backup), &fx.db_path)
        .await
        .unwrap();
    let old = fx.dir.path().join("attachments.restore-old");
    tokio::fs::create_dir_all(&old).await.unwrap();
    tokio::fs::write(old.join("7"), b"old file").await.unwrap();
    let marker = fx.scope().join(RESTORE_IN_PROGRESS_FILE_NAME);
    tokio::fs::write(&marker, "swapping").await.unwrap();
    assert!(has_embedded_table(&fx.db_path).await);

    let applied = BackupService::apply_pending_restore_at_startup_with_attachments(
        &fx.db_path,
        &test_manifest(),
        Some(&fx.attachments),
    )
    .await
    .unwrap();
    assert!(applied.is_none(), "nothing is pending");
    assert!(!has_embedded_table(&fx.db_path).await);
    assert!(!old.exists());
    assert!(!marker.exists());
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
}

#[tokio::test]
async fn startup_removes_backups_a_killed_process_left_half_written() {
    let fx = fixture().await;
    let done = fx.svc.create().await.unwrap();
    for leftover in [".backup-1-2.tmp", ".backup-1-2.tmp-journal"] {
        tokio::fs::write(fx.scope().join(leftover), b"partial")
            .await
            .unwrap();
    }
    // Never listed, never readable.
    assert_eq!(fx.svc.list().await.unwrap().len(), 1);
    assert!(fx.svc.read(".backup-1-2.tmp").await.is_err());

    assert!(fx.restart().await.is_none());
    assert_eq!(names_in(&fx.scope()), vec![done.file_name]);
}

/// Cross-review of #1164 / Codex: the live directory was moved out, the new
/// one could not be moved in, and the old one could not be moved back. The
/// marker must survive that, the start must be refused, and a later start
/// must end with the old database next to ITS files.
#[tokio::test]
async fn a_swap_that_cannot_be_undone_keeps_the_marker_and_is_recovered_later() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    let current = add_attachment(fx.pool(), &fx.attachments, b"current", None).await;
    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    let current_files = vec![id.to_string(), current.to_string()];

    let faults = RenameFaults(fx.dir.path());
    faults.fail(&fx.staging_dir(), &fx.attachments);
    faults.fail(&fx.old_dir(), &fx.attachments);
    let err = fx.try_restart().await.unwrap_err();
    assert!(err.must_stop_startup(), "{err}");
    // The current files are in `.restore-old`, and everything that says so
    // is still there.
    assert!(fx.marker().exists());
    assert!(!fx.attachments.exists());
    assert_eq!(names_in(&fx.old_dir()), current_files);
    assert!(fx.pending().exists());
    assert_eq!(fx.row_ids().await, vec![id, current]);

    // A start that still cannot move it back: refused again, nothing deleted.
    let err = fx.try_restart().await.unwrap_err();
    assert!(err.must_stop_startup(), "{err}");
    assert!(fx.marker().exists());
    assert_eq!(names_in(&fx.old_dir()), current_files);

    // Now the old directory can be moved back (the swap itself still fails):
    // the old database and its files are a pair again, and the start goes on.
    faults.clear();
    faults.fail(&fx.staging_dir(), &fx.attachments);
    let err = fx.try_restart().await.unwrap_err();
    assert!(!err.must_stop_startup(), "{err}");
    assert_eq!(names_in(&fx.attachments), current_files);
    assert_eq!(
        std::fs::read(fx.attachments.join(current.to_string())).unwrap(),
        b"current"
    );
    assert_eq!(fx.row_ids().await, vec![id, current]);
    assert_eq!(attachment_dirs(fx.dir.path()), vec!["attachments"]);
    assert!(!fx.marker().exists());
    assert!(fx.pending().exists());

    // And with nothing in the way, the restore is applied.
    faults.clear();
    let applied = fx.restart().await.expect("applied");
    assert_eq!(applied.restored_attachment_count, Some(1));
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
    assert_eq!(fx.row_ids().await, vec![id]);
    assert_eq!(attachment_dirs(fx.dir.path()), vec!["attachments"]);
    assert!(!fx.marker().exists());
}

/// The same when it is the database that cannot be swapped after the
/// directory was: the directory must go back, and when it cannot, the start
/// is refused until it can.
#[tokio::test]
async fn a_database_swap_that_fails_puts_the_files_back_or_stops_the_start() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    let current = add_attachment(fx.pool(), &fx.attachments, b"current", None).await;
    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    let current_files = vec![id.to_string(), current.to_string()];

    let faults = RenameFaults(fx.dir.path());
    faults.fail(&fx.pending(), &fx.db_path);
    faults.fail(&fx.old_dir(), &fx.attachments);
    let err = fx.try_restart().await.unwrap_err();
    assert!(err.must_stop_startup(), "{err}");
    assert!(fx.marker().exists());
    assert_eq!(names_in(&fx.old_dir()), current_files);
    assert_eq!(fx.row_ids().await, vec![id, current]);

    // The directory can be moved back; the database still cannot be swapped.
    faults.clear();
    faults.fail(&fx.pending(), &fx.db_path);
    let err = fx.try_restart().await.unwrap_err();
    assert!(!err.must_stop_startup(), "{err}");
    assert_eq!(names_in(&fx.attachments), current_files);
    assert_eq!(fx.row_ids().await, vec![id, current]);
    assert_eq!(attachment_dirs(fx.dir.path()), vec!["attachments"]);
    assert!(!fx.marker().exists());
    assert!(fx.pending().exists());
}

/// What a process killed between the database swap and the cleanup leaves,
/// with the marker's content as given: the backup as the database (table and
/// all), the old directory with a file, no pending file.
async fn killed_after_the_database_swap(fx: &Fixture, marker: &str) -> i64 {
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    fx.pool().close().await;
    tokio::fs::copy(fx.backup_path(&backup), &fx.db_path)
        .await
        .unwrap();
    tokio::fs::create_dir_all(fx.old_dir()).await.unwrap();
    tokio::fs::write(fx.old_dir().join("7"), b"old file")
        .await
        .unwrap();
    tokio::fs::write(fx.marker(), marker).await.unwrap();
    id
}

/// Codex review of #1164: a start that finds `committed` must not write the
/// marker again - a process killed in the middle of that write used to leave
/// it empty, and the start after that read "not committed" and moved the old
/// attachments back under the restored database. Here every write of the
/// marker fails, and the cleanup still completes: it was not attempted.
#[tokio::test]
async fn a_committed_marker_is_not_written_again() {
    let fx = fixture().await;
    let id = killed_after_the_database_swap(&fx, "committed").await;
    let faults = RenameFaults(fx.dir.path());
    faults.fail_from(&fx.scope().join("restore-in-progress.tmp"));

    assert!(fx.try_restart().await.unwrap().is_none());
    assert!(!has_embedded_table(&fx.db_path).await);
    assert!(!fx.old_dir().exists());
    assert!(!fx.marker().exists());
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
}

/// The marker is replaced by a rename, never written in place: when the
/// rename fails, the marker still says what it said (`swapping`), the
/// database keeps the embedded table that tells the next start the swap
/// happened, and nothing is deleted. No temporary file is left either.
#[tokio::test]
async fn a_marker_that_cannot_be_replaced_keeps_its_previous_content() {
    let fx = fixture().await;
    let id = killed_after_the_database_swap(&fx, "swapping").await;
    let faults = RenameFaults(fx.dir.path());
    faults.fail_from(&fx.scope().join("restore-in-progress.tmp"));

    assert!(fx.try_restart().await.unwrap().is_none());
    assert_eq!(std::fs::read_to_string(fx.marker()).unwrap(), "swapping");
    assert!(has_embedded_table(&fx.db_path).await);
    assert_eq!(names_in(&fx.old_dir()), vec!["7"]);
    assert!(!fx.scope().join("restore-in-progress.tmp").exists());

    faults.clear();
    assert!(fx.try_restart().await.unwrap().is_none());
    assert!(!has_embedded_table(&fx.db_path).await);
    assert!(!fx.old_dir().exists());
    assert!(!fx.marker().exists());
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
}

/// Codex review of #1164: the start could not record `committed` after the
/// database swap, so the marker still says `swapping` while the app runs.
/// Reserving another restore is refused until the cleanup is finished - a
/// new pending file must not be there for the next start to misread.
#[tokio::test]
async fn staging_is_refused_while_a_restore_is_unfinished() {
    let fx = fixture().await;
    add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    for content in ["swapping 10-20", "committed", ""] {
        tokio::fs::write(fx.marker(), content).await.unwrap();
        let err = fx
            .svc
            .stage_restore_from_file(&backup.file_name)
            .await
            .unwrap_err();
        assert!(
            other_message(err).contains("後片付けがまだ終わっていない"),
            "{content:?}"
        );
        let bytes = std::fs::read(fx.backup_path(&backup)).unwrap();
        assert!(fx.svc.stage_restore_from_bytes(&bytes).await.is_err());
        assert!(fx.svc.pending_restore().await.is_none(), "{content:?}");
    }
    tokio::fs::remove_file(fx.marker()).await.unwrap();
    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
}

/// The same hole from the start's side: the database was swapped, `committed`
/// could not be recorded (the marker still says `swapping`, with the identity
/// of the reservation that was applied), and a pending file is there all the
/// same (placed by hand). It is not the reservation the marker recorded, so
/// it does not prove "the database was not swapped": the old attachments are
/// NOT moved back under the restored database. The cleanup is finished, then
/// the new reservation is applied.
#[tokio::test]
async fn a_reservation_made_after_an_unfinished_restore_does_not_roll_it_back() {
    let fx = fixture().await;
    let id = killed_after_the_database_swap(&fx, "swapping 1-1").await;
    let backups = names_in(&fx.scope());
    let backup = backups.iter().find(|n| n.starts_with("banto-")).unwrap();
    tokio::fs::copy(fx.scope().join(backup), fx.pending())
        .await
        .unwrap();

    let applied = fx.try_restart().await.unwrap();
    assert!(applied.is_some(), "the new reservation is applied");
    // Never rolled back: the old directory's file did not return.
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
    assert!(!fx.old_dir().exists());
    assert!(!fx.marker().exists());
    assert!(!has_embedded_table(&fx.db_path).await);
}

/// The reservation the marker recorded, still there: the database was not
/// swapped, and the old directory is moved back (as before).
#[tokio::test]
async fn the_reservation_a_swapping_marker_recorded_rolls_the_swap_back() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    fx.svc
        .stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    fx.pool().close().await;

    // Stopped after the directory was moved out, before the database swap.
    let faults = RenameFaults(fx.dir.path());
    faults.fail(&fx.pending(), &fx.db_path);
    faults.fail(&fx.old_dir(), &fx.attachments);
    let err = fx.try_restart().await.unwrap_err();
    assert!(err.must_stop_startup(), "{err}");
    let marker = std::fs::read_to_string(fx.marker()).unwrap();
    assert!(marker.starts_with("swapping "), "{marker}");
    assert!(fx.old_dir().exists());

    faults.clear();
    assert!(fx.try_restart().await.unwrap().is_some());
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
    assert!(!fx.old_dir().exists());
    assert!(!fx.marker().exists());
}

/// An empty or damaged marker says nothing about which database is in place.
/// With a moved-out directory next to it the start is refused and nothing is
/// deleted or moved - in particular the old files are NOT moved back under
/// what may be the restored database.
#[tokio::test]
async fn an_empty_or_damaged_marker_next_to_a_moved_out_directory_stops_the_start() {
    for content in ["", "commi", "\0\0\0\0"] {
        let fx = fixture().await;
        let id = killed_after_the_database_swap(&fx, content).await;

        let err = fx.try_restart().await.unwrap_err();
        assert!(err.must_stop_startup(), "{content:?}: {err}");
        assert!(err.to_string().contains("空か壊れて"), "{err}");
        assert_eq!(std::fs::read_to_string(fx.marker()).unwrap(), content);
        assert_eq!(names_in(&fx.old_dir()), vec!["7"]);
        assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
        assert!(has_embedded_table(&fx.db_path).await);
    }
}

/// Without a moved-out directory there is nothing an empty marker could get
/// wrong: the start goes on (and finishes what the database shows is left).
#[tokio::test]
async fn an_empty_marker_without_a_moved_out_directory_does_not_stop_the_start() {
    let fx = fixture().await;
    let id = killed_after_the_database_swap(&fx, "").await;
    tokio::fs::remove_dir_all(fx.old_dir()).await.unwrap();

    assert!(fx.try_restart().await.unwrap().is_none());
    assert!(!has_embedded_table(&fx.db_path).await);
    assert!(!fx.marker().exists());
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
}

/// A marker that cannot be read is not "no marker": with a moved-out
/// directory next to it, nothing is deleted and the start is refused.
#[tokio::test]
async fn an_unreadable_marker_next_to_a_moved_out_directory_stops_the_start() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    fx.pool().close().await;
    tokio::fs::rename(&fx.attachments, fx.old_dir())
        .await
        .unwrap();
    tokio::fs::create_dir_all(fx.scope()).await.unwrap();
    // A directory in the marker's place: reading it fails, and not with
    // "not found".
    tokio::fs::create_dir(fx.marker()).await.unwrap();

    let err = fx.try_restart().await.unwrap_err();
    assert!(err.must_stop_startup(), "{err}");
    assert_eq!(names_in(&fx.old_dir()), vec![id.to_string()]);
    assert!(fx.marker().exists());
}

/// Without a marker a `.restore-old` directory with files in it is nobody's
/// to delete: it stays, and a restore that would need its place is refused.
#[tokio::test]
async fn a_moved_out_directory_without_a_marker_is_never_deleted() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    let backup = fx.svc.create().await.unwrap();
    tokio::fs::create_dir_all(fx.old_dir()).await.unwrap();
    tokio::fs::write(fx.old_dir().join("7"), b"somebody's file")
        .await
        .unwrap();

    // Nothing pending: nothing is touched.
    assert!(fx.try_restart().await.unwrap().is_none());
    assert_eq!(names_in(&fx.old_dir()), vec!["7"]);

    let fx2 = BackupService::new(
        fx.db_path.clone(),
        Db::Sqlite(banto_storage::connect_sqlite(&fx.db_path).await.unwrap()),
    )
    .with_migrations(test_manifest())
    .with_attachments_dir(fx.attachments.clone());
    fx2.stage_restore_from_file(&backup.file_name)
        .await
        .unwrap();
    fx2.sqlite_pool().unwrap().close().await;
    let err = fx.try_restart().await.unwrap_err();
    assert!(!err.must_stop_startup(), "{err}");
    assert_eq!(names_in(&fx.old_dir()), vec!["7"]);
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
    assert!(fx.pending().exists());
    assert_eq!(
        attachment_dirs(fx.dir.path()),
        vec!["attachments", "attachments.restore-old"]
    );
}

/// `swapping` without the pending file is the restored database only when it
/// still carries the embedded table. A pending file removed by hand after a
/// stuck swap leaves the OLD database: its files go back, they are not
/// deleted as "the directory that was replaced".
#[tokio::test]
async fn a_stuck_swap_whose_pending_file_was_removed_puts_the_old_files_back() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"body", None).await;
    fx.pool().close().await;
    tokio::fs::rename(&fx.attachments, fx.old_dir())
        .await
        .unwrap();
    tokio::fs::create_dir_all(fx.scope()).await.unwrap();
    tokio::fs::write(fx.marker(), "swapping").await.unwrap();

    assert!(fx.try_restart().await.unwrap().is_none());
    assert_eq!(names_in(&fx.attachments), vec![id.to_string()]);
    assert_eq!(attachment_dirs(fx.dir.path()), vec!["attachments"]);
    assert!(!fx.marker().exists());
}

/// Issue #1176 (`banto-serve backup --out`): a backup written to a path of
/// the caller's choice has the content of `create`'s, and the import accepts
/// it.
#[tokio::test]
async fn a_backup_written_to_a_chosen_path_carries_the_files_and_imports() {
    let fx = fixture().await;
    let with_thumb =
        add_attachment(fx.pool(), &fx.attachments, b"first body", Some(b"thumb")).await;
    let plain = add_attachment(fx.pool(), &fx.attachments, b"second", None).await;
    let out_dir = tempdir().unwrap();
    let out = out_dir.path().join("demo.sqlite3");

    let created = fx.svc.create_to(&out).await.expect("create_to");
    assert_eq!(created.file_name, "demo.sqlite3");
    assert_eq!(created.attachment_count, Some(2));
    let bytes = tokio::fs::read(&out).await.unwrap();
    assert_eq!(created.size_bytes, bytes.len() as u64);
    // Only the finished file is in the folder, and the backup folder of the
    // database got nothing.
    assert_eq!(names_in(out_dir.path()), vec!["demo.sqlite3".to_string()]);
    assert_eq!(names_in(&fx.scope()), Vec::<String>::new());

    let pool = banto_storage::connect_sqlite(&out).await.unwrap();
    let entries: Vec<(i64, String, Vec<u8>)> = sqlx::query_as(
        "SELECT attachment_id, kind, content FROM banto_backup_attachment_files \
         ORDER BY attachment_id, kind",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    pool.close().await;
    assert_eq!(
        entries,
        vec![
            (with_thumb, "body".to_string(), b"first body".to_vec()),
            (with_thumb, "thumb".to_string(), b"thumb".to_vec()),
            (plain, "body".to_string(), b"second".to_vec()),
        ]
    );
    assert!(!has_embedded_table(&fx.db_path).await);

    // The checks of the import (the same as a restore's) pass.
    let bytes = tokio::fs::read(&out).await.unwrap();
    let imported = fx
        .svc
        .import_from_bytes("demo.sqlite3", &bytes)
        .await
        .expect("import");
    assert_eq!(imported.attachment_count, Some(2));
}

#[tokio::test]
async fn a_backup_to_a_chosen_path_fails_like_create_when_a_file_does_not_match() {
    let fx = fixture().await;
    let id = add_attachment(fx.pool(), &fx.attachments, b"the body", None).await;
    tokio::fs::remove_file(fx.attachments.join(id.to_string()))
        .await
        .unwrap();
    let out_dir = tempdir().unwrap();
    let out = out_dir.path().join("demo.sqlite3");

    let from_create = other_message(fx.svc.create().await.unwrap_err());
    let from_create_to = other_message(fx.svc.create_to(&out).await.unwrap_err());
    assert_eq!(from_create_to, from_create);
    assert!(
        from_create_to.contains("実体がありません"),
        "{from_create_to}"
    );
    // Nothing is left: neither the file nor an in-progress one.
    assert_eq!(names_in(out_dir.path()), Vec::<String>::new());
}

#[tokio::test]
async fn a_backup_to_a_chosen_path_never_replaces_a_file() {
    let fx = fixture().await;
    let out_dir = tempdir().unwrap();
    let out = out_dir.path().join("demo.sqlite3");
    tokio::fs::write(&out, b"mine").await.unwrap();

    let message = other_message(fx.svc.create_to(&out).await.unwrap_err());
    assert!(message.contains("既にあります"), "{message}");
    assert_eq!(tokio::fs::read(&out).await.unwrap(), b"mine");
    assert_eq!(names_in(out_dir.path()), vec!["demo.sqlite3".to_string()]);

    // The database file itself is a file that exists, too.
    let message = other_message(fx.svc.create_to(&fx.db_path).await.unwrap_err());
    assert!(message.contains("既にあります"), "{message}");

    // A folder that is not there is said so, and not created.
    let missing = out_dir.path().join("nowhere").join("demo.sqlite3");
    let message = other_message(fx.svc.create_to(&missing).await.unwrap_err());
    assert!(message.contains("フォルダ"), "{message}");
    assert!(!out_dir.path().join("nowhere").exists());
}

#[tokio::test]
async fn a_backup_to_a_chosen_path_is_refused_while_a_restore_is_unfinished() {
    let fx = fixture().await;
    tokio::fs::create_dir_all(fx.scope()).await.unwrap();
    tokio::fs::write(fx.marker(), RESTORE_STATE_SWAPPING)
        .await
        .unwrap();
    let out_dir = tempdir().unwrap();
    let out = out_dir.path().join("demo.sqlite3");

    let message = other_message(fx.svc.create_to(&out).await.unwrap_err());
    assert!(message.contains("後片付け"), "{message}");
    assert_eq!(names_in(out_dir.path()), Vec::<String>::new());
}
