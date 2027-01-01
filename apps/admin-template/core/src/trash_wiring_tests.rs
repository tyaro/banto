//! [`crate::trash_wiring`] (Issue #1361, design sections 7 and 11) with the
//! sample `items` and real attachment files, on the app's own SQLite
//! migrations. Every clock is passed in, so the 30-day and 24-hour edges are
//! exact. The PostgreSQL arms are in `tests/pg_attachments.rs`; who may call
//! what is in `rest/tests/trash.rs` and `src-tauri`'s `tests/trash.rs`.
//!
//! Each test has its own database file and attachments directory. Two
//! [`Bench::second_process`] handles on one file stand for two servers on one
//! database.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use banto_admin_services::trash::{self, TrashEntry, TrashService, PURGE_BATCH};
use banto_attachments::{AttachmentsService, NewAttachment};
use banto_core::{BantoError, FilterOp, FilterState, ListParams};
use banto_server::ServerEvent;
use banto_storage::Db;
use serde_json::json;
use tokio::sync::broadcast;

use crate::attachment_wiring::{
    attachment_parent_not_found, list_attachments, upload_attachment,
    with_before_upload_recheck_for_tests, AttachmentCaller, AttachmentParents, BeforeUploadRecheck,
};
use crate::audit::{AuditLogEntry, AuditLogService};
use crate::items::{ItemInput, ItemsService};
use crate::resources::AppResources;
use crate::trash_wiring::{
    CleanupReport, PurgeResult, TrashParts, TrashWiring, CLEANUP_INTERVAL, MAX_PURGE_ROWS,
    PURGE_AUDIT_IDS,
};
use crate::users::{Role, SessionPermissions};

const HOUR: u64 = 60 * 60;
const DAY: u64 = 24 * HOUR;

fn after(start: SystemTime, seconds: u64) -> SystemTime {
    start + Duration::from_secs(seconds)
}

struct Bench {
    _dir: tempfile::TempDir,
    db_path: PathBuf,
    files: PathBuf,
    db: Db,
    items: ItemsService,
    attachments: AttachmentsService,
    audit: AuditLogService,
    events: broadcast::Sender<ServerEvent>,
    trash: TrashWiring,
}

/// One "process": its own pool, services and wiring over the file at
/// `db_path`.
struct Process {
    db: Db,
    trash: TrashWiring,
}

async fn wiring_on(
    db: &Db,
    files: &std::path::Path,
    events: &broadcast::Sender<ServerEvent>,
    with_trash: bool,
) -> (
    ItemsService,
    AttachmentsService,
    AuditLogService,
    TrashWiring,
) {
    let items = ItemsService::new(db.clone()).with_events(events.clone());
    let items = if with_trash {
        items.with_trash()
    } else {
        items
    };
    let attachments = AttachmentsService::new(db.clone(), files.to_path_buf());
    let audit = AuditLogService::new(db.clone());
    let trash = TrashWiring::new(TrashParts {
        items: items.clone(),
        resources: AppResources::new(db, events),
        attachments: attachments.clone(),
        // [scaffold:comments] begin
        comments: crate::comment_wiring::CommentsService::new(db.clone()),
        // [scaffold:comments] end
        audit: audit.clone(),
        events: events.clone(),
        origin: "rest",
    });
    (items, attachments, audit, trash)
}

async fn bench() -> Bench {
    bench_with(true).await
}

async fn bench_with(with_trash: bool) -> Bench {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("admin-template.sqlite3");
    let files = dir.path().join("attachments");
    let db = crate::db::init_db(&db_path).await.expect("init_db");
    let (events, _rx) = broadcast::channel(64);
    let (items, attachments, audit, trash) = wiring_on(&db, &files, &events, with_trash).await;
    Bench {
        _dir: dir,
        db_path,
        files,
        db,
        items,
        attachments,
        audit,
        events,
        trash,
    }
}

impl Bench {
    async fn second_process(&self) -> Process {
        let db = Db::connect_sqlite(&self.db_path).await.expect("connect");
        let (events, _rx) = broadcast::channel(64);
        let (_, _, _, trash) = wiring_on(&db, &self.files, &events, true).await;
        Process { db, trash }
    }

    async fn item(&self, name: &str) -> i64 {
        self.items
            .create(ItemInput {
                name: name.to_string(),
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .expect("create an item")
            .id
    }

    /// Delete to the trash; the trash id.
    async fn trashed(&self, item: i64) -> i64 {
        self.items
            .delete_as(item, None, Some("eve"))
            .await
            .expect("delete to the trash")
            .trash_id
            .expect("a trash id")
    }

    /// An item with `files` attachments, deleted to the trash:
    /// `(item id, trash id, attachment ids)`.
    async fn trashed_with_files(&self, name: &str, files: usize) -> (i64, i64, Vec<i64>) {
        let item = self.item(name).await;
        let mut ids = Vec::new();
        for n in 0..files {
            ids.push(self.attach(item, format!("{name} {n}").as_bytes()).await);
        }
        (item, self.trashed(item).await, ids)
    }

    /// Straight through the service: what an upload leaves when its process
    /// stops before the wiring's second look at the parent.
    async fn attach(&self, item: i64, bytes: &[u8]) -> i64 {
        self.attachments
            .upload(file_for(item, bytes))
            .await
            .expect("upload")
            .id
    }

    fn body(&self, attachment: i64) -> PathBuf {
        self.files.join(attachment.to_string())
    }

    /// Make the body of `attachment` impossible to remove with
    /// `remove_file` (a directory that is not empty), on every OS.
    fn block(&self, attachment: i64) {
        let body = self.body(attachment);
        std::fs::remove_file(&body).expect("remove the body");
        std::fs::create_dir(&body).expect("a directory in its place");
        std::fs::write(body.join("keep"), b"x").expect("a file inside");
    }

    fn unblock(&self, attachment: i64) {
        std::fs::remove_dir_all(self.body(attachment)).expect("remove the directory");
    }

    async fn attachment_rows(&self, item: i64) -> Vec<i64> {
        let mut ids: Vec<i64> = self
            .attachments
            .list_for_record("items", &item.to_string())
            .await
            .expect("rows of the record")
            .into_iter()
            .map(|meta| meta.id)
            .collect();
        ids.sort_unstable();
        ids
    }

    /// `(title, snapshot, deleted_by, marked)` of a trash row, `None` once it
    /// is deleted.
    async fn trash_row(&self, trash_id: i64) -> Option<(String, String, Option<String>, bool)> {
        sqlx::query_as::<_, (String, String, Option<String>, Option<String>)>(
            "SELECT title, snapshot, deleted_by, purging_at FROM trash WHERE id = ?",
        )
        .bind(trash_id)
        .fetch_optional(self.db.as_sqlite().unwrap())
        .await
        .unwrap()
        .map(|(title, snapshot, deleted_by, purging_at)| {
            (title, snapshot, deleted_by, purging_at.is_some())
        })
    }

    /// Move a trash row's `deleted_at` `seconds` before `now`.
    async fn deleted_before(&self, trash_id: i64, now: SystemTime, seconds: u64) {
        let at =
            banto_core::datetime::iso8601_utc_from_system_time(now - Duration::from_secs(seconds));
        sqlx::query("UPDATE trash SET deleted_at = ? WHERE id = ?")
            .bind(at)
            .bind(trash_id)
            .execute(self.db.as_sqlite().unwrap())
            .await
            .unwrap();
    }

    async fn listed_ids(&self) -> Vec<i64> {
        let mut ids: Vec<i64> = TrashService::new(self.db.clone())
            .list(ListParams::default())
            .await
            .unwrap()
            .rows
            .into_iter()
            .map(|row| row.id)
            .collect();
        ids.sort_unstable();
        ids
    }

    async fn purge_entries(&self) -> Vec<AuditLogEntry> {
        let mut rows: Vec<AuditLogEntry> = self
            .audit
            .list(ListParams::default())
            .await
            .unwrap()
            .rows
            .into_iter()
            .filter(|row| row.action == "purge")
            .collect();
        rows.sort_by_key(|row| row.id);
        rows
    }
}

fn file_for(item: i64, bytes: &[u8]) -> NewAttachment {
    NewAttachment {
        resource: "items".to_string(),
        resource_id: item.to_string(),
        file_name: "a.bin".to_string(),
        created_by: None,
        bytes: bytes.to_vec(),
    }
}

fn detail(entry: &AuditLogEntry) -> serde_json::Value {
    serde_json::from_str(entry.detail.as_deref().expect("a detail")).expect("JSON")
}

fn changed(rx: &mut broadcast::Receiver<ServerEvent>) -> Vec<String> {
    let mut resources = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let ServerEvent::ResourceChanged { resource } = event {
            resources.push(resource);
        }
    }
    resources
}

/// The answer comes from how the services were built, not from a list:
/// `items` when it was built with the trash, then the resources
/// `pnpm banto add resource` added with `"trash": true`
/// (`AppResources::trash_users`).
#[tokio::test]
async fn the_resources_are_those_built_with_the_trash() {
    let b = bench().await;
    let added: Vec<&str> = AppResources::new(&b.db, &b.events)
        .trash_users()
        .into_iter()
        .filter_map(|(name, uses)| uses.then_some(name))
        .collect();
    let with_items: Vec<&str> = ["items"].into_iter().chain(added.clone()).collect();
    assert_eq!(b.trash.resources().resources, with_items);
    assert_eq!(bench_with(false).await.trash.resources().resources, added);
    assert_eq!(
        serde_json::to_value(b.trash.resources()).unwrap(),
        json!({ "resources": with_items })
    );
}

/// The list never carries a copy, searches the name only, narrows by
/// resource, and says when a row may be removed.
#[tokio::test]
async fn the_list_has_no_copy_and_says_when_a_row_may_go() {
    let b = bench().await;
    let item = b.item("Secret-name widget").await;
    let trash_id = b.trashed(item).await;
    // Another resource's row, with a value only its copy holds.
    let mut tx = b.db.as_sqlite().unwrap().begin().await.unwrap();
    let other = trash::put_on_sqlite(
        &mut tx,
        "widgets",
        Some("eve"),
        &[TrashEntry {
            resource_id: "w-1".to_string(),
            title: "Gear".to_string(),
            snapshot: json!({ "note": "only-in-the-copy" }),
        }],
    )
    .await
    .unwrap()[0];
    tx.commit().await.unwrap();

    let all = b.trash.list(ListParams::default()).await.unwrap();
    let wire = serde_json::to_string(&all).unwrap();
    assert!(!wire.contains("snapshot"), "{wire}");
    assert!(!wire.contains("only-in-the-copy"), "{wire}");
    let row = all.rows.iter().find(|row| row.id == trash_id).unwrap();
    assert_eq!(
        serde_json::to_value(row).unwrap(),
        json!({
            "id": trash_id,
            "resource": "items",
            "resourceId": item.to_string(),
            "title": "Secret-name widget",
            "deletedAt": row.deleted_at,
            "deletedBy": "eve",
            "purgeAfter": row.purge_after,
        })
    );
    // `deletedAt` + 30 days, to the second.
    let parse = |text: &str| {
        banto_core::datetime::system_time_from_iso_datetime(
            &text.trim_end_matches('Z').replace('T', " "),
        )
        .unwrap()
    };
    assert_eq!(
        parse(row.purge_after.as_deref().unwrap()),
        after(parse(&row.deleted_at), 30 * DAY)
    );

    let search = |text: &str| ListParams {
        search: Some(text.to_string()),
        ..ListParams::default()
    };
    let found = b.trash.list(search("secret-name")).await.unwrap();
    assert_eq!(found.total_count, 1);
    assert_eq!(found.rows[0].id, trash_id);
    // Not in any name: the copy is not searched.
    let none = b.trash.list(search("only-in-the-copy")).await.unwrap();
    assert_eq!(none.total_count, 0);

    let widgets = b
        .trash
        .list(ListParams {
            filters: vec![FilterState {
                field: "resource".to_string(),
                op: FilterOp::Eq,
                value: json!("widgets"),
            }],
            ..ListParams::default()
        })
        .await
        .unwrap();
    assert_eq!(widgets.total_count, 1);
    assert_eq!(widgets.rows[0].id, other);
}

/// The same input checks as a restore, and all or nothing.
#[tokio::test]
async fn a_refused_purge_removes_nothing() {
    let b = bench().await;
    let (item, trash_id, files) = b.trashed_with_files("Stays", 1).await;
    let bad = |result: Result<_, BantoError>| match result {
        Err(BantoError::BadRequest(message)) => message,
        other => panic!("expected BadRequest, got {other:?}"),
    };
    assert_eq!(bad(b.trash.purge(&[]).await), "完全に消す対象がありません");
    assert_eq!(
        bad(b.trash.purge(&[trash_id, trash_id]).await),
        format!("同じ id が2回指定されています: {trash_id}")
    );
    let too_many: Vec<i64> = (1..=MAX_PURGE_ROWS as i64 + 1).collect();
    assert_eq!(
        bad(b.trash.purge(&too_many).await),
        "一度に完全に消せるのは1000件までです"
    );
    // One id that is there and one that is not: neither is marked.
    match b.trash.purge(&[trash_id, trash_id + 1000]).await {
        Err(BantoError::NotFound { resource, id }) => {
            assert_eq!(resource, "trash");
            assert_eq!(id, (trash_id + 1000).to_string());
        }
        other => panic!("expected NotFound, got {other:?}"),
    }
    assert_eq!(b.listed_ids().await, [trash_id]);
    assert_eq!(b.attachment_rows(item).await, files);
    assert!(b.body(files[0]).exists());
    assert!(b.purge_entries().await.is_empty());
    // Still restorable.
    assert_eq!(b.items.restore(&[trash_id]).await.unwrap()[0].id, item);
}

/// Purge: the row cannot be restored and is not listed, the attachments
/// (files and rows) are gone, the marked row holds nothing of the record and
/// stays for exactly 24 hours. The clean-ups in between write no audit row.
#[tokio::test]
async fn a_purge_removes_the_attachments_and_the_row_goes_after_24_hours() {
    let b = bench().await;
    let mut rx = b.events.subscribe();
    let (item, trash_id, files) = b.trashed_with_files("Gone for good", 2).await;
    let (kept_item, kept_trash, kept_files) = b.trashed_with_files("Kept", 1).await;
    changed(&mut rx);
    // The attachments are a day old by then.
    let t0 = after(SystemTime::now(), 25 * HOUR);

    let purged = b.trash.purge_at(&[trash_id], t0).await.unwrap();
    assert_eq!(
        purged.result,
        PurgeResult {
            purged: 1,
            attachments_pending: 0
        }
    );
    assert_eq!(
        serde_json::to_value(purged.result).unwrap(),
        json!({ "purged": 1, "attachmentsPending": 0 })
    );
    assert_eq!(purged.audit_entity(), "items");
    assert_eq!(purged.audit_entity_id(), Some(item.to_string().as_str()));
    assert_eq!(
        purged.audit_detail(),
        json!({ "count": 1, "ids": [item], "attachmentsRemoved": 2 })
    );
    assert_eq!(changed(&mut rx), ["items", "trash"]);

    assert!(b.attachment_rows(item).await.is_empty());
    for id in &files {
        assert!(!b.body(*id).exists(), "body of {id}");
    }
    assert_eq!(b.listed_ids().await, [kept_trash]);
    assert_eq!(
        b.trash_row(trash_id).await,
        Some((String::new(), String::new(), None, true))
    );
    match b.items.restore(&[trash_id]).await {
        Err(BantoError::NotFound { resource, .. }) => assert_eq!(resource, "trash"),
        other => panic!("expected NotFound, got {other:?}"),
    }
    match b.trash.purge_at(&[trash_id], t0).await {
        Err(BantoError::NotFound { resource, .. }) => assert_eq!(resource, "trash"),
        other => panic!("expected NotFound, got {other:?}"),
    }

    // One second short of 24 hours: the row stays. At 24 hours it goes.
    let early = b.trash.cleanup(after(t0, DAY - 1)).await;
    assert_eq!(early, CleanupReport::default());
    assert!(b.trash_row(trash_id).await.is_some());
    let done = b.trash.cleanup(after(t0, DAY)).await;
    assert_eq!(
        done,
        CleanupReport {
            finished: 1,
            ..CleanupReport::default()
        }
    );
    assert!(b.trash_row(trash_id).await.is_none());

    // The other record was not touched, and no clean-up wrote an audit row
    // (the request's own row is the route's to write).
    assert_eq!(b.attachment_rows(kept_item).await, kept_files);
    assert!(b.body(kept_files[0]).exists());
    assert!(b.purge_entries().await.is_empty());
    assert_eq!(
        b.items.restore(&[kept_trash]).await.unwrap()[0].id,
        kept_item
    );
}

/// An attachment younger than 24 hours loses its file at once and its row
/// later; the answer says so, and the later removal is audited once.
#[tokio::test]
async fn a_young_attachment_is_pending_until_the_cleanup_takes_its_row() {
    let b = bench().await;
    let (item, trash_id, files) = b.trashed_with_files("Young", 1).await;
    let t0 = SystemTime::now();

    let purged = b.trash.purge_at(&[trash_id], t0).await.unwrap();
    assert_eq!(
        purged.result,
        PurgeResult {
            purged: 0,
            attachments_pending: 1
        }
    );
    assert_eq!(
        purged.audit_detail(),
        json!({ "count": 1, "ids": [item], "attachmentsRemoved": 0, "attachmentsPending": 1 })
    );
    assert!(!b.body(files[0]).exists());
    assert_eq!(b.attachment_rows(item).await, files);
    assert!(b.listed_ids().await.is_empty());

    // A clean-up while it is still young removes nothing new: no audit row.
    let waiting = b.trash.cleanup(after(t0, HOUR)).await;
    assert_eq!(
        waiting,
        CleanupReport {
            attachments_pending: 1,
            ..CleanupReport::default()
        }
    );
    assert!(b.purge_entries().await.is_empty());

    let done = b.trash.cleanup(after(t0, DAY + 60)).await;
    assert_eq!(
        done,
        CleanupReport {
            attachments_removed: 1,
            finished: 1,
            ..CleanupReport::default()
        }
    );
    assert!(b.attachment_rows(item).await.is_empty());
    assert!(b.trash_row(trash_id).await.is_none());
    let entries = b.purge_entries().await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].actor_username, None);
    assert_eq!(entries[0].resource, "trash");
    assert_eq!(entries[0].entity_id, None);
    assert_eq!(
        detail(&entries[0]),
        json!({ "count": 0, "ids": [], "attachmentsRemoved": 1 })
    );
    // Nothing is left to do, and nothing more is written.
    assert_eq!(
        b.trash.cleanup(after(t0, 3 * DAY)).await,
        CleanupReport::default()
    );
    assert_eq!(b.purge_entries().await.len(), 1);
}

/// A file that cannot be removed: the purge still succeeds and says what is
/// left, the record cannot come back, the row is kept past 24 hours, and the
/// clean-up after the cause is gone finishes the job.
#[tokio::test]
async fn a_file_that_cannot_be_removed_is_left_to_a_later_cleanup() {
    let b = bench().await;
    let (item, trash_id, files) = b.trashed_with_files("Stuck", 2).await;
    b.block(files[0]);
    let t0 = after(SystemTime::now(), 25 * HOUR);

    let purged = b.trash.purge_at(&[trash_id], t0).await.unwrap();
    assert_eq!(
        purged.result,
        PurgeResult {
            purged: 0,
            attachments_pending: 1
        }
    );
    assert_eq!(
        purged.audit_detail(),
        json!({ "count": 1, "ids": [item], "attachmentsRemoved": 1, "attachmentsPending": 1 })
    );
    assert_eq!(b.attachment_rows(item).await, [files[0]]);
    assert!(b.listed_ids().await.is_empty());
    assert!(matches!(
        b.items.restore(&[trash_id]).await,
        Err(BantoError::NotFound { .. })
    ));

    // Still stuck two days later: the marked row is what keeps the record
    // findable, so it is not deleted, and nothing is audited again.
    let stuck = b.trash.cleanup(after(t0, 2 * DAY)).await;
    assert_eq!(
        stuck,
        CleanupReport {
            attachments_pending: 1,
            ..CleanupReport::default()
        }
    );
    assert!(b.trash_row(trash_id).await.is_some());
    assert!(b.purge_entries().await.is_empty());

    b.unblock(files[0]);
    let done = b.trash.cleanup(after(t0, 2 * DAY + 1)).await;
    assert_eq!(
        done,
        CleanupReport {
            attachments_removed: 1,
            finished: 1,
            ..CleanupReport::default()
        }
    );
    assert!(b.attachment_rows(item).await.is_empty());
    assert!(b.trash_row(trash_id).await.is_none());
    assert_eq!(b.purge_entries().await.len(), 1);
}

/// An attachment whose file is already gone (an upload's cancellation that
/// removed the file and then failed to delete the row): restoring the parent
/// shows it, `check-attachments` reports the missing body, and a purge counts
/// it as removed.
#[tokio::test]
async fn an_attachment_without_its_file_is_visible_after_a_restore_and_purged_like_any() {
    let b = bench().await;
    let (item, trash_id, files) = b.trashed_with_files("No file", 1).await;
    std::fs::remove_file(b.body(files[0])).unwrap();

    b.items.restore(&[trash_id]).await.unwrap();
    let parents = AttachmentParents::new(b.items.clone(), AppResources::new(&b.db, &b.events));
    let permissions = SessionPermissions::none();
    let caller = AttachmentCaller {
        username: "eve",
        role: Role::Editor,
        permissions: &permissions,
    };
    let listed = list_attachments(
        &b.attachments,
        &parents,
        &caller,
        "items",
        &item.to_string(),
    )
    .await
    .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, files[0]);
    let check = crate::attachment_check::check_attachments(b.db_path.to_str().unwrap(), None)
        .await
        .unwrap();
    assert_eq!(check.files.missing_bodies.len(), 1, "{}", check.report());
    assert!(check.missing_parents.is_empty(), "{}", check.report());
    assert!(check.has_differences());

    let trash_id = b.trashed(item).await;
    let purged = b
        .trash
        .purge_at(&[trash_id], after(SystemTime::now(), 25 * HOUR))
        .await
        .unwrap();
    assert_eq!(
        purged.result,
        PurgeResult {
            purged: 1,
            attachments_pending: 0
        }
    );
    assert_eq!(purged.audit_detail()["attachmentsRemoved"], 1);
    assert!(b.attachment_rows(item).await.is_empty());
}

/// An upload that stopped anywhere after its row was written - the row alone,
/// the file written, the cancellation's file removal failed - leaves a row
/// under a purged parent. The clean-ups remove it: the file at once, the row
/// when it is a day old, and only then the marked row.
#[tokio::test]
async fn what_a_stopped_upload_leaves_is_removed_by_the_cleanups() {
    let b = bench().await;
    let item = b.item("Purged under an upload").await;
    let trash_id = b.trashed(item).await;
    let t0 = SystemTime::now();
    let purged = b.trash.purge_at(&[trash_id], t0).await.unwrap();
    assert_eq!(purged.result.purged, 1);

    // The uploads had passed their first check before the delete, and their
    // processes stopped before the second one.
    let row_only = b.attach(item, b"row only").await;
    std::fs::remove_file(b.body(row_only)).unwrap();
    let with_file = b.attach(item, b"with file").await;
    let stuck = b.attach(item, b"cancellation failed").await;
    b.block(stuck);

    // Before 24 hours: the files go (where they can), the rows stay, and so
    // does the marked row - it is what lets this clean-up find them.
    let first = b.trash.cleanup(after(t0, HOUR)).await;
    assert_eq!(
        first,
        CleanupReport {
            attachments_pending: 1,
            ..CleanupReport::default()
        }
    );
    assert!(!b.body(with_file).exists());
    assert_eq!(b.attachment_rows(item).await, [row_only, with_file, stuck]);

    // Just short of a day: the rows are still too young to go, and the
    // marked row stays with them. (The edges to the second are tested where
    // they are decided: `banto-attachments` and the purge test above.)
    let short_of_a_day = b.trash.cleanup(after(t0, DAY - 60)).await;
    assert_eq!(short_of_a_day.finished, 0);
    assert_eq!(short_of_a_day.attachments_removed, 0);
    assert!(b.trash_row(trash_id).await.is_some());

    // Old enough now; the stuck one keeps the marked row.
    let later = b.trash.cleanup(after(t0, DAY + HOUR)).await;
    assert_eq!(
        later,
        CleanupReport {
            attachments_removed: 2,
            attachments_pending: 1,
            ..CleanupReport::default()
        }
    );
    assert_eq!(b.attachment_rows(item).await, [stuck]);
    assert!(b.trash_row(trash_id).await.is_some());

    b.unblock(stuck);
    let done = b.trash.cleanup(after(t0, DAY + 2 * HOUR)).await;
    assert_eq!(
        done,
        CleanupReport {
            attachments_removed: 1,
            finished: 1,
            ..CleanupReport::default()
        }
    );
    assert!(b.attachment_rows(item).await.is_empty());
    assert!(b.trash_row(trash_id).await.is_none());
    for id in [row_only, with_file, stuck] {
        assert!(!b.body(id).exists(), "body of {id}");
    }
    // Two runs removed attachments: two rows, none repeated after that.
    assert_eq!(b.purge_entries().await.len(), 2);
    b.trash.cleanup(after(t0, 5 * DAY)).await;
    assert_eq!(b.purge_entries().await.len(), 2);
}

/// An upload that passed its first check, then the parent is deleted AND
/// purged, then the upload goes on: 404, and neither a row nor a file stays.
#[tokio::test]
async fn an_upload_overtaken_by_a_purge_leaves_nothing() {
    let b = bench().await;
    let item = b.item("Overtaken").await;
    let parents = AttachmentParents::new(b.items.clone(), AppResources::new(&b.db, &b.events));
    let stored = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let interrupt: BeforeUploadRecheck = {
        let items = b.items.clone();
        let trash = b.trash.clone();
        let stored = stored.clone();
        std::sync::Arc::new(move |meta| {
            let (items, trash, stored) = (items.clone(), trash.clone(), stored.clone());
            Box::pin(async move {
                stored.lock().unwrap().push(meta.id);
                let trash_id = items
                    .delete_as(item, None, Some("eve"))
                    .await
                    .unwrap()
                    .trash_id
                    .unwrap();
                let purged = trash.purge(&[trash_id]).await.unwrap();
                // The attachment was committed before the purge counted: it
                // is young, so its file went and its row is pending.
                assert_eq!(purged.result.attachments_pending, 1);
            })
        })
    };
    let result = with_before_upload_recheck_for_tests(
        interrupt,
        upload_attachment(&b.attachments, &parents, file_for(item, b"late")),
    )
    .await;
    assert_eq!(
        format!("{:?}", result.unwrap_err()),
        format!(
            "{:?}",
            attachment_parent_not_found("items", &item.to_string())
        )
    );
    let stored = stored.lock().unwrap().clone();
    assert_eq!(stored.len(), 1);
    assert!(b.attachment_rows(item).await.is_empty());
    assert!(!b.body(stored[0]).exists());
}

/// The clean-up marks the rows past 30 days and no other, audits them once
/// (no actor) however often it runs, and deletes them 24 hours later.
#[tokio::test]
async fn the_cleanup_removes_expired_rows_only_and_audits_them_once() {
    let b = bench().await;
    let mut rx = b.events.subscribe();
    let (old_item, old_trash, old_files) = b.trashed_with_files("Expired", 1).await;
    let (edge_item, edge_trash, _) = b.trashed_with_files("Exactly 30 days", 1).await;
    let (new_item, new_trash, new_files) = b.trashed_with_files("Fresh", 1).await;
    let now = after(SystemTime::now(), 25 * HOUR);
    b.deleted_before(old_trash, now, 30 * DAY + 1).await;
    b.deleted_before(edge_trash, now, 30 * DAY).await;
    changed(&mut rx);

    let first = b.trash.cleanup(now).await;
    assert_eq!(
        first,
        CleanupReport {
            expired: 1,
            attachments_removed: 1,
            ..CleanupReport::default()
        }
    );
    assert_eq!(changed(&mut rx), ["items", "trash"]);
    assert_eq!(b.listed_ids().await, [edge_trash, new_trash]);
    assert!(b.attachment_rows(old_item).await.is_empty());
    assert!(!b.body(old_files[0]).exists());
    assert_eq!(
        b.trash_row(old_trash).await,
        Some((String::new(), String::new(), None, true))
    );
    assert_eq!(b.attachment_rows(new_item).await, new_files);
    assert!(b.body(new_files[0]).exists());

    let entries = b.purge_entries().await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let entry = &entries[0];
    assert_eq!(entry.actor_username, None);
    assert_eq!(entry.actor_id, None);
    assert_eq!(entry.origin, "rest");
    assert_eq!(entry.result, "ok");
    assert_eq!(entry.resource, "items");
    assert_eq!(
        entry.entity_id.as_deref(),
        Some(old_item.to_string().as_str())
    );
    assert_eq!(
        detail(entry),
        json!({ "count": 1, "ids": [old_item], "attachmentsRemoved": 1 })
    );
    let text = entry.detail.as_deref().unwrap();
    assert!(!text.contains("Expired"), "{text}");

    // The same moment again: the marked row comes back from
    // `pending_purges`, and nothing new is written or announced.
    assert_eq!(b.trash.cleanup(now).await, CleanupReport::default());
    assert_eq!(b.purge_entries().await.len(), 1);
    assert!(changed(&mut rx).is_empty());

    // One second later the row deleted exactly 30 days before `now` is past
    // the period: it goes, in an entry of its own.
    let edge = b.trash.cleanup(after(now, 1)).await;
    assert_eq!(edge.expired, 1);
    let entries = b.purge_entries().await;
    assert_eq!(entries.len(), 2, "{entries:?}");
    assert_eq!(detail(&entries[1])["ids"], json!([edge_item]));
    changed(&mut rx);

    // Both marked rows come back at every clean-up for 24 hours: no entry,
    // no event.
    for seconds in [HOUR, DAY - 1] {
        let again = b.trash.cleanup(after(now, seconds)).await;
        assert_eq!(again, CleanupReport::default(), "after {seconds}s");
    }
    assert!(b.trash_row(old_trash).await.is_some());
    assert_eq!(b.purge_entries().await.len(), 2);
    assert!(changed(&mut rx).is_empty());

    // 24 hours after each was marked, to the second, its row is deleted.
    assert_eq!(b.trash.cleanup(after(now, DAY)).await.finished, 1);
    assert!(b.trash_row(old_trash).await.is_none());
    assert!(b.trash_row(edge_trash).await.is_some());
    assert_eq!(b.trash.cleanup(after(now, DAY + 1)).await.finished, 1);
    assert!(b.trash_row(edge_trash).await.is_none());
    // The fresh one is still there and can be restored.
    assert_eq!(b.purge_entries().await.len(), 2);
    assert_eq!(b.listed_ids().await, [new_trash]);
    assert_eq!(b.items.restore(&[new_trash]).await.unwrap()[0].id, new_item);
}

/// Reading the list runs the clean-up first, so an expired row is not
/// offered.
#[tokio::test]
async fn the_list_runs_the_cleanup_first() {
    let b = bench().await;
    let (_, expired, _) = b.trashed_with_files("Expired", 0).await;
    let (_, fresh, _) = b.trashed_with_files("Fresh", 0).await;
    b.deleted_before(expired, SystemTime::now(), 31 * DAY).await;
    let page = b.trash.list(ListParams::default()).await.unwrap();
    let ids: Vec<i64> = page.rows.iter().map(|row| row.id).collect();
    assert_eq!(ids, [fresh]);
    assert_eq!(b.purge_entries().await.len(), 1);
}

/// Two servers on one database clean up at the same moment: neither fails,
/// each expired row is marked - and audited - by exactly one of them, and
/// every attachment is counted once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_cleanups_at_once_do_the_work_once() {
    let b = bench().await;
    let other = b.second_process().await;
    let now = after(SystemTime::now(), 25 * HOUR);
    let mut expected = Vec::new();
    for n in 0..12 {
        let (item, trash_id, _) = b.trashed_with_files(&format!("Expired {n}"), 1).await;
        b.deleted_before(trash_id, now, 31 * DAY).await;
        expected.push(item);
    }
    let (fresh_item, fresh_trash, fresh_files) = b.trashed_with_files("Fresh", 1).await;

    let (first, second) = tokio::join!(
        tokio::spawn({
            let trash = b.trash.clone();
            async move { trash.cleanup(now).await }
        }),
        tokio::spawn({
            let trash = other.trash.clone();
            async move { trash.cleanup(now).await }
        }),
    );
    let (first, second) = (first.unwrap(), second.unwrap());
    assert!(!first.failed && !second.failed, "{first:?} {second:?}");
    assert_eq!(first.expired + second.expired, expected.len());
    assert_eq!(first.attachments_removed + second.attachments_removed, 12);

    let mut audited: Vec<i64> = Vec::new();
    let mut removed = 0;
    for entry in b.purge_entries().await {
        let detail = detail(&entry);
        removed += detail["attachmentsRemoved"].as_u64().unwrap();
        audited.extend(
            detail["ids"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_i64().unwrap()),
        );
    }
    audited.sort_unstable();
    assert_eq!(audited, expected);
    assert_eq!(removed, 12);
    for item in &expected {
        assert!(b.attachment_rows(*item).await.is_empty());
    }
    assert_eq!(b.listed_ids().await, [fresh_trash]);
    assert_eq!(b.attachment_rows(fresh_item).await, fresh_files);
    let entries_before = b.purge_entries().await.len();

    // And again, both at once, a day later: the rows are deleted once.
    let later = after(now, DAY);
    let (first, second) = tokio::join!(
        tokio::spawn({
            let trash = b.trash.clone();
            async move { trash.cleanup(later).await }
        }),
        tokio::spawn({
            let trash = other.trash.clone();
            async move { trash.cleanup(later).await }
        }),
    );
    let (first, second) = (first.unwrap(), second.unwrap());
    assert!(!first.failed && !second.failed, "{first:?} {second:?}");
    assert_eq!(first.finished + second.finished, 12);
    // Deleting the rows is nothing new to the audit log.
    assert_eq!(b.purge_entries().await.len(), entries_before);
    other.db.as_sqlite().unwrap().close().await;
}

/// A purge and a clean-up of two processes on the same rows: the request
/// succeeds once, and what it marked is in no clean-up's `ids`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_purge_and_a_cleanup_at_once_do_not_trip_over_each_other() {
    let b = bench().await;
    let other = b.second_process().await;
    let now = after(SystemTime::now(), 25 * HOUR);
    let mut trash_ids = Vec::new();
    for n in 0..8 {
        let (_, trash_id, _) = b.trashed_with_files(&format!("Row {n}"), 1).await;
        trash_ids.push(trash_id);
    }
    let (purged, cleaned) = tokio::join!(
        tokio::spawn({
            let trash = b.trash.clone();
            let ids = trash_ids.clone();
            async move { trash.purge_at(&ids, now).await }
        }),
        tokio::spawn({
            let trash = other.trash.clone();
            async move { trash.cleanup(now).await }
        }),
    );
    let purged = purged.unwrap().expect("the purge");
    let cleaned = cleaned.unwrap();
    assert!(!cleaned.failed, "{cleaned:?}");
    assert_eq!(cleaned.expired, 0);
    assert_eq!(
        purged.result.purged + purged.result.attachments_pending,
        trash_ids.len()
    );
    // Whoever got to an attachment first counted it; together, all 8.
    let by_request = purged.audit_detail()["attachmentsRemoved"]
        .as_u64()
        .unwrap();
    assert_eq!(by_request + cleaned.attachments_removed, 8);
    assert!(b.listed_ids().await.is_empty());
    other.db.as_sqlite().unwrap().close().await;
}

/// The clean-up that follows a row going into the trash runs at most once an
/// hour per process, and a clock set back does not stop it for good.
#[tokio::test]
async fn the_cleanup_after_a_delete_runs_at_most_once_an_hour() {
    let b = bench().await;
    let t0 = SystemTime::now();
    let interval = CLEANUP_INTERVAL.as_secs();
    assert!(b.trash.cleanup_if_due(t0).await.is_some());
    assert!(b.trash.cleanup_if_due(after(t0, 1)).await.is_none());
    assert!(b
        .trash
        .cleanup_if_due(after(t0, interval - 1))
        .await
        .is_none());
    assert!(b.trash.cleanup_if_due(after(t0, interval)).await.is_some());
    // Reading the list (or the startup) counts as the last clean-up too.
    b.trash.cleanup(after(t0, 3 * interval)).await;
    assert!(b
        .trash
        .cleanup_if_due(after(t0, 3 * interval + 1))
        .await
        .is_none());
    assert!(b.trash.cleanup_if_due(t0).await.is_some());
}

/// `run`: one clean-up at startup, and a delete neither waits for one nor
/// starts a second one within the hour.
#[tokio::test]
async fn run_cleans_up_at_startup_and_then_follows_the_trash_events() {
    let b = bench().await;
    let (_, expired, _) = b.trashed_with_files("Expired", 0).await;
    b.deleted_before(expired, SystemTime::now(), 31 * DAY).await;
    let task = tokio::spawn(b.trash.clone().run(b.events.subscribe()));
    for _ in 0..200 {
        if b.purge_entries().await.len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(b.purge_entries().await.len(), 1);
    assert!(b.listed_ids().await.is_empty());

    // A delete now sends the `trash` event; the startup's clean-up was less
    // than an hour ago, so the row that expired meanwhile stays.
    let (_, second, _) = b.trashed_with_files("Expired later", 0).await;
    b.deleted_before(second, SystemTime::now(), 31 * DAY).await;
    let (_, fresh, _) = b.trashed_with_files("Fresh", 0).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(b.listed_ids().await, [second, fresh]);
    assert_eq!(b.purge_entries().await.len(), 1);
    task.abort();
}

/// Attachments alone keep `run` going: a file that could not be removed goes
/// once it can be, without a further event - and then `run` sleeps.
#[tokio::test]
async fn run_comes_back_for_attachments_that_are_left() {
    let b = bench().await;
    let (item, trash_id, files) = b.trashed_with_files("Blocked", 1).await;
    // Old enough for its row to go with the file.
    let old = SystemTime::now() - Duration::from_secs(2 * DAY);
    sqlx::query("UPDATE attachments SET created_at = ? WHERE id = ?")
        .bind(banto_core::datetime::iso8601_utc_from_system_time(old))
        .bind(files[0])
        .execute(b.db.as_sqlite().unwrap())
        .await
        .unwrap();
    b.block(files[0]);
    let purged = b.trash.purge_at(&[trash_id], SystemTime::now()).await;
    assert_eq!(purged.unwrap().result.attachments_pending, 1);

    // `run` begins after the purge: its event is not received.
    let interval = Duration::from_millis(300);
    let trash = b.trash.clone().with_cleanup_interval(interval);
    let task = tokio::spawn(trash.clone().run(b.events.subscribe()));
    for _ in 0..200 {
        if trash.cleanup_runs() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(trash.cleanup_runs() >= 2, "it is tried again");
    assert_eq!(b.attachment_rows(item).await, files);

    b.unblock(files[0]);
    for _ in 0..200 {
        if b.attachment_rows(item).await.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(b.attachment_rows(item).await.is_empty());
    tokio::time::sleep(Duration::from_millis(100)).await;
    let runs = trash.cleanup_runs();
    tokio::time::sleep(interval * 3).await;
    assert_eq!(trash.cleanup_runs(), runs, "nothing is left: no clean-up");
    task.abort();
}

/// A clean-up that cannot do its work says so and fails nobody: the request
/// that put a row in the trash has long been answered, and a purge whose
/// attachments cannot be looked at still succeeds, with the record pending.
#[tokio::test]
async fn a_failing_cleanup_is_reported_and_stops_nothing() {
    let b = bench().await;
    let (_, trash_id, _) = b.trashed_with_files("Attachments unreadable", 1).await;
    let pool = b.db.as_sqlite().unwrap();
    sqlx::query("ALTER TABLE attachments RENAME TO attachments_away")
        .execute(pool)
        .await
        .unwrap();
    let now = after(SystemTime::now(), 25 * HOUR);
    let purged = b.trash.purge_at(&[trash_id], now).await.unwrap();
    assert_eq!(
        purged.result,
        PurgeResult {
            purged: 0,
            attachments_pending: 1
        }
    );
    let report = b.trash.cleanup(after(now, 2 * DAY)).await;
    assert_eq!(report.attachments_pending, 1);
    assert_eq!(report.finished, 0);
    assert!(b.trash_row(trash_id).await.is_some());
    // The list still answers.
    assert!(b
        .trash
        .list(ListParams::default())
        .await
        .unwrap()
        .rows
        .is_empty());

    sqlx::query("ALTER TABLE attachments_away RENAME TO attachments")
        .execute(pool)
        .await
        .unwrap();
    let done = b.trash.cleanup(after(now, 2 * DAY + 1)).await;
    assert_eq!(done.attachments_removed, 1);
    assert_eq!(done.finished, 1);

    // No trash table at all: `failed`, no panic, no audit row.
    sqlx::query("ALTER TABLE trash RENAME TO trash_away")
        .execute(pool)
        .await
        .unwrap();
    let before = b.purge_entries().await.len();
    let broken = b.trash.cleanup(after(now, 3 * DAY)).await;
    assert!(broken.failed);
    assert_eq!(b.purge_entries().await.len(), before);
}

/// The second batch of expired rows cannot be marked: the first is marked for
/// good, so it is announced and audited - once, with its own count and ids -
/// and the rest is the next run's, audited there.
#[tokio::test]
async fn a_batch_that_fails_does_not_hide_the_batches_before_it() {
    let b = bench().await;
    let pool = b.db.as_sqlite().unwrap();
    let total = PURGE_BATCH + 3;
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?) \
         INSERT INTO trash (resource, resource_id, title, snapshot, deleted_at) \
         SELECT 'widgets', CAST(i AS TEXT), 'w', '{}', '2020-01-01T00:00:00Z' FROM n",
    )
    .bind(total)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE TRIGGER second_batch BEFORE UPDATE OF purging_at ON trash \
         WHEN (SELECT COUNT(*) FROM trash WHERE purging_at IS NOT NULL) >= {PURGE_BATCH} \
         BEGIN SELECT RAISE(ABORT, 'second batch'); END"
    )))
    .execute(pool)
    .await
    .unwrap();
    let mut events = b.events.subscribe();
    let now = SystemTime::now();

    let first = b.trash.cleanup(now).await;
    assert!(first.failed);
    assert_eq!(first.expired as i64, PURGE_BATCH);
    assert_eq!(changed(&mut events), ["widgets", "trash"]);
    let entries = b.purge_entries().await;
    assert_eq!(entries.len(), 1);
    assert_eq!(detail(&entries[0])["count"], PURGE_BATCH);
    assert_eq!(detail(&entries[0])["ids"][0], 1);

    // Still failing: nothing new is marked, and nothing is audited again.
    let stuck = b.trash.cleanup(after(now, 1)).await;
    assert!(stuck.failed);
    assert_eq!(stuck.expired, 0);
    assert_eq!(b.purge_entries().await.len(), 1);

    sqlx::query("DROP TRIGGER second_batch")
        .execute(pool)
        .await
        .unwrap();
    let rest = b.trash.cleanup(after(now, 2)).await;
    assert!(!rest.failed);
    assert_eq!(rest.expired, 3);
    let entries = b.purge_entries().await;
    assert_eq!(entries.len(), 2);
    assert_eq!(
        detail(&entries[1])["ids"],
        serde_json::json!([PURGE_BATCH + 1, PURGE_BATCH + 2, PURGE_BATCH + 3])
    );
    b.trash.cleanup(after(now, 3)).await;
    assert_eq!(b.purge_entries().await.len(), 2);
}

/// One attachment row cannot be deleted: the answer and the audit parts still
/// count the attachment that did go, and the record is pending.
#[tokio::test]
async fn a_purge_that_fails_halfway_still_counts_what_it_removed() {
    let b = bench().await;
    let (_, trash_id, files) = b.trashed_with_files("Halfway", 2).await;
    let pool = b.db.as_sqlite().unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE TRIGGER stuck BEFORE DELETE ON attachments WHEN OLD.id = {} \
         BEGIN SELECT RAISE(ABORT, 'stuck'); END",
        files[1]
    )))
    .execute(pool)
    .await
    .unwrap();
    let now = after(SystemTime::now(), 25 * HOUR);
    let purged = b.trash.purge_at(&[trash_id], now).await.unwrap();
    assert_eq!(
        purged.result,
        PurgeResult {
            purged: 0,
            attachments_pending: 1
        }
    );
    assert_eq!(purged.audit_detail()["attachmentsRemoved"], 1);
    assert_eq!(purged.audit_detail()["attachmentsPending"], 1);
}

/// Rows of two resources in one request: one entry under `trash`, each record
/// named with its resource. More than 100: the first 100 and a flag.
#[tokio::test]
async fn the_audit_entry_names_records_and_never_their_content() {
    let b = bench().await;
    let item = b.item("Named in no detail").await;
    let item_trash = b.trashed(item).await;
    let entries: Vec<TrashEntry> = (0..PURGE_AUDIT_IDS + 1)
        .map(|n| TrashEntry {
            resource_id: format!("w-{n:03}"),
            title: format!("Gear {n}"),
            snapshot: json!({ "note": "only-in-the-copy" }),
        })
        .collect();
    let mut tx = b.db.as_sqlite().unwrap().begin().await.unwrap();
    let widgets = trash::put_on_sqlite(&mut tx, "widgets", Some("eve"), &entries)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let mixed = b.trash.purge(&[item_trash, widgets[0]]).await.unwrap();
    assert_eq!(mixed.audit_entity(), "trash");
    assert_eq!(mixed.audit_entity_id(), None);
    assert_eq!(
        mixed.audit_detail(),
        json!({
            "count": 2,
            "attachmentsRemoved": 0,
            "records": [
                { "resource": "items", "id": item },
                { "resource": "widgets", "id": "w-000" },
            ],
        })
    );

    let many = b.trash.purge(&widgets[1..]).await.unwrap();
    assert_eq!(many.audit_entity(), "widgets");
    assert_eq!(many.audit_entity_id(), None);
    let detail = many.audit_detail();
    assert_eq!(detail["count"], PURGE_AUDIT_IDS);
    assert_eq!(detail["ids"].as_array().unwrap().len(), PURGE_AUDIT_IDS);
    assert_eq!(detail["ids"][0], "w-001");
    assert_eq!(detail["idsTruncated"], serde_json::Value::Null);

    let text = format!("{} {}", mixed.audit_detail(), detail);
    assert!(!text.contains("only-in-the-copy"), "{text}");
    assert!(!text.contains("Gear"), "{text}");
    assert!(!text.contains("Named in no detail"), "{text}");
}
