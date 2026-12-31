//! SQLite tests of the trash (Issue #1361). The PostgreSQL twins run on the
//! real migration in `admin-template-core`'s `tests/pg_smoke.rs`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use banto_core::{FilterOp, FilterState, Pagination, SortDirection, SortState};
use serde_json::json;
use sqlx::SqlitePool;

use super::*;

/// MUST be kept in sync with the app's `migrations-sqlite/0026_trash.sql`
/// (the table is owned by the app, conventions §11).
const DDL: [&str; 3] = [
    "CREATE TABLE trash (
       id          INTEGER PRIMARY KEY AUTOINCREMENT,
       resource    TEXT    NOT NULL,
       resource_id TEXT    NOT NULL,
       title       TEXT    NOT NULL,
       snapshot    TEXT    NOT NULL,
       deleted_at  TEXT    NOT NULL,
       deleted_by  TEXT,
       purging_at  TEXT
     )",
    "CREATE UNIQUE INDEX idx_trash_record ON trash(resource, resource_id)",
    "CREATE INDEX idx_trash_deleted_at ON trash(deleted_at)",
];

/// A value that must never show up outside the `snapshot` column.
const SECRET: &str = "secret-row-value";

struct Fixture {
    pool: SqlitePool,
    service: TrashService,
    _dir: tempfile::TempDir,
}

/// A file database (several connections see the same data, which an
/// in-memory pool does not give) with the `trash` table.
async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let pool = banto_storage::connect_sqlite(dir.path().join("trash.db"))
        .await
        .expect("connect");
    for statement in DDL {
        sqlx::query(statement).execute(&pool).await.expect("ddl");
    }
    Fixture {
        service: TrashService::new(Db::Sqlite(pool.clone())),
        pool,
        _dir: dir,
    }
}

fn entry(id: impl ToString, title: &str) -> TrashEntry {
    let id = id.to_string();
    TrashEntry {
        snapshot: json!({ "id": id, "name": title, "note": SECRET }),
        resource_id: id,
        title: title.to_string(),
    }
}

/// Put `entries` in their own committed transaction, as a service's delete
/// would. Returns the trash ids.
async fn put(pool: &SqlitePool, resource: &str, entries: &[TrashEntry]) -> Vec<i64> {
    let mut tx = pool.begin().await.unwrap();
    let ids = put_on_sqlite(&mut tx, resource, Some("alice"), entries)
        .await
        .expect("put");
    tx.commit().await.unwrap();
    ids
}

/// Take in a committed transaction of its own, as a service's restore would.
async fn take(
    pool: SqlitePool,
    resource: &'static str,
    trash_ids: Vec<i64>,
) -> Result<Vec<TrashedRow>, BantoError> {
    let mut tx = pool.begin().await.unwrap();
    let rows = take_on_sqlite(&mut tx, resource, &trash_ids).await?;
    tx.commit().await.unwrap();
    Ok(rows)
}

/// `(resource, resource_id)` of every row, in that order.
async fn stored(pool: &SqlitePool) -> Vec<(String, String)> {
    sqlx::query_as("SELECT resource, resource_id FROM trash ORDER BY resource, resource_id")
        .fetch_all(pool)
        .await
        .unwrap()
}

fn pair(resource: &str, resource_id: &str) -> (String, String) {
    (resource.to_string(), resource_id.to_string())
}

async fn set_deleted_at(pool: &SqlitePool, id: i64, deleted_at: &str) {
    sqlx::query("UPDATE trash SET deleted_at = ? WHERE id = ?")
        .bind(deleted_at)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

/// The clock the tests mark a purge with (2027-01-15T08:00:00Z).
const MARKED_AT: u64 = 1_800_000_000;
const GRACE: u64 = PURGE_GRACE_HOURS * 60 * 60;

fn marked_at() -> SystemTime {
    at(MARKED_AT)
}

/// The first moment a row marked at [`marked_at`] may be deleted.
fn after_grace() -> SystemTime {
    at(MARKED_AT + GRACE)
}

fn missing_id<T: std::fmt::Debug>(result: Result<T, BantoError>) -> i64 {
    match result {
        Err(BantoError::NotFound { resource, id }) => {
            assert_eq!(resource, RESOURCE);
            id.parse().expect("a trash id")
        }
        other => panic!("expected NotFound, got {other:?}"),
    }
}

fn record_ids(rows: &[PurgedRow]) -> Vec<&str> {
    rows.iter().map(|row| row.resource_id.as_str()).collect()
}

#[tokio::test]
async fn a_put_row_comes_back_as_it_went_in() {
    let fx = fixture().await;
    let before = iso8601_utc_from_system_time(SystemTime::now());
    let ids = put(&fx.pool, "items", &[entry(7, "Widget"), entry(8, "Gadget")]).await;
    let after = iso8601_utc_from_system_time(SystemTime::now());
    // One id per entry, in the order of the entries.
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);

    // The answer follows the order asked, not the order stored.
    let rows = take(fx.pool.clone(), "items", vec![ids[1], ids[0]])
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].id, rows[0].resource_id.as_str()), (ids[1], "8"));
    assert_eq!((rows[1].id, rows[1].resource_id.as_str()), (ids[0], "7"));
    let widget = &rows[1];
    assert_eq!(widget.resource, "items");
    assert_eq!(widget.title, "Widget");
    assert_eq!(widget.snapshot, entry(7, "Widget").snapshot);
    assert_eq!(widget.deleted_by.as_deref(), Some("alice"));
    // ISO 8601 UTC, seconds, `Z`: the fixed width the purge's comparison
    // relies on.
    assert_eq!(widget.deleted_at.len(), "2026-12-30T12:34:56Z".len());
    assert!(widget.deleted_at.ends_with('Z') && widget.deleted_at.contains('T'));
    assert!(before <= widget.deleted_at && widget.deleted_at <= after);
    assert!(stored(&fx.pool).await.is_empty());
}

#[tokio::test]
async fn a_rolled_back_delete_leaves_nothing_in_the_trash() {
    let fx = fixture().await;
    {
        let mut tx = fx.pool.begin().await.unwrap();
        put_on_sqlite(&mut tx, "items", None, &[entry(1, "Widget")])
            .await
            .unwrap();
        // The caller's own statement fails after the put: it drops the
        // transaction.
    }
    assert!(stored(&fx.pool).await.is_empty());
}

/// A put that fails part-way keeps none of its rows, even when the caller
/// goes on and commits (the savepoint). The trigger makes the second chunk
/// fail.
#[tokio::test]
async fn a_failed_put_keeps_none_of_its_rows() {
    let fx = fixture().await;
    sqlx::query(
        "CREATE TRIGGER refuse_one BEFORE INSERT ON trash WHEN NEW.resource_id = 'boom' \
         BEGIN SELECT RAISE(ABORT, 'refused'); END",
    )
    .execute(&fx.pool)
    .await
    .unwrap();
    let mut entries: Vec<TrashEntry> = (0..PUT_CHUNK + 20).map(|n| entry(n, "row")).collect();
    entries[PUT_CHUNK + 5] = entry("boom", "row");

    let mut tx = fx.pool.begin().await.unwrap();
    put_on_sqlite(&mut tx, "items", None, &[entry("kept", "earlier")])
        .await
        .unwrap();
    let err = put_on_sqlite(&mut tx, "items", None, &entries)
        .await
        .expect_err("the trigger refuses the second chunk");
    assert!(matches!(err, BantoError::Storage(_)), "{err:?}");
    assert!(!err.to_string().contains(SECRET), "{err}");
    tx.commit().await.unwrap();

    // What the transaction did before the failed put is the caller's.
    assert_eq!(stored(&fx.pool).await, [pair("items", "kept")]);
}

#[tokio::test]
async fn the_same_id_twice_in_one_put_is_refused() {
    let fx = fixture().await;
    let mut tx = fx.pool.begin().await.unwrap();
    let err = put_on_sqlite(
        &mut tx,
        "items",
        None,
        &[entry(1, "first"), entry(1, "second")],
    )
    .await
    .expect_err("a repeated id");
    assert!(matches!(err, BantoError::Storage(_)), "{err:?}");
    assert!(!err.to_string().contains(SECRET), "{err}");
    tx.commit().await.unwrap();
    assert!(stored(&fx.pool).await.is_empty());
}

/// A trash id names one deletion. Delete, restore, delete again: the first
/// deletion's id (a stale "undo") must not restore the second deletion.
#[tokio::test]
async fn an_earlier_deletions_id_does_not_reach_a_later_deletion() {
    let fx = fixture().await;
    let first = put(&fx.pool, "items", &[entry(1, "Widget")]).await[0];
    take(fx.pool.clone(), "items", vec![first]).await.unwrap();
    let second = put(&fx.pool, "items", &[entry(1, "Widget, edited")]).await[0];
    assert_ne!(first, second);

    assert_eq!(
        missing_id(take(fx.pool.clone(), "items", vec![first]).await),
        first
    );
    assert_eq!(
        missing_id(fx.service.begin_purge(&[first], marked_at()).await),
        first
    );
    assert_eq!(stored(&fx.pool).await, [pair("items", "1")]);

    let rows = take(fx.pool.clone(), "items", vec![second]).await.unwrap();
    assert_eq!(rows[0].title, "Widget, edited");
}

/// A record that still has a row in the trash - waiting or being purged - is
/// refused, and nothing changes: not its row (the purge mark is what a
/// clean-up goes by), and none of the other rows of the same put, even when
/// the caller commits.
#[tokio::test]
async fn a_record_already_in_the_trash_is_refused_and_its_row_stays() {
    async fn rows(pool: &SqlitePool) -> Vec<(i64, String, String, Option<String>)> {
        sqlx::query_as("SELECT id, title, snapshot, purging_at FROM trash ORDER BY id")
            .fetch_all(pool)
            .await
            .unwrap()
    }
    let fx = fixture().await;
    let ids = put(
        &fx.pool,
        "items",
        &[entry("waiting", "kept"), entry("marked", "purged")],
    )
    .await;
    fx.service
        .begin_purge(&[ids[1]], marked_at())
        .await
        .unwrap();
    // The same id of another resource is another record.
    put(&fx.pool, "orders", &[entry("marked", "an order")]).await;
    let before = rows(&fx.pool).await;

    for taken in ["waiting", "marked"] {
        // In the second chunk, so the first one had already gone in.
        let mut entries: Vec<TrashEntry> = (0..PUT_CHUNK + 20).map(|n| entry(n, "row")).collect();
        entries[PUT_CHUNK + 5] = entry(taken, "again");
        let mut tx = fx.pool.begin().await.unwrap();
        let err = put_on_sqlite(&mut tx, "items", None, &entries)
            .await
            .expect_err("the record is in the trash");
        assert!(
            matches!(&err, BantoError::Storage(text) if text.contains("already has a row")),
            "{err:?}"
        );
        assert!(!err.to_string().contains(SECRET), "{err}");
        tx.commit().await.unwrap();
        assert_eq!(rows(&fx.pool).await, before, "{taken}");
    }
    assert_eq!(fx.service.pending_purges().await.unwrap()[0].id, ids[1]);
}

#[tokio::test]
async fn a_second_take_is_not_found_and_changes_nothing() {
    let fx = fixture().await;
    let ids = put(&fx.pool, "items", &[entry(1, "Widget"), entry(2, "Gadget")]).await;
    take(fx.pool.clone(), "items", vec![ids[0]]).await.unwrap();

    assert_eq!(
        missing_id(take(fx.pool.clone(), "items", vec![ids[0]]).await),
        ids[0]
    );
    assert_eq!(stored(&fx.pool).await, [pair("items", "2")]);
}

/// One missing row refuses the whole take, and the rows that were there stay
/// even when the caller commits (the savepoint). An id of another resource
/// is missing for this one.
#[tokio::test]
async fn a_take_with_a_missing_row_takes_nothing() {
    let fx = fixture().await;
    let items = put(&fx.pool, "items", &[entry(1, "Widget"), entry(2, "Gadget")]).await;
    let order = put(&fx.pool, "orders", &[entry(3, "an order")]).await[0];
    let nowhere = order + 100;

    for (asked, missing) in [
        (vec![items[0], nowhere, items[1]], nowhere),
        (vec![items[0], order], order),
    ] {
        let mut tx = fx.pool.begin().await.unwrap();
        assert_eq!(
            missing_id(take_on_sqlite(&mut tx, "items", &asked).await),
            missing
        );
        tx.commit().await.unwrap();
        assert_eq!(stored(&fx.pool).await.len(), 3, "{asked:?}");
    }
    // The order's id works for its own resource.
    take(fx.pool.clone(), "orders", vec![order]).await.unwrap();
}

#[tokio::test]
async fn a_repeated_id_in_a_take_counts_once() {
    let fx = fixture().await;
    let ids = put(&fx.pool, "items", &[entry(1, "Widget"), entry(2, "Gadget")]).await;
    let rows = take(fx.pool.clone(), "items", vec![ids[1], ids[0], ids[1]])
        .await
        .unwrap();
    let taken: Vec<i64> = rows.iter().map(|row| row.id).collect();
    assert_eq!(taken, [ids[1], ids[0]]);
    assert!(take(fx.pool.clone(), "items", vec![])
        .await
        .unwrap()
        .is_empty());
    assert!(put(&fx.pool, "items", &[]).await.is_empty());
}

/// More rows than one statement carries: every chunk is written and read,
/// and each id is the id of its own entry.
#[tokio::test]
async fn many_rows_go_in_and_out_in_chunks() {
    let fx = fixture().await;
    let count = ID_CHUNK * 2 + 50;
    let entries: Vec<TrashEntry> = (0..count).map(|n| entry(n, "row")).collect();
    let ids = put(&fx.pool, "items", &entries).await;
    assert_eq!(ids.len(), count);
    let by_record: Vec<(i64, String)> = sqlx::query_as("SELECT id, resource_id FROM trash")
        .fetch_all(&fx.pool)
        .await
        .unwrap();
    assert_eq!(by_record.len(), count);
    for (id, resource_id) in by_record {
        let n: usize = resource_id.parse().unwrap();
        assert_eq!(ids[n], id, "entry {n}");
    }

    let asked: Vec<i64> = ids.iter().rev().copied().collect();
    let rows = take(fx.pool.clone(), "items", asked.clone()).await.unwrap();
    assert_eq!(rows.len(), count);
    assert!(rows.iter().zip(&asked).all(|(row, id)| row.id == *id));
    assert_eq!(rows[0].resource_id, (count - 1).to_string());
    assert!(stored(&fx.pool).await.is_empty());
}

/// Two restores of the same row at once: one gets it, the other is told it
/// is not in the trash.
#[tokio::test]
async fn of_two_takes_at_once_only_one_gets_the_row() {
    let fx = fixture().await;
    for round in 0..20 {
        let id = put(&fx.pool, "items", &[entry(round, "contested")]).await[0];
        let (first, second) = tokio::join!(
            tokio::spawn(take(fx.pool.clone(), "items", vec![id])),
            tokio::spawn(take(fx.pool.clone(), "items", vec![id])),
        );
        let (won, lost) = match (first.unwrap(), second.unwrap()) {
            (Ok(rows), lost @ Err(_)) | (lost @ Err(_), Ok(rows)) => (rows, lost),
            (first, second) => panic!("round {round}: {first:?} / {second:?}"),
        };
        assert_eq!(won.len(), 1);
        assert_eq!(missing_id(lost), id);
    }
    assert!(stored(&fx.pool).await.is_empty());
}

/// A restore and the first step of a purge of the same row at once:
/// whichever is later is told the row is not in the trash.
#[tokio::test]
async fn a_take_and_a_purge_at_once_do_not_both_succeed() {
    let fx = fixture().await;
    let mut restored = 0;
    for round in 0..20 {
        let id = put(&fx.pool, "items", &[entry(round, "contested")]).await[0];
        let service = fx.service.clone();
        let (taken, purged) = tokio::join!(
            tokio::spawn(take(fx.pool.clone(), "items", vec![id])),
            tokio::spawn(async move { service.begin_purge(&[id], marked_at()).await }),
        );
        match (taken.unwrap(), purged.unwrap()) {
            (Ok(rows), lost @ Err(_)) => {
                assert_eq!(rows.len(), 1);
                assert_eq!(missing_id(lost), id);
                restored += 1;
            }
            (lost @ Err(_), Ok(purged)) => {
                assert_eq!(purged.len(), 1);
                assert_eq!(missing_id(lost), id);
            }
            (taken, purged) => panic!("round {round}: {taken:?} / {purged:?}"),
        }
    }
    // What was not restored is marked, and nothing else is left.
    assert_eq!(
        fx.service.pending_purges().await.unwrap().len(),
        20 - restored
    );
    assert_eq!(stored(&fx.pool).await.len(), 20 - restored);
}

/// The steps of a purge: after the first the row cannot be restored, is not
/// listed and holds neither the copy nor the name; it waits in
/// `pending_purges` until `finish_purge` - also across a stop in between.
#[tokio::test]
async fn a_purge_marks_then_finishes_and_can_be_continued() {
    let fx = fixture().await;
    let items = put(&fx.pool, "items", &[entry(1, "Widget"), entry(2, "Gadget")]).await;
    let order = put(&fx.pool, "orders", &[entry(1, "an order")]).await[0];
    let (widget, gadget) = (items[0], items[1]);
    assert!(fx.service.pending_purges().await.unwrap().is_empty());

    // A repeated id counts once; the answer is in ascending id.
    let marked = fx
        .service
        .begin_purge(&[order, widget, order], marked_at())
        .await
        .unwrap();
    let expected = [
        PurgedRow {
            id: widget,
            resource: "items".to_string(),
            resource_id: "1".to_string(),
        },
        PurgedRow {
            id: order,
            resource: "orders".to_string(),
            resource_id: "1".to_string(),
        },
    ];
    assert_eq!(marked, expected);

    // Not restorable, not purgeable again, not listed; nothing of the record
    // is left in the row.
    assert_eq!(
        missing_id(take(fx.pool.clone(), "items", vec![widget]).await),
        widget
    );
    assert_eq!(
        missing_id(fx.service.begin_purge(&[widget], marked_at()).await),
        widget
    );
    let listed = fx.service.list(ListParams::default()).await.unwrap();
    assert_eq!(listed.total_count, 1);
    assert_eq!(listed.rows[0].id, gadget);
    let emptied: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT title || COALESCE(deleted_by, ''), snapshot, purging_at FROM trash \
         WHERE id IN (?, ?) ORDER BY id",
    )
    .bind(widget)
    .bind(order)
    .fetch_all(&fx.pool)
    .await
    .unwrap();
    assert_eq!(emptied.len(), 2);
    for (title, snapshot, purging_at) in emptied {
        assert_eq!((title.as_str(), snapshot.as_str()), ("", ""));
        assert_eq!(purging_at.map(|at| at.len()), Some(20));
    }

    // The process stops here. A later clean-up (a new service on the same
    // database) finds the rows and goes on.
    let later = TrashService::new(Db::Sqlite(fx.pool.clone()));
    assert_eq!(later.pending_purges().await.unwrap(), expected);
    // The attachments of one record were cleaned up, the other's failed.
    assert_eq!(
        later.finish_purge(&[widget], after_grace()).await.unwrap(),
        1
    );
    assert_eq!(later.pending_purges().await.unwrap(), expected[1..]);
    // Finishing again is fine; a row that is still in the trash is not
    // removed through here.
    assert_eq!(
        later
            .finish_purge(&[widget, gadget], after_grace())
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        later.finish_purge(&[order], after_grace()).await.unwrap(),
        1
    );
    assert!(later.pending_purges().await.unwrap().is_empty());
    assert_eq!(stored(&fx.pool).await, [pair("items", "2")]);
    assert!(fx
        .service
        .begin_purge(&[], marked_at())
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        fx.service.finish_purge(&[], after_grace()).await.unwrap(),
        0
    );
}

/// A marked row is deleted only once it has been marked for the grace
/// period - whatever the caller asks - so a clean-up in between still finds
/// it. Exactly the period is enough; one second less is not.
#[tokio::test]
async fn a_marked_row_stays_for_the_grace_period() {
    let fx = fixture().await;
    let ids = put(&fx.pool, "items", &[entry(1, "Widget"), entry(2, "Gadget")]).await;
    let marked = fx.service.begin_purge(&ids, marked_at()).await.unwrap();
    let stamps: Vec<String> = sqlx::query_scalar("SELECT purging_at FROM trash")
        .fetch_all(&fx.pool)
        .await
        .unwrap();
    assert_eq!(stamps, ["2027-01-15T08:00:00Z", "2027-01-15T08:00:00Z"]);

    for too_early in [
        UNIX_EPOCH,
        marked_at(),
        at(MARKED_AT + 60),
        at(MARKED_AT + GRACE - 1),
    ] {
        assert_eq!(fx.service.finish_purge(&ids, too_early).await.unwrap(), 0);
        // Every clean-up until then gets both rows again.
        assert_eq!(fx.service.pending_purges().await.unwrap(), marked);
    }
    // Only the rows asked for (the ones whose attachments are gone).
    assert_eq!(
        fx.service
            .finish_purge(&ids[..1], after_grace())
            .await
            .unwrap(),
        1
    );
    assert_eq!(fx.service.pending_purges().await.unwrap(), marked[1..]);
    assert_eq!(
        fx.service
            .finish_purge(&ids, at(MARKED_AT + GRACE + 1))
            .await
            .unwrap(),
        1
    );
    assert!(stored(&fx.pool).await.is_empty());
}

#[tokio::test]
async fn a_purge_with_a_missing_row_marks_nothing() {
    let fx = fixture().await;
    let ids = put(&fx.pool, "items", &[entry(1, "Widget"), entry(2, "Gadget")]).await;
    take(fx.pool.clone(), "items", vec![ids[0]]).await.unwrap();

    assert_eq!(
        missing_id(fx.service.begin_purge(&[ids[1], ids[0]], marked_at()).await),
        ids[0]
    );
    assert!(fx.service.pending_purges().await.unwrap().is_empty());
    // Still in the trash, with its copy.
    let rows = take(fx.pool.clone(), "items", vec![ids[1]]).await.unwrap();
    assert_eq!(rows[0].snapshot, entry(2, "Gadget").snapshot);
}

/// The boundary of the retention period: exactly `RETENTION_DAYS` old stays,
/// one second older goes.
#[tokio::test]
async fn only_rows_past_the_retention_period_are_purged() {
    let fx = fixture().await;
    let ids = put(
        &fx.pool,
        "items",
        &[entry("old", "a"), entry("edge", "b"), entry("new", "c")],
    )
    .await;
    // 2026-01-01T00:00:00Z is 1_767_225_600.
    let edge = 1_767_225_600_u64;
    set_deleted_at(&fx.pool, ids[0], "2025-12-31T23:59:59Z").await;
    set_deleted_at(&fx.pool, ids[1], "2026-01-01T00:00:00Z").await;
    set_deleted_at(&fx.pool, ids[2], "2026-01-01T00:00:01Z").await;
    let retention = RETENTION_DAYS * 24 * 60 * 60;
    assert_eq!(expiry_cutoff(at(edge + retention)), "2026-01-01T00:00:00Z");

    // One second before `old` expires: nothing goes.
    let marked = fx
        .service
        .begin_purge_expired(at(edge + retention - 1))
        .await
        .unwrap();
    assert!(marked.is_empty(), "{marked:?}");

    // `edge` is exactly at the period: it stays, `old` goes.
    let marked = fx
        .service
        .begin_purge_expired(at(edge + retention))
        .await
        .unwrap();
    assert_eq!(record_ids(&marked), ["old"]);
    assert_eq!(
        (marked[0].id, marked[0].resource.as_str()),
        (ids[0], "items")
    );
    // It is marked like any purge, and not marked a second time.
    assert_eq!(fx.service.pending_purges().await.unwrap(), marked);
    assert_eq!(
        missing_id(take(fx.pool.clone(), "items", vec![ids[0]]).await),
        ids[0]
    );
    assert!(fx
        .service
        .begin_purge_expired(at(edge + retention))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        fx.service
            .finish_purge(&[ids[0]], after_grace())
            .await
            .unwrap(),
        1
    );

    let marked = fx
        .service
        .begin_purge_expired(at(edge + retention + 1))
        .await
        .unwrap();
    assert_eq!(record_ids(&marked), ["edge"]);
    assert_eq!(
        fx.service
            .finish_purge(&[ids[1]], after_grace())
            .await
            .unwrap(),
        1
    );
    assert_eq!(stored(&fx.pool).await, [pair("items", "new")]);

    // A clock too early to subtract the period from expires nothing.
    assert!(fx
        .service
        .begin_purge_expired(UNIX_EPOCH)
        .await
        .unwrap()
        .is_empty());
    // A row past its period that no clean-up reached yet can be restored.
    take(fx.pool.clone(), "items", vec![ids[2]]).await.unwrap();
}

/// Marks every expired row, one batch at a time, like the wiring does.
async fn mark_all_expired(
    service: TrashService,
    now: SystemTime,
) -> Result<Vec<PurgedRow>, BantoError> {
    let mut marked = Vec::new();
    loop {
        let batch = service.begin_purge_expired(now).await?;
        assert!(batch.len() as i64 <= PURGE_BATCH);
        if batch.is_empty() {
            return Ok(marked);
        }
        marked.extend(batch);
    }
}

/// More expired rows than one statement marks, and two purges at once:
/// no error, every row marked, each reported by exactly one of them.
#[tokio::test]
async fn expired_rows_are_purged_in_batches_and_two_purges_do_not_collide() {
    let fx = fixture().await;
    let count = PURGE_BATCH as usize * 2 + 30;
    let entries: Vec<TrashEntry> = (0..count).map(|n| entry(n, "row")).collect();
    put(&fx.pool, "items", &entries).await;
    put(&fx.pool, "items", &[entry("fresh", "row")]).await;
    sqlx::query(
        "UPDATE trash SET deleted_at = '2020-01-01T00:00:00Z' WHERE resource_id <> 'fresh'",
    )
    .execute(&fx.pool)
    .await
    .unwrap();
    // A fixed clock (2020-03-01T00:00:00Z), so the test does not depend on
    // the machine's: past the old rows' period, before the fresh row's.
    let now = at(1_583_020_800);

    let (first, second) = tokio::join!(
        tokio::spawn(mark_all_expired(fx.service.clone(), now)),
        tokio::spawn(mark_all_expired(fx.service.clone(), now)),
    );
    let mut marked = first.unwrap().expect("first purge");
    marked.extend(second.unwrap().expect("second purge"));
    let ids: Vec<i64> = marked.iter().map(|row| row.id).collect();
    let distinct_ids: HashSet<i64> = ids.iter().copied().collect();
    assert_eq!(marked.len(), count);
    assert_eq!(distinct_ids.len(), count);
    assert_eq!(fx.service.pending_purges().await.unwrap().len(), count);

    // Finishing in chunks, too.
    assert_eq!(
        fx.service.finish_purge(&ids, after_grace()).await.unwrap(),
        count as u64
    );
    assert_eq!(stored(&fx.pool).await, [pair("items", "fresh")]);
}

fn filter(field: &str, op: FilterOp, value: serde_json::Value) -> FilterState {
    FilterState {
        field: field.to_string(),
        op,
        value,
    }
}

#[tokio::test]
async fn the_list_pages_sorts_searches_names_and_narrows_by_resource() {
    let fx = fixture().await;
    let items = put(
        &fx.pool,
        "items",
        &[entry(1, "Blue widget"), entry(2, "Red gadget")],
    )
    .await;
    let order = put(&fx.pool, "orders", &[entry(1, "Widget order")]).await[0];
    set_deleted_at(&fx.pool, items[0], "2026-01-01T00:00:00Z").await;
    set_deleted_at(&fx.pool, order, "2026-01-02T00:00:00Z").await;
    set_deleted_at(&fx.pool, items[1], "2026-01-03T00:00:00Z").await;
    let titles = |result: &ListResult<TrashListItem>| -> Vec<String> {
        result.rows.iter().map(|row| row.title.clone()).collect()
    };
    let newest_first = vec![SortState {
        field: "deletedAt".to_string(),
        direction: SortDirection::Desc,
    }];

    let all = fx
        .service
        .list(ListParams {
            sort: newest_first.clone(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(all.total_count, 3);
    assert_eq!(titles(&all), ["Red gadget", "Widget order", "Blue widget"]);
    assert_eq!(all.rows[0].id, items[1]);
    assert_eq!(all.rows[0].resource, "items");
    assert_eq!(all.rows[0].resource_id, "2");
    assert_eq!(all.rows[0].deleted_by.as_deref(), Some("alice"));

    let page = fx
        .service
        .list(ListParams {
            sort: newest_first.clone(),
            pagination: Some(Pagination {
                offset: 1,
                limit: 1,
            }),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(page.total_count, 3);
    assert_eq!(titles(&page), ["Widget order"]);

    // The quick search looks at the name, case-insensitively.
    let found = fx
        .service
        .list(ListParams {
            sort: newest_first.clone(),
            search: Some("WIDGET".to_string()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(found.total_count, 2);
    assert_eq!(titles(&found), ["Widget order", "Blue widget"]);

    let items_only = ListParams {
        sort: newest_first,
        filters: vec![filter("resource", FilterOp::Eq, json!("items"))],
        ..Default::default()
    };
    let narrowed = fx.service.list(items_only.clone()).await.unwrap();
    assert_eq!(titles(&narrowed), ["Red gadget", "Blue widget"]);

    // A row that is being purged is in no page and no count, with or without
    // a filter.
    fx.service
        .begin_purge(&[items[1]], marked_at())
        .await
        .unwrap();
    let narrowed = fx.service.list(items_only).await.unwrap();
    assert_eq!(narrowed.total_count, 1);
    assert_eq!(titles(&narrowed), ["Blue widget"]);
    let all = fx.service.list(ListParams::default()).await.unwrap();
    assert_eq!(all.total_count, 2);
}

/// The copy is in no list answer, cannot be searched, filtered or sorted on,
/// and is in no `Debug` text or error of this module.
#[tokio::test]
async fn the_copy_does_not_leak() {
    let fx = fixture().await;
    let id = put(&fx.pool, "items", &[entry(1, "Widget")]).await[0];

    // Stored, so the checks below are not vacuous.
    let text: String = sqlx::query_scalar("SELECT snapshot FROM trash")
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert!(text.contains(SECRET));

    let listed = fx.service.list(ListParams::default()).await.unwrap();
    let wire = serde_json::to_value(&listed).unwrap();
    assert!(!wire.to_string().contains(SECRET), "{wire}");
    let mut keys: Vec<&str> = wire["rows"][0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "deletedAt",
            "deletedBy",
            "id",
            "resource",
            "resourceId",
            "title"
        ]
    );
    assert!(!format!("{listed:?}").contains(SECRET));

    // A word that is only in the copy finds nothing.
    let found = fx
        .service
        .list(ListParams {
            search: Some(SECRET.to_string()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(found.total_count, 0);
    // The column is not a list field: a filter on it is a bad request.
    let refused = fx
        .service
        .list(ListParams {
            filters: vec![filter("snapshot", FilterOp::Contains, json!(SECRET))],
            ..Default::default()
        })
        .await;
    assert!(
        matches!(refused, Err(BantoError::BadRequest(_))),
        "{refused:?}"
    );

    assert!(!format!("{:?}", entry(1, "Widget")).contains(SECRET));
    let mut tx = fx.pool.begin().await.unwrap();
    let rows = take_on_sqlite(&mut tx, "items", &[id]).await.unwrap();
    assert!(rows[0].snapshot.to_string().contains(SECRET));
    assert!(!format!("{rows:?}").contains(SECRET));
    drop(tx);

    // A copy that is no longer JSON (hand-edited) is an error that names the
    // row and not its text; the row stays.
    sqlx::query("UPDATE trash SET snapshot = ?")
        .bind(format!("{SECRET} is not json"))
        .execute(&fx.pool)
        .await
        .unwrap();
    let mut tx = fx.pool.begin().await.unwrap();
    let err = take_on_sqlite(&mut tx, "items", &[id])
        .await
        .expect_err("not JSON");
    assert!(matches!(err, BantoError::Storage(_)), "{err:?}");
    assert!(!format!("{err} {err:?}").contains(SECRET), "{err:?}");
    tx.commit().await.unwrap();
    assert_eq!(stored(&fx.pool).await.len(), 1);

    // The first step of a purge removes the copy from the database.
    let marked = fx.service.begin_purge(&[id], marked_at()).await.unwrap();
    assert!(!format!("{marked:?}").contains(SECRET));
    let left: String =
        sqlx::query_scalar("SELECT snapshot || title || COALESCE(deleted_by, '') FROM trash")
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert_eq!(left, "");
}

/// `holds` answers for the record, not the trash id: while the row waits,
/// while it is being purged, and not once it was restored or finished - and
/// only for that resource and that id.
#[tokio::test]
async fn holds_is_true_while_the_record_waits_or_is_being_purged() {
    let f = fixture().await;
    let ids = put(&f.pool, "items", &[entry(7, "seven"), entry(8, "eight")]).await;
    assert!(f.service.holds("items", "7").await.unwrap());
    assert!(f.service.holds("items", "8").await.unwrap());
    assert!(!f.service.holds("items", "9").await.unwrap());
    assert!(
        !f.service.holds("orders", "7").await.unwrap(),
        "same id, other resource"
    );
    assert!(
        !f.service.holds("items", "07").await.unwrap(),
        "the text as stored"
    );

    // Restored: not held any more.
    take(f.pool.clone(), "items", vec![ids[0]]).await.unwrap();
    assert!(!f.service.holds("items", "7").await.unwrap());

    // Being purged: still held, until the row itself goes.
    f.service.begin_purge(&[ids[1]], marked_at()).await.unwrap();
    assert!(f.service.holds("items", "8").await.unwrap());
    assert_eq!(
        f.service
            .finish_purge(&[ids[1]], after_grace())
            .await
            .unwrap(),
        1
    );
    assert!(!f.service.holds("items", "8").await.unwrap());
}

/// A database without the table is an error, never "not in the trash".
#[tokio::test]
async fn holds_is_an_error_when_the_table_cannot_be_read() {
    let f = fixture().await;
    sqlx::query("DROP TABLE trash")
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(matches!(
        f.service.holds("items", "1").await,
        Err(BantoError::Storage(_))
    ));
}

/// #1357: the name is folded in the quick search and in `contains` /
/// `startsWith` once `with_folded_search` asks for it; count and pages agree.
#[tokio::test]
async fn with_folded_search_the_name_is_searched_with_kana_and_width_folded() {
    let fx = fixture().await;
    let service = fx.service.clone().with_folded_search();
    put(
        &fx.pool,
        "items",
        &[
            entry(1, "アブラ 缶"),
            entry(2, "ｱﾌﾞﾗ 袋"),
            entry(3, "あぶら 瓶"),
            entry(4, "Ａ１ 部品"),
            entry(5, "a1 部品"),
            entry(6, "Tea"),
        ],
    )
    .await;
    for (terms, expected) in [(["ｱﾌﾞﾗ", "あぶら"], 3), (["Ａ１", "a1"], 2)] {
        for term in terms {
            for params in [
                ListParams {
                    search: Some(term.to_string()),
                    ..Default::default()
                },
                ListParams {
                    filters: vec![filter("title", FilterOp::Contains, json!(term))],
                    ..Default::default()
                },
                ListParams {
                    filters: vec![filter("title", FilterOp::StartsWith, json!(term))],
                    ..Default::default()
                },
            ] {
                let found = service.list(params.clone()).await.unwrap();
                assert_eq!(found.total_count, expected, "{term} {params:?}");
                let page = service
                    .list(ListParams {
                        pagination: Some(banto_core::Pagination {
                            offset: 1,
                            limit: 1,
                        }),
                        ..params
                    })
                    .await
                    .unwrap();
                assert_eq!(page.total_count, expected, "{term}");
                assert_eq!(page.rows.len(), 1, "{term}");
            }
        }
    }
}

/// #1357: the default is the search as it was, also on a pool the application
/// built itself without `banto_fold`; asking for the folded one there is an
/// error, not an empty list.
#[tokio::test]
async fn the_default_search_needs_no_function_and_does_not_fold() {
    let fx = fixture().await;
    put(
        &fx.pool,
        "items",
        &[entry(1, "アブラ Tea"), entry(2, "ｱﾌﾞﾗ")],
    )
    .await;
    let own = sqlx::sqlite::SqlitePoolOptions::new()
        .connect_with(
            sqlx::sqlite::SqliteConnectOptions::new().filename(fx._dir.path().join("trash.db")),
        )
        .await
        .unwrap();
    let service = TrashService::new(Db::Sqlite(own));
    let by_search = |term: &str| ListParams {
        search: Some(term.to_string()),
        ..Default::default()
    };
    for (term, expected) in [("アブラ", 1), ("tea", 1), ("あぶら", 0)] {
        let by_filter = ListParams {
            filters: vec![filter("title", FilterOp::Contains, json!(term))],
            ..Default::default()
        };
        for params in [by_search(term), by_filter] {
            let found = service.list(params).await.unwrap();
            assert_eq!(found.total_count, expected, "{term}");
        }
    }
    assert!(service
        .with_folded_search()
        .list(by_search("アブラ"))
        .await
        .is_err());
}
