//! `banto-serve check-attachments` as a real process: the exit codes, what it
//! prints, and that it creates and changes nothing (Issue #1333).

use std::path::Path;
use std::process::{Command, Stdio};

use admin_template_core::db::init_db;
use banto_attachments::{AttachmentsService, NewAttachment};

fn check(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_banto-serve"))
        .arg("check-attachments")
        .args(args)
        .current_dir(dir)
        .env("BANTO_DB", dir.join("app.db"))
        .env_remove("BANTO_ATTACHMENTS_DIR")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// A started database with one attachment per `parents`, closed again.
async fn database(dir: &Path, parents: &[(&str, &str)]) -> Vec<i64> {
    let db = init_db(dir.join("app.db")).await.unwrap();
    let service = AttachmentsService::new(db.clone(), dir.join("attachments"));
    let mut ids = Vec::new();
    for (index, (resource, resource_id)) in parents.iter().enumerate() {
        let meta = service
            .upload(NewAttachment {
                resource: resource.to_string(),
                resource_id: resource_id.to_string(),
                file_name: "password-list.txt".to_string(),
                created_by: None,
                bytes: format!("body {index}").into_bytes(),
            })
            .await
            .unwrap();
        ids.push(meta.id);
    }
    db.as_sqlite().unwrap().close().await;
    ids
}

#[tokio::test]
async fn no_difference_exits_0() {
    let dir = tempfile::tempdir().unwrap();
    database(dir.path(), &[("items", "1")]).await;
    let (code, stdout, stderr) = check(dir.path(), &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    assert!(stdout.contains("食い違いはありません"), "{stdout}");
}

#[tokio::test]
async fn differences_exit_3_with_ids_and_nothing_is_changed() {
    let dir = tempfile::tempdir().unwrap();
    let ids = database(
        dir.path(),
        &[("items", "1"), ("items", "999999"), ("unknown", "x")],
    )
    .await;
    let files = dir.path().join("attachments");
    std::fs::remove_file(files.join(ids[0].to_string())).unwrap();
    std::fs::write(files.join("900"), b"left").unwrap();
    let database_before = std::fs::read(dir.path().join("app.db")).unwrap();

    let (code, stdout, stderr) = check(dir.path(), &[]);

    assert_eq!(code, Some(3), "{stdout}{stderr}");
    for expected in [
        "1. 行はあるのに本体が無い: 1 件".to_string(),
        format!("id {}（親: items/1）", ids[0]),
        "3. ファイルはあるのに行が無い: 1 件\n  900\n".to_string(),
        format!("id {}（親: items/999999）", ids[1]),
        "親を確かめられない（知らない種類など）: 1 件".to_string(),
    ] {
        assert!(stdout.contains(&expected), "{expected}\n{stdout}");
    }
    assert!(!stdout.contains("password-list"), "{stdout}");
    assert!(!files.join(ids[0].to_string()).exists());
    assert_eq!(std::fs::read(files.join("900")).unwrap(), b"left");
    assert_eq!(
        std::fs::read(dir.path().join("app.db")).unwrap(),
        database_before
    );
}

#[test]
fn a_missing_database_exits_1_and_nothing_is_created() {
    let dir = tempfile::tempdir().unwrap();
    let (code, stdout, stderr) = check(dir.path(), &[]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stderr.contains("がありません"), "{stderr}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// A database that is not this version's is left alone: no migration runs.
#[tokio::test]
async fn a_database_behind_on_migrations_exits_1_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    database(dir.path(), &[]).await;
    let db = banto_storage::Db::connect_sqlite(dir.path().join("app.db"))
        .await
        .unwrap();
    let pool = db.as_sqlite().unwrap();
    sqlx::query(
        "DELETE FROM _sqlx_migrations WHERE version = (SELECT MAX(version) FROM _sqlx_migrations)",
    )
    .execute(pool)
    .await
    .unwrap();
    pool.close().await;
    let before = std::fs::read(dir.path().join("app.db")).unwrap();

    let (code, stdout, stderr) = check(dir.path(), &[]);

    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stderr.contains("移行が済んでいません"), "{stderr}");
    assert_eq!(std::fs::read(dir.path().join("app.db")).unwrap(), before);
    assert!(!dir.path().join("attachments").exists());
}

#[test]
fn an_argument_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    let (code, _, stderr) = check(dir.path(), &["--delete"]);
    assert_eq!(code, Some(2), "{stderr}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
