//! What happens to the comments when their parent goes (design §4.4): the
//! purge of a trash row, a delete without the trash, the strays, and
//! `TrashWiring::run` going again without an event. On the app's own SQLite
//! migration, in a file, so a second connection can stand for a second
//! request. The PostgreSQL arm is in `tests/pg_smoke.rs`; what the two paths
//! add is in `rest/tests/comments.rs` and `src-tauri`'s `tests/comments.rs`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use banto_storage::Db;
use serde_json::json;
use tokio::sync::broadcast;

use super::*;
use crate::audit::AuditLogService;
use crate::items::{BulkDeleteItem, BulkDeleteTarget, ItemInput};
use crate::trash_wiring::{PurgeResult, TrashParts, TrashWiring};

const DAY: u64 = 24 * 60 * 60;
/// Nothing of these may show up in an audit row, an event or an answer.
const TEXT: &str = "the text of a comment";
const WRITER: &str = "writer-name";
const WRITER_UID: &str = "writer-uid";

struct Bench {
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
    db: Db,
    items: ItemsService,
    comments: CommentsService,
    audit: AuditLogService,
    events: broadcast::Sender<ServerEvent>,
    trash: TrashWiring,
}

fn wiring(db: &Db, dir: &std::path::Path, events: &broadcast::Sender<ServerEvent>) -> TrashWiring {
    // Nothing reads it when the app has no attachments.
    let _ = dir;
    TrashWiring::new(TrashParts {
        items: ItemsService::new(db.clone()).with_events(events.clone()),
        resources: AppResources::new(db, events),
        // [scaffold:attachments] begin
        attachments: banto_attachments::AttachmentsService::new(
            db.clone(),
            dir.join("attachments"),
        ),
        // [scaffold:attachments] end
        comments: CommentsService::new(db.clone()),
        audit: AuditLogService::new(db.clone()),
        events: events.clone(),
        origin: "rest",
    })
}

/// `with_trash`: whether the items' deletes go to the trash.
async fn bench(with_trash: bool) -> Bench {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("admin-template.sqlite3");
    let db = crate::db::init_db(&path).await.expect("init_db");
    let (events, _rx) = broadcast::channel(64);
    let items = ItemsService::new(db.clone()).with_events(events.clone());
    let items = if with_trash {
        items.with_trash()
    } else {
        items
    };
    Bench {
        trash: wiring(&db, dir.path(), &events),
        comments: CommentsService::new(db.clone()),
        audit: AuditLogService::new(db.clone()),
        path,
        db,
        items,
        events,
        _dir: dir,
    }
}

impl Bench {
    fn pool(&self) -> &sqlx::SqlitePool {
        self.db.as_sqlite().unwrap()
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
            .expect("an item")
            .id
    }

    /// A comment straight into the table: the parent is not looked at.
    async fn comment(&self, resource: &str, resource_id: &str) -> i64 {
        self.comments
            .create(NewComment {
                resource: resource.to_string(),
                resource_id: resource_id.to_string(),
                body: TEXT.to_string(),
                author: CommentAuthor {
                    uid: Some(WRITER_UID.to_string()),
                    username: WRITER.to_string(),
                    name: WRITER.to_string(),
                },
            })
            .await
            .expect("a comment")
            .id
    }

    async fn comments_of(&self, resource: &str, resource_id: &str) -> usize {
        self.comments
            .list_for_record(resource, resource_id, None)
            .await
            .expect("a page")
            .rows
            .len()
    }

    async fn trashed(&self, item: i64) -> i64 {
        self.items
            .delete_as(item, None, None)
            .await
            .expect("delete")
            .trash_id
            .expect("a trash id")
    }

    async fn deleted_before(&self, trash_id: i64, now: SystemTime, seconds: u64) {
        let at =
            banto_core::datetime::iso8601_utc_from_system_time(now - Duration::from_secs(seconds));
        sqlx::query("UPDATE trash SET deleted_at = ? WHERE id = ?")
            .bind(at)
            .bind(trash_id)
            .execute(self.pool())
            .await
            .unwrap();
    }

    /// Makes every statement on the comments' table fail / work again.
    async fn break_comments(&self, broken: bool) {
        let sql = if broken {
            "ALTER TABLE record_comments RENAME TO record_comments_away"
        } else {
            "ALTER TABLE record_comments_away RENAME TO record_comments"
        };
        sqlx::query(sql).execute(self.pool()).await.unwrap();
    }

    /// Every audit `detail` written so far, as one text.
    async fn audit_text(&self) -> String {
        let rows = self
            .audit
            .list(banto_core::ListParams::default())
            .await
            .unwrap()
            .rows;
        rows.into_iter()
            .map(|row| format!("{} {:?}\n", row.action, row.detail))
            .collect()
    }

    async fn purge_details(&self) -> Vec<Value> {
        let mut rows = self
            .audit
            .list(banto_core::ListParams::default())
            .await
            .unwrap()
            .rows;
        rows.sort_by_key(|row| row.id);
        rows.into_iter()
            .filter(|row| row.action == "purge")
            .map(|row| serde_json::from_str(row.detail.as_deref().unwrap()).unwrap())
            .collect()
    }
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

fn says_nothing_of_a_comment(text: &str) {
    for secret in [TEXT, WRITER, WRITER_UID] {
        assert!(!text.contains(secret), "{secret} in: {text}");
    }
}

/// Polls until `done` answers `true`; panics after ten seconds.
async fn eventually<F, Fut>(what: &str, mut done: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for _ in 0..400 {
        if done().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never happened: {what}");
}

#[tokio::test]
async fn the_parents_table_and_the_existence_check_name_the_same_resources() {
    let b = bench(true).await;
    let parents = CommentParents::new(b.items.clone(), AppResources::new(&b.db, &b.events));
    for parent in COMMENT_PARENTS {
        let answer = validate_comment_parent(&parents, parent.resource, "1").await;
        assert!(
            !matches!(&answer, Err(BantoError::Storage(text)) if text.contains(MISSING_PARENT_CHECK)),
            "{} is in COMMENT_PARENTS, but validate_comment_parent has no check for it",
            parent.resource
        );
    }
    assert!(matches!(
        validate_comment_parent(&parents, "widgets", "1").await,
        Err(BantoError::BadRequest(_))
    ));
}

#[test]
fn the_stray_statement_is_one_delete_in_both_dialects() {
    let items = &COMMENT_PARENTS[0];
    let sqlite = stray_comments_sql(items, Dialect::Sqlite);
    let postgres = stray_comments_sql(items, Dialect::Postgres);
    for sql in [&sqlite, &postgres] {
        assert!(sql.starts_with("DELETE FROM record_comments WHERE resource = "));
        assert_eq!(sql.matches("DELETE").count(), 1);
        assert!(!sql.contains(';'));
        assert!(sql.contains("CAST(items.id AS TEXT) = record_comments.resource_id"));
        // Marked rows count too: no condition on `purging_at`.
        assert!(!sql.contains("purging_at"));
    }
    assert!(postgres.contains("$1") && postgres.contains("$2"));
    // PostgreSQL never casts the text to a number (an error for `abc`).
    assert!(!postgres.contains("AS INTEGER"));
    let by_text = CommentParent {
        resource: "notes",
        table: "notes",
        id_column: "key",
        id: ParentId::Text,
    };
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let sql = stray_comments_sql(&by_text, dialect);
        assert!(sql.contains("FROM notes WHERE notes.key = record_comments.resource_id"));
        assert!(!sql.contains("CAST"));
    }
}

/// In the trash the comments stay and a restore shows them; a purge takes
/// the comments of that record and of no other.
#[tokio::test]
async fn a_purge_takes_the_comments_of_its_records_only() {
    let b = bench(true).await;
    let (gone, kept, restored) = (b.item("a").await, b.item("b").await, b.item("c").await);
    for item in [gone, gone, kept, restored] {
        b.comment("items", &item.to_string()).await;
    }
    let gone_trash = b.trashed(gone).await;
    let restored_trash = b.trashed(restored).await;
    assert_eq!(b.comments_of("items", &gone.to_string()).await, 2);

    let purged = b.trash.purge(&[gone_trash]).await.expect("purge");
    assert_eq!(
        purged.result,
        PurgeResult {
            purged: 1,
            attachments_pending: 0
        }
    );
    assert_eq!(purged.audit_detail()["commentsRemoved"], json!(2));
    says_nothing_of_a_comment(&purged.audit_detail().to_string());
    assert_eq!(b.comments_of("items", &gone.to_string()).await, 0);
    assert_eq!(b.comments_of("items", &kept.to_string()).await, 1);
    assert_eq!(b.comments_of("items", &restored.to_string()).await, 1);

    b.items.restore(&[restored_trash]).await.expect("restore");
    b.trash.cleanup(SystemTime::now()).await;
    assert_eq!(b.comments_of("items", &restored.to_string()).await, 1);

    // A record without comments: the key is not there.
    let plain = b.trashed(kept).await;
    b.comments
        .delete_for_record("items", &kept.to_string())
        .await
        .unwrap();
    let purged = b.trash.purge(&[plain]).await.expect("purge");
    assert!(purged.audit_detail().get("commentsRemoved").is_none());
}

/// The clean-up's purge of an expired row takes the comments too, and says
/// so in its one audit row.
#[tokio::test]
async fn the_cleanup_takes_the_comments_of_an_expired_row() {
    let b = bench(true).await;
    let (expired, fresh) = (b.item("old").await, b.item("new").await);
    for item in [expired, fresh] {
        b.comment("items", &item.to_string()).await;
    }
    let now = SystemTime::now();
    let expired_trash = b.trashed(expired).await;
    b.trashed(fresh).await;
    b.deleted_before(expired_trash, now, 31 * DAY).await;

    let report = b.trash.cleanup(now).await;
    assert_eq!((report.expired, report.comments_removed), (1, 1));
    assert!(!report.failed);
    assert_eq!(b.comments_of("items", &expired.to_string()).await, 0);
    assert_eq!(b.comments_of("items", &fresh.to_string()).await, 1);
    let details = b.purge_details().await;
    assert_eq!(details.len(), 1);
    assert_eq!(details[0]["commentsRemoved"], json!(1));
    says_nothing_of_a_comment(&b.audit_text().await);

    // Nothing new: no second row.
    assert_eq!(b.trash.cleanup(now).await.comments_removed, 0);
    assert_eq!(b.purge_details().await.len(), 1);
}

/// Comments that cannot be removed fail neither the purge nor its counts;
/// the row stays marked and a later clean-up removes them.
#[tokio::test]
async fn a_purge_whose_comments_cannot_be_removed_succeeds_and_is_retried() {
    let b = bench(true).await;
    let item = b.item("a").await;
    b.comment("items", &item.to_string()).await;
    let trash_id = b.trashed(item).await;
    let now = SystemTime::now();

    b.break_comments(true).await;
    let purged = b.trash.purge_at(&[trash_id], now).await.expect("purge");
    assert_eq!(
        purged.result,
        PurgeResult {
            purged: 1,
            attachments_pending: 0
        }
    );
    assert!(purged.audit_detail().get("attachmentsPending").is_none());
    assert!(purged.audit_detail().get("commentsRemoved").is_none());
    // Marked for more than 24 hours, and still there: it is not done.
    let later = now + Duration::from_secs(2 * DAY);
    let report = b.trash.cleanup(later).await;
    assert!(report.failed);
    assert_eq!((report.finished, report.attachments_pending), (0, 0));

    b.break_comments(false).await;
    assert_eq!(b.comments_of("items", &item.to_string()).await, 1);
    let report = b.trash.cleanup(later).await;
    assert!(!report.failed);
    assert_eq!((report.finished, report.comments_removed), (1, 1));
    assert_eq!(b.comments_of("items", &item.to_string()).await, 0);
    assert_eq!(
        b.purge_details().await.last().unwrap()["commentsRemoved"],
        json!(1)
    );
}

/// A record whose attachments AND comments could not be removed: the comments
/// count as work that is left, although the row is already a pending one.
#[tokio::test]
async fn comments_left_on_a_record_with_attachments_left_are_tried_again() {
    let b = bench(true).await;
    let item = b.item("a").await;
    b.comment("items", &item.to_string()).await;
    let trash_id = b.trashed(item).await;
    let now = SystemTime::now();
    // Only the deletion of an existing comment fails, so the strays' sweep
    // (which has none to delete) goes through.
    sqlx::query(
        "CREATE TRIGGER keep_comments BEFORE DELETE ON record_comments \
         BEGIN SELECT RAISE(ABORT, 'kept'); END",
    )
    .execute(b.pool())
    .await
    .unwrap();
    // An app without attachments has no such table.
    let _ = sqlx::query("ALTER TABLE attachments RENAME TO attachments_away")
        .execute(b.pool())
        .await;
    b.trash.purge_at(&[trash_id], now).await.expect("purge");
    assert!(b.trash.cleanup(now).await.failed);

    sqlx::query("DROP TRIGGER keep_comments")
        .execute(b.pool())
        .await
        .unwrap();
    let report = b.trash.cleanup(now).await;
    assert!(!report.failed);
    assert_eq!(report.comments_removed, 1);
}

/// A delete that does not go to the trash (single and bulk): the comments of
/// those items go, the others stay, and the `comments` event is sent once.
#[tokio::test]
async fn a_delete_without_the_trash_takes_the_comments() {
    let b = bench(false).await;
    let (one, two, three, kept) = (
        b.item("1").await,
        b.item("2").await,
        b.item("3").await,
        b.item("4").await,
    );
    for item in [one, one, two, three, kept] {
        b.comment("items", &item.to_string()).await;
    }
    let mut rx = b.events.subscribe();

    assert!(b
        .items
        .delete_as(one, None, None)
        .await
        .unwrap()
        .trash_id
        .is_none());
    let detail = sweep_items_comments(
        CommentLeftovers::possible(&b.items),
        &[one],
        json!({ "name": "1" }),
    )
    .await;
    assert_eq!(detail, json!({ "name": "1", "commentsRemoved": 2 }));
    assert_eq!(
        changed(&mut rx)
            .iter()
            .filter(|resource| *resource == RESOURCE)
            .count(),
        1
    );

    let target = BulkDeleteTarget::Ids {
        items: [two, three]
            .into_iter()
            .map(|id| BulkDeleteItem { id, version: None })
            .collect(),
    };
    let deleted = b.items.bulk_delete_as(&target, None).await.unwrap();
    let detail = sweep_items_comments(
        CommentLeftovers::possible(&b.items),
        &deleted.ids,
        json!({ "count": 2 }),
    )
    .await;
    assert_eq!(detail["commentsRemoved"], json!(2));
    assert_eq!(b.comments_of("items", &kept.to_string()).await, 1);

    // Nothing to remove: no key, no event.
    changed(&mut rx);
    let detail =
        sweep_items_comments(CommentLeftovers::possible(&b.items), &[one], json!({})).await;
    assert_eq!(detail, json!({}));
    assert!(!changed(&mut rx).contains(&RESOURCE.to_string()));
}

/// The sweep of another resource's parent, with a text key: only that
/// resource's comments of the named records go.
#[tokio::test]
async fn the_sweep_of_another_parent_takes_only_its_own_comments() {
    let b = bench(false).await;
    for (resource, id) in [("reports", "r-1"), ("reports", "r-2"), ("items", "r-1")] {
        b.comment(resource, id).await;
    }
    let mut rx = b.events.subscribe();

    let detail = sweep_parent_comments(
        CommentLeftovers::on(b.items.db(), Some(&b.events)),
        "reports",
        &["r-1".to_string()],
        json!({}),
    )
    .await;
    assert_eq!(detail, json!({ "commentsRemoved": 1 }));
    assert_eq!(changed(&mut rx), [RESOURCE]);
    assert_eq!(b.comments_of("reports", "r-1").await, 0);
    assert_eq!(b.comments_of("reports", "r-2").await, 1);
    assert_eq!(b.comments_of("items", "r-1").await, 1);
}

/// The sweep of a delete fails: the delete's audit detail simply has no
/// count, the `comments` event is sent all the same, and the clean-up that
/// follows it removes the strays.
#[tokio::test]
async fn a_failed_sweep_of_a_delete_is_announced_and_cleaned_up_later() {
    let b = bench(false).await;
    let (gone, kept) = (b.item("a").await, b.item("b").await);
    for item in [gone, kept] {
        b.comment("items", &item.to_string()).await;
    }
    b.items.delete_as(gone, None, None).await.unwrap();
    let mut rx = b.events.subscribe();

    b.break_comments(true).await;
    let detail = sweep_items_comments(
        CommentLeftovers::possible(&b.items),
        &[gone],
        json!({ "name": "a" }),
    )
    .await;
    assert_eq!(detail, json!({ "name": "a" }));
    assert_eq!(changed(&mut rx), [RESOURCE]);
    b.break_comments(false).await;
    assert_eq!(b.comments_of("items", &gone.to_string()).await, 1);

    let report = b.trash.cleanup(SystemTime::now()).await;
    assert_eq!(report.comments_removed, 1);
    assert_eq!(b.comments_of("items", &gone.to_string()).await, 0);
    assert_eq!(b.comments_of("items", &kept.to_string()).await, 1);
    // One audit row for the strays, and one event.
    let details = b.purge_details().await;
    assert_eq!(details.len(), 1);
    assert_eq!(details[0]["count"], json!(0));
    assert_eq!(details[0]["commentsRemoved"], json!(1));
    assert_eq!(changed(&mut rx), [RESOURCE]);
    says_nothing_of_a_comment(&b.audit_text().await);
}

/// A stray is a comment of a known resource whose parent is in neither
/// place. Everything else stays.
#[tokio::test]
async fn only_the_comments_without_a_parent_anywhere_are_strays() {
    let b = bench(true).await;
    let (alive, trashed, marked) = (b.item("a").await, b.item("b").await, b.item("c").await);
    for item in [alive, trashed, marked] {
        b.comment("items", &item.to_string()).await;
    }
    b.trashed(trashed).await;
    let marked_trash = b.trashed(marked).await;
    // Marked by a purge that has not removed the comments yet.
    sqlx::query(
        "UPDATE trash SET purging_at = '2027-01-01T00:00:00Z', snapshot = '', title = '' \
         WHERE id = ?",
    )
    .bind(marked_trash)
    .execute(b.pool())
    .await
    .unwrap();
    // A resource this app does not hang comments on (any more).
    b.comment("widgets", "1").await;
    b.comment("widgets", "no-such").await;
    // Strays: no such item; a text that is not a key; another spelling of
    // an item's key, which no route reaches.
    b.comment("items", "987654").await;
    b.comment("items", "abc").await;
    b.comment("items", &format!("0{alive}")).await;

    assert_eq!(sweep_stray_comments(&b.db).await.unwrap(), 3);
    for item in [alive, trashed, marked] {
        assert_eq!(b.comments_of("items", &item.to_string()).await, 1);
    }
    assert_eq!(b.comments_of("widgets", "1").await, 1);
    assert_eq!(b.comments_of("widgets", "no-such").await, 1);
    for id in ["987654".to_string(), "abc".to_string(), format!("0{alive}")] {
        assert_eq!(b.comments_of("items", &id).await, 0);
    }
    assert_eq!(sweep_stray_comments(&b.db).await.unwrap(), 0);
}

/// An item goes to the trash and comes back, over and over, while a second
/// connection removes strays without a pause: its comment is never taken.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restore_at_the_same_time_loses_no_comment() {
    let b = bench(true).await;
    let item = b.item("a").await;
    b.comment("items", &item.to_string()).await;
    b.comment("items", "987654").await;
    let other = Db::connect_sqlite(&b.path).await.expect("connect");

    let stop = Arc::new(AtomicBool::new(false));
    let sweeper = tokio::spawn({
        let stop = stop.clone();
        async move {
            let (mut sweeps, mut removed) = (0u32, 0);
            while !stop.load(Ordering::SeqCst) {
                // A busy database is not what this test is about.
                if let Ok(count) = sweep_stray_comments(&other).await {
                    sweeps += 1;
                    removed += count;
                }
                tokio::task::yield_now().await;
            }
            (sweeps, removed)
        }
    });
    for _ in 0..150 {
        let trash_id = b.trashed(item).await;
        b.items.restore(&[trash_id]).await.expect("restore");
    }
    stop.store(true, Ordering::SeqCst);
    let (sweeps, removed) = sweeper.await.unwrap();
    assert!(sweeps > 0, "the sweeper never ran");
    // The one real stray, and nothing of the item that kept moving.
    assert_eq!(removed, 1);
    assert_eq!(b.comments_of("items", &item.to_string()).await, 1);
}

fn send(events: &broadcast::Sender<ServerEvent>, resource: &str) {
    let _ = events.send(ServerEvent::ResourceChanged {
        resource: resource.to_string(),
    });
}

/// An event that comes before the interval is over starts no clean-up, but
/// is not forgotten: the stray goes once the interval is over, with no
/// further event. After that `run` sleeps - also through the `comments`
/// event its own clean-up sent.
#[tokio::test]
async fn run_comes_back_for_what_a_skipped_event_left() {
    let b = bench(true).await;
    let interval = Duration::from_millis(1200);
    let trash = b.trash.clone().with_cleanup_interval(interval);
    let task = tokio::spawn(trash.clone().run(b.events.subscribe()));
    eventually("the startup's clean-up", || async {
        trash.cleanup_runs() == 1
    })
    .await;

    b.comment("items", "987654").await;
    send(&b.events, RESOURCE);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(trash.cleanup_runs(), 1, "within the interval");
    assert_eq!(b.comments_of("items", "987654").await, 1);

    eventually("the stray is removed without an event", || async {
        b.comments_of("items", "987654").await == 0
    })
    .await;
    assert_eq!(trash.cleanup_runs(), 2);
    tokio::time::sleep(interval * 2 + Duration::from_millis(300)).await;
    assert_eq!(trash.cleanup_runs(), 2, "nothing is left: no clean-up");
    task.abort();
}

/// A clean-up that fails is tried again every interval, without an event,
/// until it goes through; then `run` sleeps.
#[tokio::test]
async fn run_tries_a_failed_cleanup_again_until_it_goes_through() {
    let b = bench(true).await;
    b.comment("items", "987654").await;
    b.break_comments(true).await;
    let interval = Duration::from_millis(250);
    let trash = b.trash.clone().with_cleanup_interval(interval);
    let started = std::time::Instant::now();
    let task = tokio::spawn(trash.clone().run(b.events.subscribe()));
    eventually("two more tries", || async { trash.cleanup_runs() >= 3 }).await;
    // Every interval, not in a loop.
    assert!(started.elapsed() >= interval * 2);
    assert!(trash.cleanup_runs() <= 4);

    b.break_comments(false).await;
    eventually("the stray is removed", || async {
        b.comments_of("items", "987654").await == 0
    })
    .await;
    let runs = trash.cleanup_runs();
    tokio::time::sleep(interval * 4).await;
    assert_eq!(trash.cleanup_runs(), runs, "it went through: no clean-up");
    task.abort();
}

/// An event that is skipped while ANOTHER clean-up runs (somebody opened the
/// trash) may be about something that one has already passed: when that one
/// goes through, the work is still left, and `run` goes again by itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_comes_back_for_what_was_left_during_another_cleanup() {
    let b = bench(true).await;
    let interval = Duration::from_millis(1500);
    let trash = b.trash.clone().with_cleanup_interval(interval);
    let task = tokio::spawn(trash.clone().run(b.events.subscribe()));
    eventually("the startup's clean-up", || async {
        trash.cleanup_runs() == 1
    })
    .await;
    // Let it finish, then hold the next one at its first write.
    let _ = trash.cleanup(SystemTime::now()).await;
    let other = Db::connect_sqlite(&b.path).await.expect("connect");
    let mut lock = other.as_sqlite().unwrap().acquire().await.unwrap();
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *lock)
        .await
        .unwrap();
    let listing = tokio::spawn({
        let trash = trash.clone();
        async move { trash.cleanup(SystemTime::now()).await }
    });
    eventually("the other clean-up", || async { trash.cleanup_runs() == 3 }).await;
    send(&b.events, RESOURCE);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!listing.is_finished(), "it is held");
    sqlx::query("ROLLBACK").execute(&mut *lock).await.unwrap();
    assert!(!listing.await.unwrap().failed);

    eventually("one more, without an event", || async {
        trash.cleanup_runs() == 4
    })
    .await;
    tokio::time::sleep(interval + Duration::from_millis(500)).await;
    assert_eq!(trash.cleanup_runs(), 4, "nothing is left: no clean-up");
    task.abort();
}

/// A comment stored after its parent went, when every clean-up was over and
/// taking it back failed: it goes without anybody doing anything more.
#[tokio::test]
async fn a_comment_that_could_not_be_taken_back_is_cleaned_up() {
    let b = bench(false).await;
    let item = b.item("a").await;
    let interval = Duration::from_millis(400);
    let trash = b.trash.clone().with_cleanup_interval(interval);
    let task = tokio::spawn(trash.clone().run(b.events.subscribe()));
    eventually("the startup's clean-up", || async {
        trash.cleanup_runs() == 1
    })
    .await;

    // Behind the services' back: no event of the delete helps.
    let pool = b.pool().clone();
    let interrupt: CommentInterrupt = Arc::new(move |_stored| {
        let pool = pool.clone();
        Box::pin(async move {
            for sql in [
                "DELETE FROM items",
                "CREATE TRIGGER keep_comments BEFORE DELETE ON record_comments \
                 BEGIN SELECT RAISE(ABORT, 'kept'); END",
            ] {
                sqlx::query(sql).execute(&pool).await.unwrap();
            }
        })
    });
    let parents = CommentParents::new(b.items.clone(), AppResources::new(&b.db, &b.events));
    let writer = CommentCaller {
        username: WRITER,
        name: WRITER,
        role: Role::Editor,
        permissions: &crate::users::SessionPermissions::default(),
        uid: Some(WRITER_UID),
        public_viewer: false,
    };
    let refused = with_comment_interrupt_for_tests(
        interrupt,
        create_comment(
            &b.comments,
            &parents,
            &writer,
            "items",
            &item.to_string(),
            TEXT,
        ),
    )
    .await;
    assert!(refused.is_err());
    assert_eq!(b.comments_of("items", &item.to_string()).await, 1);

    sqlx::query("DROP TRIGGER keep_comments")
        .execute(b.pool())
        .await
        .unwrap();
    eventually("the comment is removed", || async {
        b.comments_of("items", &item.to_string()).await == 0
    })
    .await;
    task.abort();
}

/// The request of a delete without the trash is dropped between the delete
/// and the sweep.
#[tokio::test]
async fn a_delete_dropped_before_its_sweep_is_cleaned_up() {
    let b = bench(false).await;
    let item = b.item("a").await;
    b.comment("items", &item.to_string()).await;
    let trash = b
        .trash
        .clone()
        .with_cleanup_interval(Duration::from_millis(400));
    let task = tokio::spawn(trash.clone().run(b.events.subscribe()));
    eventually("the startup's clean-up", || async {
        trash.cleanup_runs() == 1
    })
    .await;

    let request = async {
        let leftovers = CommentLeftovers::possible(&b.items);
        b.items.delete(item).await.unwrap();
        // What the routes do next (the attachments' sweep) never ends here.
        std::future::pending::<()>().await;
        sweep_items_comments(leftovers, &[item], json!({})).await
    };
    assert!(tokio::time::timeout(Duration::from_millis(150), request)
        .await
        .is_err());
    assert!(b.items.get(item).await.is_err(), "the delete is committed");
    eventually("the comment is removed", || async {
        b.comments_of("items", &item.to_string()).await == 0
    })
    .await;
    task.abort();
}

/// The request of a purge, or the one a clean-up runs in (reading the list),
/// is dropped once the row is marked and before its comments are removed.
#[tokio::test]
async fn a_purge_or_a_cleanup_dropped_half_way_is_finished_later() {
    for purge in [true, false] {
        let b = bench(true).await;
        let item = b.item("a").await;
        b.comment("items", &item.to_string()).await;
        let reached = Arc::new(tokio::sync::Notify::new());
        let trash = b
            .trash
            .clone()
            .with_cleanup_interval(Duration::from_millis(600))
            .with_a_first_sweep_that_hangs(reached.clone());
        let task = tokio::spawn(trash.clone().run(b.events.subscribe()));
        eventually("the startup's clean-up", || async {
            trash.cleanup_runs() == 1
        })
        .await;
        // Over, not only begun: it must not be the one to meet the expired row.
        trash.cleanup_over().await;
        // Into the trash without an event.
        let trash_id = ItemsService::new(b.db.clone())
            .with_trash()
            .delete_as(item, None, None)
            .await
            .unwrap()
            .trash_id
            .unwrap();
        let now = SystemTime::now();
        b.deleted_before(trash_id, now, 31 * DAY).await;

        let request = async {
            if purge {
                trash.purge_at(&[trash_id], now).await.map(|_| ())
            } else {
                trash.cleanup(now).await;
                Ok(())
            }
        };
        // Dropped once the sweep has begun, however long the marking took.
        tokio::select! {
            _ = request => panic!("the first sweep did not hang"),
            _ = reached.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(10)) => panic!("no sweep began"),
        }
        assert_eq!(b.comments_of("items", &item.to_string()).await, 1);
        eventually("the comment is removed", || async {
            b.comments_of("items", &item.to_string()).await == 0
        })
        .await;
        task.abort();
    }
}

/// Nothing left and no event: `run` does not wake by itself.
#[tokio::test]
async fn run_sleeps_while_nothing_is_left() {
    let b = bench(true).await;
    let interval = Duration::from_millis(150);
    let trash = b.trash.clone().with_cleanup_interval(interval);
    let task = tokio::spawn(trash.clone().run(b.events.subscribe()));
    eventually("the startup's clean-up", || async {
        trash.cleanup_runs() == 1
    })
    .await;
    // Events it does not follow change nothing.
    send(&b.events, "items");
    tokio::time::sleep(interval * 5).await;
    assert_eq!(trash.cleanup_runs(), 1);
    task.abort();
}

/// `run` ends when the last sender is gone, also while it waits for the
/// interval to be over.
#[tokio::test]
async fn run_ends_with_the_last_sender_even_while_it_waits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = crate::db::init_db(&dir.path().join("db.sqlite3"))
        .await
        .expect("init_db");
    let (events, rx) = broadcast::channel(64);
    let trash = wiring(&db, dir.path(), &events);
    let task = tokio::spawn(trash.clone().run(rx));
    eventually("the startup's clean-up", || async {
        trash.cleanup_runs() == 1
    })
    .await;
    // Skipped (the interval is an hour): `run` now waits with a deadline.
    send(&events, crate::trash_wiring::RESOURCE);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(trash.cleanup_runs(), 1);

    drop(events);
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("run ended")
        .expect("run did not panic");
}
