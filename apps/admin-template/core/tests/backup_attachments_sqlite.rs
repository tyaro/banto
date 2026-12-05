//! Backup / restore with attachments, end to end on the real migrations and
//! the real `AttachmentsService` (Issue #1162,
//! `docs/design/backup-attachments-design.md`): after a restore, every
//! attachment of the backup OPENS again - the row is there, the body is the
//! one that was uploaded, and so is the thumbnail - and what was uploaded
//! after the backup is gone from both the table and the directory.
//!
//! The failure paths (a file missing or differing from its row, a tampered
//! backup, the older format without attachments, an interrupted swap) are
//! tested next to the service, in `banto-admin-services`'s `backup` tests.
//!
//! `pnpm scaffold` deletes this file together with the attachments feature.

use admin_template_core::backup::BackupService;
use admin_template_core::db::{init_db, sqlite_migration_manifest};
use admin_template_core::startup::sqlite_attachments_dir;
use banto_attachments::{AttachmentMeta, AttachmentsService, NewAttachment};
use banto_core::BantoError;

/// A 2x2 PNG: small, and an image the service makes a thumbnail of.
const PNG_2X2: [u8; 73] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x02, 0x00, 0x00, 0x00, 0xFD, 0xD4, 0x9A,
    0x73, 0x00, 0x00, 0x00, 0x10, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x38, 0x91, 0x62, 0x04,
    0x44, 0x0C, 0x10, 0x0A, 0x00, 0x28, 0xAE, 0x05, 0x79, 0xAA, 0xE0, 0x88, 0x61, 0x00, 0x00, 0x00,
    0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

async fn upload(attachments: &AttachmentsService, file_name: &str, bytes: &[u8]) -> AttachmentMeta {
    attachments
        .upload(NewAttachment {
            resource: "items".to_string(),
            resource_id: "1".to_string(),
            file_name: file_name.to_string(),
            created_by: None,
            bytes: bytes.to_vec(),
        })
        .await
        .expect("upload")
}

#[tokio::test]
async fn attachments_of_a_backup_open_again_after_the_restore() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("admin-template.sqlite3");
    let db = init_db(&db_path).await.unwrap();
    // The directory both entry points hand to the backup service - the one
    // `AttachmentsService` is built on.
    let attachments_dir = sqlite_attachments_dir(&db_path).expect("the template has attachments");
    let attachments = AttachmentsService::new(db.clone(), attachments_dir.clone());
    let backup = BackupService::new(db_path.clone(), db.clone())
        .with_migrations(sqlite_migration_manifest())
        .with_attachments_dir(attachments_dir.clone());

    let note = upload(&attachments, "note.txt", b"a note, as uploaded").await;
    let image = upload(&attachments, "pixel.png", &PNG_2X2).await;
    assert!(image.has_thumbnail, "the fixture image gets a thumbnail");
    let thumbnail = attachments.read_thumbnail(image.id).await.unwrap();

    let info = backup.create().await.expect("backup");
    assert_eq!(info.attachment_count, Some(2));

    // After the backup: the image is deleted, something else is uploaded.
    attachments.delete(image.id).await.unwrap();
    let later = upload(&attachments, "later.txt", b"uploaded after the backup").await;

    // Restore (the pool is closed first, as at a real restart).
    backup
        .stage_restore_from_file(&info.file_name)
        .await
        .expect("stage");
    db.as_sqlite().unwrap().close().await;
    drop((attachments, backup, db));
    let applied = BackupService::apply_pending_restore_at_startup_with_attachments(
        &db_path,
        &sqlite_migration_manifest(),
        Some(&attachments_dir),
    )
    .await
    .unwrap()
    .expect("the staged restore is applied");
    assert_eq!(applied.restored_attachment_count, Some(2));

    // The app starts on the restored database (migrations run as usual)...
    let restored = init_db(&db_path)
        .await
        .expect("the restored database opens");
    let attachments = AttachmentsService::new(restored.clone(), attachments_dir.clone());

    // ...and both attachments of the backup open: same row, same bytes.
    let (meta, body) = attachments.read_body(note.id).await.expect("note opens");
    assert_eq!(body, b"a note, as uploaded");
    assert_eq!(meta.sha256, note.sha256);
    assert_eq!(meta.size_bytes, note.size_bytes);
    let (meta, body) = attachments.read_body(image.id).await.expect("image opens");
    assert_eq!(body, PNG_2X2);
    assert_eq!(meta.sha256, image.sha256);
    assert!(meta.has_thumbnail);
    assert_eq!(
        attachments.read_thumbnail(image.id).await.unwrap(),
        thumbnail
    );

    // What came after the backup is in neither the table nor the directory.
    assert!(matches!(
        attachments.read_body(later.id).await,
        Err(BantoError::NotFound { .. })
    ));
    assert!(!attachments_dir.join(later.id.to_string()).exists());

    // A new upload works on the restored pair, and so does the next backup.
    let fresh = upload(&attachments, "fresh.txt", b"after the restore").await;
    assert!(fresh.id > image.id, "ids go on after the backup's");
    let next = BackupService::new(db_path.clone(), restored.clone())
        .with_migrations(sqlite_migration_manifest())
        .with_attachments_dir(attachments_dir)
        .create()
        .await
        .expect("a backup of the restored state");
    assert_eq!(next.attachment_count, Some(3));
}
