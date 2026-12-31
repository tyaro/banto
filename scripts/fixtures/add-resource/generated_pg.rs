//! The generated resources on a real PostgreSQL server (Issue #1361; the bulk
//! update of Issue #1362 at the end).
//!
//! The tests `pnpm banto add resource` writes run on SQLite. CI
//! (`template-acceptance.yml`, "Generate resource → check") copies this file to
//! `core/tests/` of the generated copy, where `memos` and `gauges`
//! (`memos.json` / `gauges.json` next to this file) exist, and runs it against
//! an empty database. It does not compile in the template itself.
//!
//! No skip without `BANTO_TEST_PG_URL`: this file is only ever run where a
//! server is meant to be there.
#![cfg(feature = "postgres")]

use admin_template_core::gauges::{GaugeInput, GaugesService};
use admin_template_core::memos::{
    memo_bulk_update_audit_rows, BulkUpdateRequest, Memo, MemoInput, MemosService,
};
use banto_core::{BantoError, FilterOp, FilterState, ListParams};

/// The optional field that is renamed in a copy.
const RENAMED: &str = "dueOn";

fn full(subject: &str) -> MemoInput {
    MemoInput {
        subject: subject.to_string(),
        body: "1 行目\n2 行目 '\"%_".to_string(),
        priority: 3,
        pages: Some(9_007_199_254_740_991),
        pinned: true,
        written_on: Some("2031-02-03".to_string()),
        due_on: Some("2031-12-31".to_string()),
        version: None,
    }
}

/// The optional fields left empty.
fn sparse(subject: &str) -> MemoInput {
    MemoInput {
        body: String::new(),
        pages: None,
        pinned: false,
        due_on: None,
        ..full(subject)
    }
}

/// `(id, resource_id, title, deleted_by, snapshot)` of every copy.
type Copy = (i64, String, String, Option<String>, String);

async fn copies(pool: &sqlx::PgPool, resource: &str) -> Vec<Copy> {
    sqlx::query_as(
        "SELECT id, resource_id, title, deleted_by, snapshot FROM trash \
         WHERE resource = $1 ORDER BY id",
    )
    .bind(resource)
    .fetch_all(pool)
    .await
    .expect("read the trash")
}

async fn ids(memos: &MemosService) -> Vec<i64> {
    let mut ids: Vec<i64> = memos
        .list(ListParams::default())
        .await
        .expect("list")
        .rows
        .iter()
        .map(|row| row.id)
        .collect();
    ids.sort_unstable();
    ids
}

async fn to_trash(memos: &MemosService, row: &Memo) -> i64 {
    let deleted = memos
        .delete_as(row.id, Some(row.version), Some("pg"))
        .await
        .expect("delete to the trash");
    assert_eq!(&deleted.row, row);
    deleted.trash_id.expect("a trash id")
}

fn not_in_trash(result: Result<Vec<Memo>, BantoError>) {
    match result {
        Err(BantoError::NotFound { resource, .. }) if resource == "trash" => {}
        other => panic!("expected NotFound in the trash, got {other:?}"),
    }
}

fn bulk_request(items: &[(i64, i64)], changes: serde_json::Value) -> BulkUpdateRequest {
    let items: Vec<serde_json::Value> = items
        .iter()
        .map(|&(id, version)| serde_json::json!({ "id": id, "version": version }))
        .collect();
    BulkUpdateRequest::from_value(
        serde_json::json!({ "kind": "ids", "items": items, "changes": changes }),
    )
    .expect("a well-formed request")
}

/// One test: the parts share the database, and each leaves what the next one
/// counts on. The bulk update (`bulkEdit`) of `memos` is the last part.
#[tokio::test]
async fn generated_resources_round_trip_through_the_trash_on_postgres() {
    let url = std::env::var("BANTO_TEST_PG_URL").expect("BANTO_TEST_PG_URL");
    let db = admin_template_core::db::init_db_from_target(&url)
        .await
        .expect("migrate the empty database");
    let pool = db.as_postgres().expect("a PostgreSQL handle");
    let memos = MemosService::new(db.clone()).with_trash();

    // --- create / update / a stale version ------------------------------------
    let first = memos.create(full("全部の欄")).await.expect("create");
    let first = memos
        .update(
            first.id,
            MemoInput {
                version: Some(first.version),
                ..full("全部の欄 2")
            },
        )
        .await
        .expect("update");
    assert_eq!(first.version, 2);
    let second = memos.create(sparse("空の欄")).await.expect("create");
    assert_eq!((second.pages, second.due_on.as_deref()), (None, None));
    let stale = memos.delete_as(first.id, Some(1), Some("pg")).await;
    assert!(
        matches!(stale, Err(BantoError::Conflict { .. })),
        "{stale:?}"
    );
    let missing = memos.delete_as(i64::MAX, None, Some("pg")).await;
    assert!(
        matches!(missing, Err(BantoError::NotFound { .. })),
        "{missing:?}"
    );
    assert!(copies(pool, "memos").await.is_empty());

    // --- delete -> restore, one row then both ---------------------------------
    let trash_id = to_trash(&memos, &first).await;
    assert!(memos.get(first.id).await.is_err());
    let rows = copies(pool, "memos").await;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].0, rows[0].1.as_str(), rows[0].2.as_str()),
        (trash_id, first.id.to_string().as_str(), "全部の欄 2")
    );
    assert_eq!(rows[0].3.as_deref(), Some("pg"));
    assert_eq!(
        memos.restore(&[trash_id]).await.expect("restore"),
        [first.clone()]
    );
    // Read back from the table: id, version, dates and every value.
    assert_eq!(memos.get(first.id).await.expect("restored"), first);
    not_in_trash(memos.restore(&[trash_id]).await);

    let trash_ids = [
        to_trash(&memos, &second).await,
        to_trash(&memos, &first).await,
    ];
    assert!(trash_ids[0] < trash_ids[1]);
    // In the order asked, not in the order of the trash ids.
    assert_eq!(
        memos
            .restore(&[trash_ids[1], trash_ids[0]])
            .await
            .expect("restore both"),
        [first.clone(), second.clone()]
    );
    assert_eq!(memos.get(second.id).await.expect("restored"), second);
    assert!(copies(pool, "memos").await.is_empty());

    // The identity sequence is past the restored ids.
    let third = memos.create(full("後から")).await.expect("create");
    assert!(third.id > second.id, "{} {}", third.id, second.id);

    // --- a failure part way restores nothing ----------------------------------
    let trash_ids = [
        to_trash(&memos, &first).await,
        to_trash(&memos, &second).await,
    ];
    let before = copies(pool, "memos").await;
    not_in_trash(memos.restore(&[trash_ids[0], i64::MAX]).await);
    assert_eq!(ids(&memos).await, [third.id]);

    // The second row's id is taken, after the first row went back.
    sqlx::query("UPDATE memos SET id = $1 WHERE id = $2")
        .bind(second.id)
        .bind(third.id)
        .execute(pool)
        .await
        .expect("take the id");
    match memos.restore(&trash_ids).await {
        Err(BantoError::Conflict { current: None, .. }) => {}
        other => panic!("expected a conflict, got {other:?}"),
    }
    assert_eq!(ids(&memos).await, [second.id], "nothing came back");
    assert_eq!(copies(pool, "memos").await, before);
    sqlx::query("UPDATE memos SET id = $1 WHERE id = $2")
        .bind(third.id)
        .bind(second.id)
        .execute(pool)
        .await
        .expect("free the id");

    // The second copy has a field today's row does not (an optional one renamed).
    let original = &before[1].4;
    let mut copy: serde_json::Value = serde_json::from_str(original).expect("json");
    let fields = copy.as_object_mut().expect("an object");
    let value = fields.remove(RENAMED).expect("the field is in the copy");
    fields.insert(format!("__{RENAMED}"), value);
    let set_snapshot = |text: String| async move {
        sqlx::query("UPDATE trash SET snapshot = $1 WHERE id = $2")
            .bind(text)
            .bind(trash_ids[1])
            .execute(pool)
            .await
            .expect("write the copy");
    };
    set_snapshot(copy.to_string()).await;
    let renamed = copies(pool, "memos").await;
    assert_ne!(renamed, before);
    match memos.restore(&trash_ids).await {
        Err(BantoError::Validation { field_errors }) => {
            assert_eq!(field_errors[0].field, "trashIds");
        }
        other => panic!("expected a validation error, got {other:?}"),
    }
    assert_eq!(ids(&memos).await, [third.id], "nothing came back");
    assert_eq!(copies(pool, "memos").await, renamed);
    set_snapshot(original.clone()).await;
    assert_eq!(
        memos.restore(&trash_ids).await.expect("restore both"),
        [first.clone(), second.clone()]
    );

    // --- a copy the trash refuses rolls the delete back -----------------------
    sqlx::query(
        "INSERT INTO trash (resource, resource_id, title, snapshot, deleted_at) \
         VALUES ('memos', $1, 'in the way', '{}', '2031-01-01T00:00:00Z')",
    )
    .bind(first.id.to_string())
    .execute(pool)
    .await
    .expect("occupy the record");
    let refused = memos.delete_as(first.id, None, Some("pg")).await;
    assert!(
        matches!(refused, Err(BantoError::Storage(_))),
        "{refused:?}"
    );
    assert_eq!(memos.get(first.id).await.expect("kept"), first);
    assert_eq!(copies(pool, "memos").await.len(), 1);

    // --- `trash` with `machineTokens`, no `title` field -----------------------
    let gauges = GaugesService::new(db.clone()).with_trash();
    let gauge = gauges
        .create(GaugeInput {
            name: "計器".to_string(),
            upper_limit: None,
            upper_limit_before: Some(7),
            checked_on: Some("2031-02-03".to_string()),
            version: None,
        })
        .await
        .expect("create");
    let trash_id = gauges
        .delete_as(gauge.id, None, None)
        .await
        .expect("delete")
        .trash_id
        .expect("a trash id");
    let rows = copies(pool, "gauges").await;
    assert_eq!(
        (rows[0].2.clone(), rows[0].3.clone()),
        (gauge.id.to_string(), None)
    );
    // Another resource's copy is not this one's to restore.
    not_in_trash(memos.restore(&[trash_id]).await);
    assert_eq!(
        gauges.restore(&[trash_id]).await.expect("restore"),
        [gauge.clone()]
    );
    assert_eq!(gauges.get(gauge.id).await.expect("restored"), gauge);

    // --- the bulk update (`bulkEdit`, #1362) ----------------------------------
    let a = memos.create(full("一括 A")).await.expect("create");
    let b = memos.create(full("一括 B")).await.expect("create");
    let c = memos.create(sparse("一括 C")).await.expect("create");
    // Every kind of column at once: a value for the required ones, `null` to
    // empty the optional number and date. The rows are named in the other
    // order than their ids (the lock order is the ids').
    let changes = serde_json::json!({
        "body": "  まとめて '\"%_  ",
        "priority": 5,
        "pages": null,
        "pinned": false,
        "writtenOn": "2031-04-05",
        "dueOn": null,
    });
    let updated = memos
        .bulk_update(&bulk_request(
            &[(c.id, 1), (b.id, 1), (a.id, 1)],
            changes.clone(),
        ))
        .await
        .expect("bulk update");
    assert_eq!(updated.unchanged, 0);
    let changed: Vec<i64> = updated.changed.iter().map(|(_, after)| after.id).collect();
    assert_eq!(changed, [a.id, b.id, c.id]);
    for (before, after) in &updated.changed {
        // The subject is not in the request: it stays, like the id.
        let expected = Memo {
            body: "まとめて '\"%_".to_string(),
            priority: 5,
            pages: None,
            pinned: false,
            written_on: "2031-04-05".to_string(),
            due_on: None,
            version: before.version + 1,
            updated_at: after.updated_at.clone(),
            ..before.clone()
        };
        assert_eq!(after, &expected);
        // Read back from the table.
        assert_eq!(&memos.get(after.id).await.expect("get"), after);
    }
    assert_eq!(memo_bulk_update_audit_rows(&updated).len(), 3);

    // The same values again: no row is written, no version moves.
    let all = [(a.id, 2), (b.id, 2), (c.id, 2)];
    let again = memos
        .bulk_update(&bulk_request(&all, changes))
        .await
        .expect("bulk update");
    assert_eq!((again.changed.len(), again.unchanged), (0, 3));
    assert_eq!(memos.get(a.id).await.expect("get").version, 2);

    // A stale version on the last row, a row that is gone, a row in the trash
    // and a broken rule: nothing changes.
    let priority = serde_json::json!({ "priority": 4 });
    let trashed = memos.create(sparse("一括 ごみ箱")).await.expect("create");
    to_trash(&memos, &trashed).await;
    match memos
        .bulk_update(&bulk_request(&[(a.id, 2), (c.id, 1)], priority.clone()))
        .await
    {
        Err(BantoError::Conflict {
            current: Some(current),
            ..
        }) => {
            assert_eq!(current["id"], c.id);
            assert_eq!(current["version"], 2);
        }
        other => panic!("expected a conflict with the current row, got {other:?}"),
    }
    for gone in [i64::MAX, trashed.id] {
        let missing = memos
            .bulk_update(&bulk_request(&[(a.id, 2), (gone, 1)], priority.clone()))
            .await;
        assert!(
            matches!(missing, Err(BantoError::Conflict { current: None, .. })),
            "{missing:?}"
        );
    }
    match memos
        .bulk_update(&bulk_request(&all, serde_json::json!({ "priority": 6 })))
        .await
    {
        Err(BantoError::Validation { field_errors }) => {
            assert_eq!(field_errors[0].field, "priority");
        }
        other => panic!("expected a validation error, got {other:?}"),
    }
    for (id, _) in all {
        let row = memos.get(id).await.expect("get");
        assert_eq!((row.priority, row.version), (5, 2));
    }

    // Only the rows that differ are written.
    let pinned = memos
        .update(
            b.id,
            MemoInput {
                pinned: true,
                pages: None,
                due_on: None,
                body: "まとめて '\"%_".to_string(),
                priority: 5,
                written_on: Some("2031-04-05".to_string()),
                version: Some(2),
                ..full("一括 B")
            },
        )
        .await
        .expect("update");
    assert_eq!((pinned.pinned, pinned.version), (true, 3));
    let updated = memos
        .bulk_update(&bulk_request(
            &[(a.id, 2), (b.id, 3), (c.id, 2)],
            serde_json::json!({ "pinned": true }),
        ))
        .await
        .expect("bulk update");
    assert_eq!(updated.unchanged, 1);
    let changed: Vec<i64> = updated.changed.iter().map(|(_, after)| after.id).collect();
    assert_eq!(changed, [a.id, c.id]);
    assert_eq!(memos.get(b.id).await.expect("get").version, 3);

    // --- more rows than one statement carries (500) ----------------------------
    let mut many: Vec<i64> = Vec::with_capacity(600);
    for n in 0..600 {
        let row = memos.create(sparse(&format!("多数 {n}"))).await;
        many.push(row.expect("create").id);
    }
    many.sort_unstable();
    // `(priority, version)` of the rows, each distinct pair once.
    let state = || async {
        sqlx::query_as::<_, (i64, i64)>(
            "SELECT DISTINCT priority, version FROM memos WHERE id = ANY($1) ORDER BY 1, 2",
        )
        .bind(&many)
        .fetch_all(pool)
        .await
        .expect("read the rows")
    };
    assert_eq!(state().await, [(3, 1)]);

    // The write of the second statement fails: the first one is undone too.
    let last = many[599];
    // DDL takes no bind parameters; `last` is an integer.
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "ALTER TABLE memos ADD CONSTRAINT refuse_last CHECK (id <> {last} OR priority <> 4)"
    )))
    .execute(pool)
    .await
    .expect("add the constraint");
    let forward: Vec<(i64, i64)> = many.iter().map(|&id| (id, 1)).collect();
    let refused = memos
        .bulk_update(&bulk_request(&forward, priority.clone()))
        .await;
    assert!(
        matches!(refused, Err(BantoError::Storage(_))),
        "{refused:?}"
    );
    assert_eq!(state().await, [(3, 1)], "nothing was written");
    sqlx::query("ALTER TABLE memos DROP CONSTRAINT refuse_last")
        .execute(pool)
        .await
        .expect("drop the constraint");

    // Two requests at the same time name the rows in opposite orders. Both lock
    // in the order of the ids, so one waits for the other and is then refused
    // as a whole; locking in the order of the request could end in a deadlock
    // (a `Storage` error).
    for round in 1..=4_i64 {
        let ascending: Vec<(i64, i64)> = many.iter().map(|&id| (id, round)).collect();
        let descending: Vec<(i64, i64)> = ascending.iter().rev().copied().collect();
        // Neither value is the one the rows have: the odd and the even rounds
        // write from different pairs.
        let (up, down) = if round % 2 == 1 { (1, 2) } else { (4, 5) };
        let up_request = bulk_request(&ascending, serde_json::json!({ "priority": up }));
        let down_request = bulk_request(&descending, serde_json::json!({ "priority": down }));
        let (first, second) = tokio::join!(
            memos.bulk_update(&up_request),
            memos.bulk_update(&down_request)
        );
        let (winner, value) = match (first, second) {
            (Ok(updated), Err(BantoError::Conflict { .. })) => (updated, up),
            (Err(BantoError::Conflict { .. }), Ok(updated)) => (updated, down),
            (first, second) => panic!(
                "exactly one must win and the other be a conflict: {:?} / {:?}",
                first.map(|updated| updated.changed.len()),
                second.map(|updated| updated.changed.len())
            ),
        };
        assert_eq!((winner.changed.len(), winner.unchanged), (600, 0));
        assert_eq!(state().await, [(value, round + 1)]);
    }

    // --- the search ignores spelling variants (#1357) --------------------------
    // `subject` is a text field without `"searchFold": false`: half-width kana
    // and full-width letters are found by the other spellings.
    let folded = memos.create(sparse("ｱﾌﾞﾗ ＺＱ")).await.expect("create");
    for term in ["あぶら", "アブラ", "ｱﾌﾞﾗ", "zq", "ＺＱ"] {
        let by_search = ListParams {
            search: Some(term.to_string()),
            ..Default::default()
        };
        let by_filter = ListParams {
            filters: vec![FilterState {
                field: "subject".to_string(),
                op: FilterOp::Contains,
                value: serde_json::json!(term),
            }],
            ..Default::default()
        };
        for params in [by_search, by_filter] {
            let listed = memos.list(params).await.expect("search");
            assert_eq!(listed.rows, std::slice::from_ref(&folded), "{term}");
        }
    }
}
