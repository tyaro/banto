use super::*;
use serde_json::{json, Value};
use std::fs;

const MIGRATIONS: &[(i64, Vec<u8>, bool)] = &[(1, Vec::new(), true)];

fn check(root: &Path) -> RestoreCheck<'_> {
    RestoreCheck {
        destination: root,
        database_id: Uuid::from_u128(1),
        app_id: "test",
        app_version: "1",
        postgres_major: 15,
        migrations: MIGRATIONS,
        max_bytes: 100,
    }
}

fn fixture(root: &Path, count: Option<u64>) -> Uuid {
    let check = check(root);
    let id = Uuid::from_u128(2);
    let dir = root.join(id.to_string());
    fs::create_dir(&dir).unwrap();
    let mut files = vec![];
    let mut total = 0;
    let mut add = |name: String, data: &[u8]| {
        fs::write(dir.join(&name), data).unwrap();
        total += data.len();
        files.push(json!({"name":name, "bytes":data.len(), "sha256":sha256_hex(data)}));
    };
    add(format!("{id}.dump"), b"PGDMP");
    if let Some(n) = count {
        fs::create_dir(dir.join("attachments")).unwrap();
        for i in 1..=n {
            add(format!("attachments/{i}"), b"abc");
            add(format!("attachments/{i}.thumb.jpg"), b"jpg");
        }
    }
    let time = "2026-12-13 01:02:03";
    let manifest = json!({"format":1,"app_id":"test","app_version":"1",
        "database_id":check.database_id.to_string(),"started_utc":time,"finished_utc":time,
        "server_version":150010,"pg_dump":"15.10","pg_restore":"15.10",
        "migrations_sha256":sha256_hex(&serde_json::to_vec(check.migrations).unwrap()),
        "attachment_count":count,"files":files});
    let index = json!({"id":id.to_string(),"app_id":"test","database_id":check.database_id.to_string(),
        "finished_utc":time,"attachment_count":count,"payload_bytes":total});
    fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("history.json"), index.to_string()).unwrap();
    id
}

#[tokio::test]
async fn checks_completed_sets_and_distinguishes_empty_from_disabled() {
    for count in [None, Some(0), Some(2)] {
        let root = tempfile::tempdir().unwrap();
        let id = fixture(root.path(), count);
        let mut config = check(root.path());
        let (result, sizes) = config.verify_with_attachment_sizes(id).await.unwrap();
        assert_eq!(sizes, vec![3; 2 * count.unwrap_or_default() as usize]);
        assert_eq!(result.attachment_count, count);
        assert_eq!(result.payload_bytes, 5 + 6 * count.unwrap_or_default());
        config.max_bytes = result.payload_bytes - 1;
        assert!(config.verify(id).await.is_err());
    }
}

#[tokio::test]
async fn rejects_incompatible_metadata_and_noncanonical_names() {
    let root = tempfile::tempdir().unwrap();
    let id = fixture(root.path(), Some(1));
    let config = check(root.path());
    let dir = root.path().join(id.to_string());
    for (file, key, wrong) in [
        ("manifest.json", "/format", json!(2)),
        ("manifest.json", "/app_version", json!("2")),
        ("manifest.json", "/database_id", json!("other")),
        ("manifest.json", "/server_version", json!(160000)),
        ("manifest.json", "/pg_dump", json!("14.2")),
        ("manifest.json", "/migrations_sha256", json!("other")),
        ("manifest.json", "/files/0/name", json!("../outside")),
        ("manifest.json", "/files/1/name", json!("attachments/01")),
        ("manifest.json", "/files/2/name", json!("attachments/1")),
        (
            "manifest.json",
            "/files/2/name",
            json!("attachments/2.thumb.jpg"),
        ),
        ("manifest.json", "/files/1/bytes", json!(u64::MAX)),
        ("history.json", "/id", json!("other")),
        ("history.json", "/payload_bytes", json!(0)),
        ("history.json", "/attachment_count", Value::Null),
    ] {
        let path = dir.join(file);
        let bytes = fs::read(&path).unwrap();
        let mut data: Value = serde_json::from_slice(&bytes).unwrap();
        *data.pointer_mut(key).unwrap() = wrong;
        fs::write(&path, data.to_string()).unwrap();
        assert!(config.verify(id).await.is_err(), "{file} {key}");
        fs::write(path, bytes).unwrap();
    }
    fs::write(dir.join("manifest.json"), "{").unwrap();
    assert!(config.verify(id).await.is_err());
}

#[tokio::test]
async fn refuses_pending_extra_missing_linked_and_changed_files_without_repair() {
    let root = tempfile::tempdir().unwrap();
    let id = fixture(root.path(), Some(1));
    let config = check(root.path());
    let dir = root.path().join(id.to_string());
    for name in ["history.pending", "attachments/other"] {
        fs::write(dir.join(name), b"x").unwrap();
        assert!(config.verify(id).await.is_err());
        fs::remove_file(dir.join(name)).unwrap();
    }
    let body = dir.join("attachments/1");
    let link = root.path().join("external");
    fs::hard_link(&body, &link).unwrap();
    assert!(config.verify(id).await.is_err());
    fs::remove_file(&link).unwrap();
    fs::write(&body, b"xyz").unwrap();
    assert!(config.verify(id).await.is_err());
    assert_eq!(fs::read(&body).unwrap(), b"xyz");
    fs::remove_file(&body).unwrap();
    assert!(config.verify(id).await.is_err());
    assert!(!body.exists());
    #[cfg(unix)]
    {
        fs::write(&link, b"abc").unwrap();
        std::os::unix::fs::symlink(&link, &body).unwrap();
        assert!(config.verify(id).await.is_err());
    }
}
