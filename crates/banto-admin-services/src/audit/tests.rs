use super::*;
use banto_core::{FilterOp, FilterState, Pagination, SortDirection, SortState};
use serde_json::json;
use sqlx::Row;

/// An in-memory SQLite handle with the `audit_log` table + indexes
/// created inline. This crate owns no migrations (conventions §11: table
/// definitions belong to the app); the DDL below MUST be kept in sync
/// with `apps/admin-template/core/migrations-sqlite/0005_audit_log.sql`.
/// Same pattern `banto-attachments` uses to avoid a backwards dependency
/// on the app crate's `db::migrate_memory` (conventions §"逆依存禁止").
async fn service() -> AuditLogService {
    let db = Db::connect_sqlite_memory()
        .await
        .expect("connect in-memory sqlite");
    let pool = db
        .as_sqlite()
        .expect("service tests run on a SQLite handle");
    sqlx::query(
        "CREATE TABLE audit_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ts TEXT NOT NULL DEFAULT (datetime('now')),
                actor_username TEXT,
                actor_id INTEGER,
                actor_role TEXT,
                actor_kind TEXT,
                actor_uid TEXT,
                action TEXT NOT NULL,
                resource TEXT NOT NULL,
                entity_id TEXT,
                detail TEXT,
                origin TEXT NOT NULL,
                result TEXT NOT NULL DEFAULT 'ok'
            )",
    )
    .execute(pool)
    .await
    .expect("create audit_log table");
    // `prune`/`list_as_of` keep the deletion epoch in `settings`
    // (Issue #248 review); MUST match `0002_settings.sql`.
    sqlx::query("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        .execute(pool)
        .await
        .expect("create settings table");
    sqlx::query("CREATE INDEX idx_audit_log_ts ON audit_log(ts)")
        .execute(pool)
        .await
        .expect("create ts index");
    sqlx::query("CREATE INDEX idx_audit_log_actor ON audit_log(actor_username)")
        .execute(pool)
        .await
        .expect("create actor index");
    sqlx::query("CREATE INDEX idx_audit_log_resource ON audit_log(resource, entity_id)")
        .execute(pool)
        .await
        .expect("create resource index");
    // Mirrors migration 0010 without making this shared crate depend on
    // the app's migration files (conventions §4, §11). When changing these
    // expressions, update migrations-sqlite/0010_audit_record_scope.sql
    // and exercise the app's migrated schema in REST tests too.
    sqlx::query("ALTER TABLE audit_log ADD COLUMN record_resource TEXT GENERATED ALWAYS AS (COALESCE(CASE WHEN json_valid(detail) THEN CASE WHEN json_type(detail, '$.parentResource') = 'text' AND json_type(detail, '$.parentId') = 'text' THEN CAST(json_extract(detail, '$.parentResource') AS TEXT) END END, resource)) VIRTUAL")
        .execute(pool).await.expect("add record_resource");
    sqlx::query("ALTER TABLE audit_log ADD COLUMN record_id TEXT GENERATED ALWAYS AS (COALESCE(CASE WHEN json_valid(detail) THEN CASE WHEN json_type(detail, '$.parentResource') = 'text' AND json_type(detail, '$.parentId') = 'text' THEN CAST(json_extract(detail, '$.parentId') AS TEXT) END END, entity_id)) VIRTUAL")
        .execute(pool).await.expect("add record_id");
    sqlx::query("CREATE INDEX idx_audit_log_record_scope ON audit_log(record_resource, record_id)")
        .execute(pool)
        .await
        .expect("create record scope index");
    add_pending_id(pool).await;
    AuditLogService::new(db)
}

/// The spool's column (ADR-0019); MUST match
/// `apps/admin-template/core/migrations-sqlite/0008_audit_log_pending_id.sql`.
async fn add_pending_id(pool: &sqlx::SqlitePool) {
    sqlx::query("ALTER TABLE audit_log ADD COLUMN pending_id TEXT")
        .execute(pool)
        .await
        .expect("add pending_id");
    sqlx::query("CREATE UNIQUE INDEX idx_audit_log_pending_id ON audit_log(pending_id)")
        .execute(pool)
        .await
        .expect("create pending_id index");
}

fn sample_entry<'a>(action: &'a str, resource: &'a str, actor: &'a str) -> AuditEntry<'a> {
    AuditEntry {
        actor_username: Some(actor),
        actor_id: None,
        actor_role: Some("admin"),
        actor_kind: None,
        actor_uid: None,
        action,
        resource,
        entity_id: Some("1"),
        detail: Some(json!({ "name": "Widget" })),
        origin: "rest",
        result: "ok",
    }
}

#[tokio::test]
async fn record_then_list_round_trips() {
    let svc = service().await;
    svc.try_record(sample_entry("create", "items", "admin"))
        .await
        .expect("try_record should succeed");

    let result = svc
        .list(ListParams::default())
        .await
        .expect("list should succeed");
    assert_eq!(result.total_count, 1);
    assert_eq!(result.rows.len(), 1);
    let row = &result.rows[0];
    assert_eq!(row.actor_username.as_deref(), Some("admin"));
    assert_eq!(row.actor_role.as_deref(), Some("admin"));
    assert_eq!(row.action, "create");
    assert_eq!(row.resource, "items");
    assert_eq!(row.entity_id.as_deref(), Some("1"));
    assert_eq!(row.origin, "rest");
    assert_eq!(row.result, "ok");
    let detail: serde_json::Value =
        serde_json::from_str(row.detail.as_deref().expect("detail should be set")).unwrap();
    assert_eq!(detail, json!({ "name": "Widget" }));
    assert!(!row.ts.is_empty());
}

#[tokio::test]
async fn record_with_no_actor_stores_null_actor_columns() {
    let svc = service().await;
    svc.try_record(AuditEntry {
        actor_username: None,
        actor_id: None,
        actor_role: None,
        actor_kind: None,
        actor_uid: None,
        action: "login_failed",
        resource: "auth",
        entity_id: None,
        detail: None,
        origin: "rest",
        result: "failed",
    })
    .await
    .expect("try_record should succeed");

    let result = svc.list(ListParams::default()).await.unwrap();
    assert_eq!(result.rows[0].actor_username, None);
    assert_eq!(result.rows[0].actor_role, None);
    assert_eq!(result.rows[0].detail, None);
}

/// `record` (the fire-and-forget entry point every REST/Tauri call site
/// actually uses) must not panic and must still persist a valid entry -
/// this is the "happy path" proof that it delegates to `try_record`
/// correctly, since its failure-swallowing behavior itself can't be
/// observed without a broken pool (not exercised here).
#[tokio::test]
async fn record_persists_like_try_record() {
    let svc = service().await;
    svc.record(sample_entry("delete", "users", "owner")).await;
    let result = svc.list(ListParams::default()).await.unwrap();
    assert_eq!(result.total_count, 1);
    assert_eq!(result.rows[0].action, "delete");
}

#[tokio::test]
async fn list_filters_by_resource_and_action() {
    let svc = service().await;
    svc.record(sample_entry("create", "items", "admin")).await;
    svc.record(sample_entry("create", "users", "admin")).await;
    svc.record(sample_entry("delete", "items", "admin")).await;

    let result = svc
        .list(ListParams {
            filters: vec![
                FilterState {
                    field: "resource".to_string(),
                    op: FilterOp::Eq,
                    value: json!("items"),
                },
                FilterState {
                    field: "action".to_string(),
                    op: FilterOp::Eq,
                    value: json!("create"),
                },
            ],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(result.total_count, 1);
    assert_eq!(result.rows[0].resource, "items");
    assert_eq!(result.rows[0].action, "create");
}

#[tokio::test]
async fn list_filters_by_actor_username() {
    let svc = service().await;
    svc.record(sample_entry("create", "items", "alice")).await;
    svc.record(sample_entry("create", "items", "bob")).await;

    let result = svc
        .list(ListParams {
            filters: vec![FilterState {
                field: "actorUsername".to_string(),
                op: FilterOp::Eq,
                value: json!("bob"),
            }],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(result.total_count, 1);
    assert_eq!(result.rows[0].actor_username.as_deref(), Some("bob"));
}

#[tokio::test]
async fn list_sorts_and_paginates() {
    let svc = service().await;
    for action in ["a", "b", "c"] {
        svc.record(sample_entry(action, "items", "admin")).await;
    }

    let result = svc
        .list(ListParams {
            sort: vec![SortState {
                field: "id".to_string(),
                direction: SortDirection::Desc,
            }],
            pagination: Some(Pagination {
                offset: 0,
                limit: 1,
            }),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(result.total_count, 3);
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0].action, "c"); // most recently inserted first
}

// --- prune (spec M14) ---------------------------------------------------

async fn seed_n(svc: &AuditLogService, n: usize) {
    for i in 0..n {
        svc.record(sample_entry("create", "items", "admin")).await;
        let _ = i;
    }
}

#[tokio::test]
async fn prune_with_both_none_is_a_no_op() {
    let svc = service().await;
    seed_n(&svc, 5).await;
    let deleted = svc.prune(None, None).await.unwrap();
    assert_eq!(deleted, 0);
    assert_eq!(
        svc.list(ListParams::default()).await.unwrap().total_count,
        5
    );
}

#[tokio::test]
async fn prune_by_row_count_keeps_the_newest_rows() {
    let svc = service().await;
    seed_n(&svc, 5).await;

    let deleted = svc.prune(None, Some(2)).await.unwrap();
    assert_eq!(deleted, 3);

    let remaining = svc.list(ListParams::default()).await.unwrap();
    assert_eq!(remaining.total_count, 2);
    // The two highest ids (most recently inserted) must survive.
    let mut ids: Vec<i64> = remaining.rows.iter().map(|r| r.id).collect();
    ids.sort();
    assert_eq!(ids, vec![4, 5]);
}

#[tokio::test]
async fn prune_by_row_count_is_a_no_op_when_under_the_limit() {
    let svc = service().await;
    seed_n(&svc, 3).await;
    let deleted = svc.prune(None, Some(100)).await.unwrap();
    assert_eq!(deleted, 0);
    assert_eq!(
        svc.list(ListParams::default()).await.unwrap().total_count,
        3
    );
}

#[tokio::test]
async fn prune_by_days_deletes_rows_older_than_the_cutoff() {
    let svc = service().await;
    seed_n(&svc, 2).await;
    // Directly backdate one row's `ts` past a 1-day retention window -
    // there is no clock injection in this service (unlike
    // `banto_server::auth`'s `AuthState`), so this is the simplest way
    // to exercise the days branch deterministically.
    sqlx::query("UPDATE audit_log SET ts = datetime('now', '-10 days') WHERE id = 1")
        .execute(
            svc.db
                .as_sqlite()
                .expect("service tests run on a SQLite handle"),
        )
        .await
        .unwrap();

    let deleted = svc.prune(Some(1), None).await.unwrap();
    assert_eq!(deleted, 1);
    let remaining = svc.list(ListParams::default()).await.unwrap();
    assert_eq!(remaining.total_count, 1);
    assert_eq!(remaining.rows[0].id, 2);
}

#[tokio::test]
async fn prune_treats_non_positive_values_as_unlimited() {
    let svc = service().await;
    seed_n(&svc, 5).await;
    let deleted = svc.prune(Some(0), Some(-1)).await.unwrap();
    assert_eq!(deleted, 0);
    assert_eq!(
        svc.list(ListParams::default()).await.unwrap().total_count,
        5
    );
}

// --- list_as_of: snapshot boundary (Issue #248) ----------------------------

fn page(offset: u64, limit: u64, sort: Vec<SortState>) -> ListParams {
    ListParams {
        pagination: Some(Pagination { offset, limit }),
        sort,
        ..Default::default()
    }
}

fn ts_desc() -> Vec<SortState> {
    vec![SortState {
        field: "ts".to_string(),
        direction: SortDirection::Desc,
    }]
}

fn ids(list: &AuditLogList) -> Vec<i64> {
    list.rows.iter().map(|r| r.id).collect()
}

#[tokio::test]
async fn record_history_filter_includes_related_audit_rows() {
    let svc = service().await;
    let mut direct = sample_entry("update", "items", "alice");
    direct.entity_id = Some("42");
    svc.try_record(direct).await.unwrap();

    let mut upload = sample_entry("create", "attachments", "alice");
    upload.entity_id = Some("101");
    upload.detail =
        Some(json!({ "parentResource": "items", "parentId": "42", "fileName": "a.txt" }));
    svc.try_record(upload).await.unwrap();

    let mut other_parent = sample_entry("create", "attachments", "alice");
    other_parent.entity_id = Some("102");
    other_parent.detail = Some(json!({ "parentResource": "items", "parentId": "420" }));
    svc.try_record(other_parent).await.unwrap();

    let mut delete = sample_entry("delete", "attachments", "alice");
    delete.entity_id = Some("101");
    delete.detail =
        Some(json!({ "parentResource": "items", "parentId": "42", "fileName": "a.txt" }));
    svc.try_record(delete).await.unwrap();

    let mut incomplete = sample_entry("create", "attachments", "alice");
    incomplete.entity_id = Some("42");
    incomplete.detail = Some(json!({ "parentResource": "items" }));
    svc.try_record(incomplete).await.unwrap();

    // A malformed legacy detail must not break the entire history read.
    sqlx::query("INSERT INTO audit_log (action, resource, entity_id, detail, origin) VALUES ('create', 'attachments', '42', 'not-json', 'rest')")
        .execute(svc.db.as_sqlite().unwrap())
        .await
        .unwrap();

    let params = ListParams {
        pagination: Some(Pagination {
            offset: 0,
            limit: 2,
        }),
        sort: vec![SortState {
            field: "id".into(),
            direction: SortDirection::Desc,
        }],
        filters: vec![
            FilterState {
                field: "recordResource".into(),
                op: FilterOp::Eq,
                value: json!("items"),
            },
            FilterState {
                field: "recordId".into(),
                op: FilterOp::Eq,
                value: json!("42"),
            },
        ],
        ..Default::default()
    };
    let first = svc.list_as_of(params.clone(), None).await.unwrap();
    assert_eq!(first.total_count, 3);
    assert_eq!(ids(&first), vec![4, 2]);
    assert_eq!(first.rows[0].resource, "attachments");
    assert_eq!(first.rows[0].entity_id.as_deref(), Some("101"));

    let second = svc
        .list_as_of(
            ListParams {
                pagination: Some(Pagination {
                    offset: 2,
                    limit: 2,
                }),
                ..params
            },
            Some(first.as_of_id),
        )
        .await
        .unwrap();
    assert_eq!(ids(&second), vec![1]);
    assert_eq!(second.total_count, 3);
}

#[tokio::test]
async fn record_scope_index_rejects_numeric_parent_and_handles_sort_only() {
    let svc = service().await;
    let mut related = sample_entry("create", "attachments", "alice");
    related.entity_id = Some("101");
    related.detail = Some(json!({ "parentResource": "items", "parentId": 42 }));
    svc.try_record(related).await.unwrap();
    let mut direct = sample_entry("update", "items", "alice");
    direct.entity_id = Some("42");
    svc.try_record(direct).await.unwrap();
    let mut fractional = sample_entry("create", "attachments", "alice");
    fractional.entity_id = Some("102");
    fractional.detail = Some(json!({ "parentResource": "items", "parentId": 42.5 }));
    svc.try_record(fractional).await.unwrap();

    let filters = vec![
        FilterState {
            field: "recordResource".into(),
            op: FilterOp::Eq,
            value: json!("items"),
        },
        FilterState {
            field: "recordId".into(),
            op: FilterOp::Eq,
            value: json!("42"),
        },
    ];
    let scoped = svc
        .list(ListParams {
            filters,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(scoped.total_count, 1);

    let sorted = svc
        .list(ListParams {
            sort: vec![SortState {
                field: "recordResource".into(),
                direction: SortDirection::Asc,
            }],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(sorted.total_count, 3);

    let contains = svc
        .list(ListParams {
            filters: vec![FilterState {
                field: "recordResource".into(),
                op: FilterOp::Contains,
                value: json!("tem"),
            }],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(contains.total_count, 1);

    let plan = sqlx::query(
        "EXPLAIN QUERY PLAN SELECT id FROM (SELECT * FROM audit_log WHERE id <= 1000) AS audit_log WHERE record_resource = 'items' AND record_id = '42'",
    )
    .fetch_all(svc.db.as_sqlite().unwrap())
    .await
    .unwrap();
    assert!(plan.iter().any(|row| {
        row.try_get::<String, _>("detail")
            .unwrap()
            .contains("idx_audit_log_record_scope")
    }));
}

/// Rows written between two block reads do not enter a pinned
/// generation: the second block continues the first one's set exactly
/// (no duplicate at the block edge), and its count is the first one's.
/// A new unbounded read (the viewer's "reload") sees the new rows.
#[tokio::test]
async fn list_as_of_pins_the_set_across_blocks() {
    let svc = service().await;
    seed_n(&svc, 5).await;

    let first = svc.list_as_of(page(0, 2, ts_desc()), None).await.unwrap();
    assert_eq!(first.as_of_id, 5, "an omitted boundary is the newest id");
    assert_eq!(first.total_count, 5);
    assert_eq!(ids(&first), vec![5, 4]);

    // Two entries recorded between the blocks.
    seed_n(&svc, 2).await;

    let second = svc
        .list_as_of(page(2, 2, ts_desc()), Some(first.as_of_id))
        .await
        .unwrap();
    let third = svc
        .list_as_of(page(4, 2, ts_desc()), Some(first.as_of_id))
        .await
        .unwrap();
    assert_eq!(second.as_of_id, 5, "the given boundary is echoed back");
    assert_eq!(second.total_count, 5, "the pinned set's count is unchanged");
    assert_eq!(ids(&second), vec![3, 2]);
    assert_eq!(ids(&third), vec![1]);

    let fresh = svc.list_as_of(page(0, 2, ts_desc()), None).await.unwrap();
    assert_eq!(fresh.as_of_id, 7);
    assert_eq!(fresh.total_count, 7);
    assert_eq!(ids(&fresh), vec![7, 6]);
}

/// Without the boundary the same interleaving duplicates a row at the
/// block edge - the failure `asOfId` exists to prevent (the "before"
/// half of the test above).
#[tokio::test]
async fn unbounded_blocks_shift_when_rows_are_added_between_them() {
    let svc = service().await;
    seed_n(&svc, 5).await;
    let first = svc.list(page(0, 2, ts_desc())).await.unwrap();
    seed_n(&svc, 2).await;
    let second = svc.list(page(2, 2, ts_desc())).await.unwrap();
    let first_ids: Vec<i64> = first.rows.iter().map(|r| r.id).collect();
    let second_ids: Vec<i64> = second.rows.iter().map(|r| r.id).collect();
    assert_eq!(first_ids, vec![5, 4]);
    assert_eq!(second_ids, vec![5, 4], "the edge rows come back again");
}

/// Omitting `as_of_id` keeps `list`'s old result: every row, the same
/// count, and on an empty table the boundary `0` (a boundary that holds
/// no row, never `null`).
#[tokio::test]
async fn list_as_of_without_a_boundary_matches_list() {
    let svc = service().await;
    let empty = svc.list_as_of(ListParams::default(), None).await.unwrap();
    assert_eq!(empty.as_of_id, 0);
    assert_eq!(empty.total_count, 0);
    assert!(empty.rows.is_empty());
    let pinned_empty = svc
        .list_as_of(ListParams::default(), Some(0))
        .await
        .unwrap();
    assert_eq!(pinned_empty.total_count, 0);

    svc.record(sample_entry("create", "items", "alice")).await;
    svc.record(sample_entry("delete", "users", "bob")).await;
    svc.record(sample_entry("create", "users", "alice")).await;

    let params = ListParams {
        sort: ts_desc(),
        filters: vec![FilterState {
            field: "actorUsername".to_string(),
            op: FilterOp::Eq,
            value: json!("alice"),
        }],
        ..Default::default()
    };
    let old = svc.list(params.clone()).await.unwrap();
    let new = svc.list_as_of(params, None).await.unwrap();
    assert_eq!(new.as_of_id, 3);
    assert_eq!(new.total_count, old.total_count);
    assert_eq!(new.rows, old.rows);
    assert_eq!(ids(&new), vec![3, 1]);
}

/// The boundary and the filters combine: the count is the filtered
/// count inside the boundary.
#[tokio::test]
async fn list_as_of_combines_with_filters() {
    let svc = service().await;
    svc.record(sample_entry("create", "items", "alice")).await;
    svc.record(sample_entry("create", "items", "bob")).await;
    svc.record(sample_entry("create", "items", "alice")).await;
    svc.record(sample_entry("create", "items", "alice")).await;

    let bounded = svc
        .list_as_of(
            ListParams {
                filters: vec![FilterState {
                    field: "actorUsername".to_string(),
                    op: FilterOp::Eq,
                    value: json!("alice"),
                }],
                ..Default::default()
            },
            Some(3),
        )
        .await
        .unwrap();
    assert_eq!(bounded.total_count, 2);
    assert_eq!(ids(&bounded), vec![1, 3]);
}

/// Rows sharing one `ts` (several entries within one second) keep one
/// order across `OFFSET` blocks: `ORDER BY ts DESC` ends with `id DESC`
/// (`column_map()` registers `id`, Issue #243), `ts ASC` with `id ASC`.
#[tokio::test]
async fn rows_with_the_same_ts_are_ordered_by_id_in_both_directions() {
    let svc = service().await;
    seed_n(&svc, 7).await;
    sqlx::query("UPDATE audit_log SET ts = '2026-09-29 12:00:00'")
        .execute(
            svc.db
                .as_sqlite()
                .expect("service tests run on a SQLite handle"),
        )
        .await
        .unwrap();

    for (direction, expected) in [
        (SortDirection::Desc, vec![7, 6, 5, 4, 3, 2, 1]),
        (SortDirection::Asc, vec![1, 2, 3, 4, 5, 6, 7]),
    ] {
        let sort = vec![SortState {
            field: "ts".to_string(),
            direction,
        }];
        let first = svc
            .list_as_of(page(0, 3, sort.clone()), None)
            .await
            .unwrap();
        let mut seen = ids(&first);
        for offset in [3, 6] {
            let block = svc
                .list_as_of(page(offset, 3, sort.clone()), Some(first.as_of_id))
                .await
                .unwrap();
            seen.extend(ids(&block));
        }
        assert_eq!(seen, expected, "{direction:?}");
    }
}

/// A prune inside a pinned boundary changes the pinned set's count -
/// the signal the viewer uses to expire the generation (the boundary
/// only covers additions).
#[tokio::test]
async fn a_prune_inside_the_boundary_changes_the_pinned_count() {
    let svc = service().await;
    seed_n(&svc, 5).await;
    let first = svc.list_as_of(page(0, 2, ts_desc()), None).await.unwrap();
    assert_eq!(first.total_count, 5);

    svc.prune(None, Some(3)).await.unwrap();
    let second = svc
        .list_as_of(page(2, 2, ts_desc()), Some(first.as_of_id))
        .await
        .unwrap();
    assert_eq!(second.total_count, 3);
}

// --- deletion epoch (Issue #248 review) -----------------------------------

fn pool_of(svc: &AuditLogService) -> &sqlx::SqlitePool {
    svc.db
        .as_sqlite()
        .expect("service tests run on a SQLite handle")
}

/// A late commit below the boundary (+1) and a prune of the same size
/// (-1) leave the pinned count unchanged while the set changed - the
/// block after the edge repeats a row. The deletion epoch still moves.
///
/// SQLite writes one at a time, so a row below the boundary cannot
/// commit late there; the late commit is simulated by inserting an
/// explicit lower id (the PostgreSQL smoke test reproduces it with real
/// transactions).
#[tokio::test]
async fn a_late_commit_offset_by_a_prune_keeps_the_count_but_moves_the_epoch() {
    let svc = service().await;
    seed_n(&svc, 5).await;
    // Id 4 "has not committed yet".
    sqlx::query("DELETE FROM audit_log WHERE id = 4")
        .execute(pool_of(&svc))
        .await
        .unwrap();

    let first = svc.list_as_of(page(0, 2, ts_desc()), None).await.unwrap();
    assert_eq!(ids(&first), vec![5, 3]);
    assert_eq!((first.as_of_id, first.total_count), (5, 4));

    // Id 4 commits, then another tab's unbounded read prunes to 4 rows.
    sqlx::query(
        "INSERT INTO audit_log (id, action, resource, origin) VALUES (4, 'create', 'items', 'rest')",
    )
    .execute(pool_of(&svc))
    .await
    .unwrap();
    assert_eq!(svc.prune(None, Some(4)).await.unwrap(), 1);

    let second = svc
        .list_as_of(page(2, 2, ts_desc()), Some(first.as_of_id))
        .await
        .unwrap();
    assert_eq!(
        second.total_count, first.total_count,
        "the count alone misses it"
    );
    assert_eq!(
        ids(&second),
        vec![3, 2],
        "row 3 comes back: the set shifted"
    );
    assert_ne!(
        second.deletion_epoch, first.deletion_epoch,
        "the deletion epoch catches it"
    );
}

/// The epoch starts at 0, advances once per prune that deleted rows
/// (both dimensions in one prune count once), and not for a prune that
/// deleted nothing. It is stored under `DELETION_EPOCH_KEY`.
#[tokio::test]
async fn deletion_epoch_uses_the_documented_settings_key() {
    let svc = service().await;
    seed_n(&svc, 5).await;
    let epoch = |svc: &AuditLogService| {
        let svc = svc.clone();
        async move {
            svc.list_as_of(ListParams::default(), None)
                .await
                .unwrap()
                .deletion_epoch
        }
    };
    assert_eq!(epoch(&svc).await, 0);

    assert_eq!(svc.prune(None, Some(100)).await.unwrap(), 0);
    assert_eq!(epoch(&svc).await, 0, "nothing deleted, no advance");

    sqlx::query("UPDATE audit_log SET ts = datetime('now', '-10 days') WHERE id = 1")
        .execute(pool_of(&svc))
        .await
        .unwrap();
    assert_eq!(svc.prune(Some(1), Some(3)).await.unwrap(), 2);
    assert_eq!(epoch(&svc).await, 1);
    let stored: String = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
        .bind(DELETION_EPOCH_KEY)
        .fetch_one(pool_of(&svc))
        .await
        .unwrap();
    assert_eq!(stored, "1");

    assert_eq!(svc.prune(None, Some(2)).await.unwrap(), 1);
    assert_eq!(epoch(&svc).await, 2);

    // A hand-edited value that is not a number restarts from 1 instead
    // of failing the prune.
    sqlx::query("UPDATE settings SET value = 'x' WHERE key = ?")
        .bind(DELETION_EPOCH_KEY)
        .execute(pool_of(&svc))
        .await
        .unwrap();
    assert_eq!(epoch(&svc).await, 0);
    assert_eq!(svc.prune(None, Some(1)).await.unwrap(), 1);
    assert_eq!(epoch(&svc).await, 1);
}

// --- spool (ADR-0019, tyaro/banto-industrial#437) -------------------------

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use std::path::Path;
use std::time::{Duration, Instant};

/// The `audit_log` DDL of `0005_audit_log.sql`, plus `0008`'s
/// `pending_id` when `pending_id` is set.
async fn create_audit_log(pool: &sqlx::SqlitePool, pending_id: bool) {
    sqlx::query(
        "CREATE TABLE audit_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ts TEXT NOT NULL DEFAULT (datetime('now')),
                actor_username TEXT,
                actor_id INTEGER,
                actor_role TEXT,
                actor_kind TEXT,
                actor_uid TEXT,
                action TEXT NOT NULL,
                resource TEXT NOT NULL,
                entity_id TEXT,
                detail TEXT,
                origin TEXT NOT NULL,
                result TEXT NOT NULL DEFAULT 'ok'
            )",
    )
    .execute(pool)
    .await
    .expect("create audit_log table");
    if pending_id {
        add_pending_id(pool).await;
    }
}

/// A file-backed SQLite handle (the spool tests break and hold the
/// database from a second handle on the same pool) with at most
/// `max_connections` connections.
async fn file_db(dir: &Path, max_connections: u32, pending_id: bool) -> Db {
    let options = SqliteConnectOptions::new()
        .filename(dir.join("audit.sqlite3"))
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal);
    // The DDL runs on a pool of its own that is closed before the test's
    // pool opens: a pooled connection that loaded the schema before the
    // unique index existed can fail to *prepare* the `ON CONFLICT
    // (pending_id)` INSERT (SQLite checks the conflict target against the
    // schema the connection has cached; it only reloads on execution).
    let setup = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone())
        .await
        .expect("open file sqlite");
    create_audit_log(&setup, pending_id).await;
    setup.close().await;
    let pool = SqlitePoolOptions::new()
        .max_connections(max_connections)
        .connect_with(options)
        .await
        .expect("open file sqlite");
    Db::Sqlite(pool)
}

fn spool_config(timeout_ms: u64) -> SpoolConfig {
    SpoolConfig {
        timeout: Duration::from_millis(timeout_ms),
        ..Default::default()
    }
}

/// The `*.json` file names in the spool directory (not `.tmp`, not the
/// quarantine directory).
fn spool_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    names
}

fn read_spool_file(dir: &Path, name: &str) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(dir.join(name)).unwrap()).unwrap()
}

/// `(ts, pending_id, detail)` of every row, by id.
async fn audit_rows(pool: &sqlx::SqlitePool) -> Vec<(String, Option<String>, Option<String>)> {
    sqlx::query_as("SELECT ts, pending_id, detail FROM audit_log ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn count_rows(pool: &sqlx::SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM audit_log")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn take_offline(pool: &sqlx::SqlitePool) {
    sqlx::query("ALTER TABLE audit_log RENAME TO audit_log_offline")
        .execute(pool)
        .await
        .unwrap();
}

async fn bring_back(pool: &sqlx::SqlitePool) {
    sqlx::query("ALTER TABLE audit_log_offline RENAME TO audit_log")
        .execute(pool)
        .await
        .unwrap();
}

/// Polls `cond` for up to 5 s (background tasks in these tests).
async fn eventually<F, Fut>(mut cond: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for _ in 0..100 {
        if cond().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// Stop the test when `record` does not return.
///
/// The limit is a hang guard, not a latency bound. The spool file's
/// `sync_all` takes seconds on Windows CI (#399).
async fn assert_record_returns(svc: &AuditLogService, entry: AuditEntry<'_>) {
    assert!(
        tokio::time::timeout(Duration::from_secs(60), svc.record(entry))
            .await
            .is_ok(),
        "record did not return within the hang guard"
    );
}

/// A failing INSERT takes the error path when it fails, and does not
/// wait out the configured timeout.
///
/// The clock is paused, so this does not include the spool file's
/// `sync_all`. `spooledReason` starting with `error:` would not catch a
/// wait after the error. Elapsed time reaching `timeout` means the
/// error path waited the limit out (#399).
#[tokio::test(start_paused = true)]
async fn failing_insert_does_not_wait_out_the_timeout() {
    let timeout = Duration::from_secs(2);
    let started = tokio::time::Instant::now();
    let insert = tokio::spawn(async { Err(BantoError::Other("no such table".into())) });
    let outcome = super::wait_for_insert(timeout, insert).await;
    assert_eq!(
        started.elapsed(),
        Duration::ZERO,
        "an immediate error must not wait"
    );
    assert_eq!(
        outcome,
        super::InsertWait::NeedsSpool("error: no such table".to_string())
    );

    // Fails 1 s into a 2 s timeout, and does not pad the remaining second.
    let fail_after = Duration::from_secs(1);
    let started = tokio::time::Instant::now();
    let insert = tokio::spawn(async move {
        tokio::time::sleep(fail_after).await;
        Err(BantoError::Other("no such table".into()))
    });
    let outcome = super::wait_for_insert(timeout, insert).await;
    assert_eq!(started.elapsed(), fail_after);
    assert!(started.elapsed() < timeout);
    assert_eq!(
        outcome,
        super::InsertWait::NeedsSpool("error: no such table".to_string())
    );
}

/// An INSERT that never answers becomes `timeout` at exactly `timeout`,
/// and the task keeps running.
///
/// The clock is paused, so this does not wait 2 real seconds. Returning
/// early, sleeping past the timeout, or cancelling the task all fail
/// here (#399).
#[tokio::test(start_paused = true)]
async fn hanging_insert_waits_exactly_the_timeout_and_keeps_running() {
    let timeout = Duration::from_secs(2);
    let (release, released) = tokio::sync::oneshot::channel();
    let (finished_tx, mut finished_rx) = tokio::sync::oneshot::channel();
    let insert = tokio::spawn(async move {
        let _ = released.await;
        let _ = finished_tx.send(());
        Ok(())
    });
    let started = tokio::time::Instant::now();
    let outcome = super::wait_for_insert(timeout, insert).await;
    assert_eq!(started.elapsed(), timeout);
    assert_eq!(
        outcome,
        super::InsertWait::NeedsSpool("timeout".to_string())
    );
    assert!(
        matches!(
            finished_rx.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        ),
        "the insert is still running when the wait gives up"
    );
    release
        .send(())
        .expect("the timed-out insert is still running");
    finished_rx
        .await
        .expect("the timed-out insert should still finish");
}

/// A successful INSERT completes without waiting out the timeout.
#[tokio::test(start_paused = true)]
async fn successful_insert_returns_without_waiting() {
    let started = tokio::time::Instant::now();
    let insert = tokio::spawn(async { Ok(()) });
    let outcome = super::wait_for_insert(Duration::from_secs(2), insert).await;
    assert_eq!(started.elapsed(), Duration::ZERO);
    assert_eq!(outcome, super::InsertWait::Completed);
}

/// A panicked INSERT task is an error, not a timeout, and does not wait.
#[tokio::test(start_paused = true)]
async fn panicked_insert_is_an_error_not_a_timeout() {
    let started = tokio::time::Instant::now();
    let insert: tokio::task::JoinHandle<Result<(), BantoError>> =
        tokio::spawn(async { panic!("boom") });
    let outcome = super::wait_for_insert(Duration::from_secs(2), insert).await;
    assert_eq!(started.elapsed(), Duration::ZERO);
    let super::InsertWait::NeedsSpool(reason) = outcome else {
        panic!("expected an error reason, got {outcome:?}");
    };
    assert!(reason.starts_with("error: "), "{reason}");
    assert_ne!(reason, "timeout");
}

/// A failing write (the table is gone) is spooled at once; after the
/// table comes back one flush writes exactly one row with the original
/// `ts` and `detail.spooled = true`, and flushing again (or the same
/// file reappearing, as with a second process) adds nothing.
///
/// "At once" is checked two ways (#399). The configured timeout here is
/// 30 s and `record` must return in under 30 s, so a regression that
/// waits the timeout out, including one outside `wait_for_insert`,
/// fails, while a slow spool-file `sync_all` (seconds on Windows CI)
/// does not. [`failing_insert_does_not_wait_out_the_timeout`] pauses
/// the clock and checks that the wait itself does not pad out to the
/// timeout.
#[tokio::test]
async fn spool_round_trip_after_a_failing_write() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(30_000))
        .unwrap();

    take_offline(&pool).await;
    let started = Instant::now();
    assert_record_returns(&svc, sample_entry("create", "items", "admin")).await;
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(30),
        "an error through record must not wait out the configured timeout, got {elapsed:?}"
    );

    let files = spool_files(&spool_dir);
    assert_eq!(files.len(), 1);
    let spooled = read_spool_file(&spool_dir, &files[0]);
    let pending_id = spooled["pendingId"].as_str().unwrap().to_string();
    let ts = spooled["ts"].as_str().unwrap().to_string();
    assert_eq!(files[0], format!("{pending_id}.json"));
    assert_eq!(spooled["v"], 1);
    assert_eq!(spooled["action"], "create");
    assert_eq!(spooled["detail"], json!({ "name": "Widget" }));
    assert!(spooled["spooledReason"]
        .as_str()
        .unwrap()
        .starts_with("error: "));

    let backlog = svc.spool_backlog();
    assert_eq!(backlog.count, 1);
    assert_eq!(backlog.oldest_ts.as_deref(), Some(ts.as_str()));
    assert_eq!((backlog.dropped, backlog.failed), (0, 0));
    assert!(backlog.last_error.unwrap().starts_with("error: "));

    bring_back(&pool).await;
    assert_eq!(
        count_rows(&pool).await,
        0,
        "nothing was written while offline"
    );

    let report = svc.flush_spool().await.unwrap();
    assert_eq!(
        report,
        SpoolFlushReport {
            flushed: 1,
            remaining: 0,
            quarantined: 0,
            error: None
        }
    );
    let rows = audit_rows(&pool).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, ts, "the row keeps the time of the record call");
    assert_eq!(rows[0].1.as_deref(), Some(pending_id.as_str()));
    let detail: serde_json::Value = serde_json::from_str(rows[0].2.as_deref().unwrap()).unwrap();
    assert_eq!(detail, json!({ "name": "Widget", "spooled": true }));
    // Same text as the column DEFAULT `datetime('now')`.
    let normalized: String = sqlx::query_scalar("SELECT datetime(?)")
        .bind(&ts)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(normalized, ts);
    assert!(spool_files(&spool_dir).is_empty());
    assert_eq!(svc.spool_backlog(), SpoolBacklog::default());

    assert_eq!(
        svc.flush_spool().await.unwrap(),
        SpoolFlushReport::default()
    );
    // The same entry flushed again (another process had it too).
    std::fs::write(
        spool_dir.join(format!("{pending_id}.json")),
        serde_json::to_vec(&spooled).unwrap(),
    )
    .unwrap();
    assert_eq!(svc.flush_spool().await.unwrap().flushed, 1);
    assert_eq!(count_rows(&pool).await, 1, "still exactly one row");
}

/// A hanging write (every pool connection is held) is spooled after the
/// timeout and not cancelled: once the connection is released the
/// original INSERT completes, and the flush then finds its row by
/// `pending_id` instead of writing a second one. The original INSERT's
/// detail wins over the flush.
///
/// Waiting exactly `timeout`, and not cancelling the INSERT, is
/// [`hanging_insert_waits_exactly_the_timeout_and_keeps_running`] on a
/// paused clock. The 60 s guard below only stops a real hang; it is not
/// a latency bound. The old `< 2 s` bound included the spool file's
/// `sync_all` and failed on Windows CI at 4.77 s (#399).
///
/// The 200 ms timeout is only for the hang. The flush runs through a
/// second service on the same spool directory with a long timeout (as
/// another process would): with 200 ms the flush's own INSERT timed out
/// on Windows CI and left the entry in the spool.
#[tokio::test]
async fn spool_after_a_hang_does_not_duplicate_the_late_insert() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 1, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db.clone())
        .with_spool(&spool_dir, spool_config(200))
        .unwrap();

    let held = pool.acquire().await.unwrap();
    let started = Instant::now();
    assert_record_returns(&svc, sample_entry("create", "items", "admin")).await;
    // Real-time lower bound: the held connection must keep `record`
    // from returning before the timeout. Slowness cannot fail it.
    // An upper bound would include `sync_all` (#399).
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(200),
        "record must wait out the timeout while every connection is held, got {elapsed:?}"
    );
    assert_eq!(spool_files(&spool_dir).len(), 1);
    assert_eq!(svc.spool_backlog().last_error.as_deref(), Some("timeout"));

    drop(held);
    assert!(
        eventually(|| async { count_rows(&pool).await == 1 }).await,
        "the timed-out INSERT completes on its own"
    );

    let flusher = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(30_000))
        .unwrap();
    let report = flusher.flush_spool().await.unwrap();
    assert_eq!((report.flushed, report.remaining), (1, 0));
    let rows = audit_rows(&pool).await;
    assert_eq!(rows.len(), 1, "the flush does not write a second row");
    let detail: serde_json::Value = serde_json::from_str(rows[0].2.as_deref().unwrap()).unwrap();
    assert_eq!(
        detail,
        json!({ "name": "Widget" }),
        "the late original won, not the flush"
    );
    assert!(spool_files(&spool_dir).is_empty());
}

/// Without a spool `record` is unchanged: it works on a database that
/// never got migration `0008` (no `pending_id` column), and the spool
/// API is inert.
#[tokio::test]
async fn without_a_spool_record_works_on_a_schema_without_pending_id() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, false).await;
    let pool = db.as_sqlite().unwrap().clone();
    let svc = AuditLogService::new(db);
    svc.record(sample_entry("create", "items", "admin")).await;
    svc.try_record(sample_entry("update", "items", "admin"))
        .await
        .unwrap();
    assert_eq!(count_rows(&pool).await, 2);
    assert_eq!(svc.spool_backlog(), SpoolBacklog::default());
    assert_eq!(
        svc.flush_spool().await.unwrap(),
        SpoolFlushReport::default()
    );
    assert!(svc.spawn_spool_flusher().is_none());

    // A failure is still only logged (nothing to spool to).
    take_offline(&pool).await;
    svc.record(sample_entry("delete", "items", "admin")).await;
    bring_back(&pool).await;
    assert_eq!(count_rows(&pool).await, 2);
}

/// `try_record` never spools: its caller sees the error.
#[tokio::test]
async fn try_record_does_not_spool() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(2_000))
        .unwrap();
    take_offline(&pool).await;
    assert!(svc
        .try_record(sample_entry("create", "items", "admin"))
        .await
        .is_err());
    assert!(spool_files(&spool_dir).is_empty());
}

/// `.tmp` files are never read (a stale one is removed, a fresh one is
/// left for its writer), unreadable files are quarantined without
/// blocking the valid one, and entries flush oldest first.
#[tokio::test]
async fn flush_skips_tmp_files_and_quarantines_unreadable_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(2_000))
        .unwrap();

    let entry = |id: &str, ts: &str, action: &str| {
        json!({
            "v": 1, "pendingId": id, "ts": ts, "actorUsername": "admin",
            "actorRole": "admin", "action": action, "resource": "items",
            "entityId": null, "detail": null, "origin": "rest", "result": "ok",
            "spooledReason": "timeout"
        })
    };
    let write = |name: String, value: &serde_json::Value| {
        std::fs::write(spool_dir.join(name), serde_json::to_vec(value).unwrap()).unwrap();
    };
    let newer = uuid::Uuid::new_v4().to_string();
    let older = uuid::Uuid::new_v4().to_string();
    write(
        format!("{newer}.json"),
        &entry(&newer, "2026-10-10 10:00:02", "second"),
    );
    write(
        format!("{older}.json"),
        &entry(&older, "2026-10-10 10:00:01", "first"),
    );
    // Corrupt JSON, and a valid entry under another file name.
    let corrupt = uuid::Uuid::new_v4().to_string();
    std::fs::write(spool_dir.join(format!("{corrupt}.json")), b"{not json").unwrap();
    let renamed = uuid::Uuid::new_v4().to_string();
    write(
        format!("{renamed}.json"),
        &entry(
            &uuid::Uuid::new_v4().to_string(),
            "2026-10-10 10:00:00",
            "x",
        ),
    );
    // A write in progress, and one interrupted long ago.
    let fresh = uuid::Uuid::new_v4().to_string();
    write(
        format!("{fresh}.json.tmp"),
        &entry(&fresh, "2026-10-10 09:00:00", "tmp"),
    );
    let stale = uuid::Uuid::new_v4().to_string();
    write(
        format!("{stale}.json.tmp"),
        &entry(&stale, "2026-10-10 09:00:00", "tmp"),
    );
    std::fs::File::options()
        .write(true)
        .open(spool_dir.join(format!("{stale}.json.tmp")))
        .unwrap()
        .set_modified(std::time::SystemTime::now() - Duration::from_secs(3600))
        .unwrap();

    let report = svc.flush_spool().await.unwrap();
    assert_eq!(
        report,
        SpoolFlushReport {
            flushed: 2,
            remaining: 0,
            quarantined: 2,
            error: None
        }
    );
    let actions: Vec<String> = sqlx::query_scalar("SELECT action FROM audit_log ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(actions, vec!["first", "second"], "oldest first");
    let rows = audit_rows(&pool).await;
    assert_eq!(rows[0].2.as_deref(), Some(r#"{"spooled":true}"#));

    let mut quarantined: Vec<String> = std::fs::read_dir(spool_dir.join("quarantine"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    quarantined.sort();
    let mut expected = vec![format!("{corrupt}.json"), format!("{renamed}.json")];
    expected.sort();
    assert_eq!(quarantined, expected);
    assert!(spool_dir.join(format!("{fresh}.json.tmp")).exists());
    assert!(!spool_dir.join(format!("{stale}.json.tmp")).exists());
    assert!(spool_files(&spool_dir).is_empty());
}

/// Beyond `max_files` an entry is dropped and counted, not written.
#[tokio::test]
async fn a_full_spool_drops_and_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db)
        .with_spool(
            &spool_dir,
            SpoolConfig {
                max_files: 2,
                ..spool_config(2_000)
            },
        )
        .unwrap();

    take_offline(&pool).await;
    for action in ["a", "b", "c"] {
        svc.record(sample_entry(action, "items", "admin")).await;
    }
    assert_eq!(spool_files(&spool_dir).len(), 2);
    let backlog = svc.spool_backlog();
    assert_eq!((backlog.count, backlog.dropped, backlog.failed), (2, 1, 0));

    bring_back(&pool).await;
    assert_eq!(svc.flush_spool().await.unwrap().flushed, 2);
    assert_eq!(count_rows(&pool).await, 2);
    let backlog = svc.spool_backlog();
    assert_eq!(
        (backlog.count, backlog.dropped),
        (0, 1),
        "dropped stays counted"
    );
    assert_eq!(backlog.last_error, None);
}

/// Entries left by an earlier run are loaded when the spool is opened;
/// a second service on the same directory (another process) flushes
/// them, and the first one's next flush forgets what is gone.
#[tokio::test]
async fn a_reopened_spool_sees_and_flushes_earlier_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let first = AuditLogService::new(db.clone())
        .with_spool(&spool_dir, spool_config(2_000))
        .unwrap();
    take_offline(&pool).await;
    first.record(sample_entry("create", "items", "admin")).await;
    bring_back(&pool).await;

    let second = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(2_000))
        .unwrap();
    let backlog = second.spool_backlog();
    assert_eq!(backlog.count, 1);
    assert_eq!(backlog.oldest_ts, first.spool_backlog().oldest_ts);
    assert_eq!(second.flush_spool().await.unwrap().flushed, 1);

    assert_eq!(first.spool_backlog().count, 1, "not seen yet");
    assert_eq!(
        first.flush_spool().await.unwrap(),
        SpoolFlushReport::default()
    );
    assert_eq!(first.spool_backlog().count, 0);
    assert_eq!(count_rows(&pool).await, 1);
}

/// A successful `record` while entries are waiting flushes them in the
/// background.
#[tokio::test]
async fn a_successful_record_flushes_the_backlog() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(2_000))
        .unwrap();
    take_offline(&pool).await;
    svc.record(sample_entry("create", "items", "admin")).await;
    bring_back(&pool).await;

    svc.record(sample_entry("update", "items", "admin")).await;
    assert!(eventually(|| async { svc.spool_backlog().count == 0 }).await);
    assert_eq!(count_rows(&pool).await, 2);
    assert!(spool_files(&spool_dir).is_empty());
}

/// The periodic flusher drains the backlog once the database is back.
#[tokio::test]
async fn the_periodic_flusher_drains_the_backlog() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db)
        .with_spool(
            &spool_dir,
            SpoolConfig {
                flush_interval: Duration::from_millis(50),
                ..spool_config(2_000)
            },
        )
        .unwrap();
    take_offline(&pool).await;
    svc.record(sample_entry("create", "items", "admin")).await;
    let flusher = svc.spawn_spool_flusher().expect("a spool is configured");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(svc.spool_backlog().count, 1, "still offline");

    bring_back(&pool).await;
    assert!(eventually(|| async { svc.spool_backlog().count == 0 }).await);
    assert_eq!(count_rows(&pool).await, 1);
    flusher.abort();
}

/// Two services (processes) share one spool directory and are both built
/// while it is empty. During an outage only B records, so only B's index
/// knows the entry; B then goes away. A's periodic flusher alone must
/// find B's file on disk (A's own count is 0) and write it exactly once.
#[tokio::test]
async fn the_periodic_flusher_finds_entries_spooled_by_another_process() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let config = SpoolConfig {
        flush_interval: Duration::from_millis(50),
        ..spool_config(2_000)
    };
    let a = AuditLogService::new(db.clone())
        .with_spool(&spool_dir, config)
        .unwrap();
    let b = AuditLogService::new(db)
        .with_spool(&spool_dir, config)
        .unwrap();

    take_offline(&pool).await;
    b.record(sample_entry("create", "items", "admin")).await;
    assert_eq!(spool_files(&spool_dir).len(), 1);
    assert_eq!(a.spool_backlog().count, 0, "A never saw it");
    drop(b);
    bring_back(&pool).await;

    let flusher = a.spawn_spool_flusher().expect("a spool is configured");
    assert!(
        eventually(|| async { count_rows(&pool).await == 1 }).await,
        "A's periodic flusher writes B's entry"
    );
    assert!(eventually(|| async { spool_files(&spool_dir).is_empty() }).await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(count_rows(&pool).await, 1, "exactly once");
    assert_eq!(a.spool_backlog().count, 0);
    flusher.abort();
}

/// A successful `record` also looks at the directory once it has not
/// been scanned for `flush_interval`, so another process's entries are
/// picked up even without the periodic flusher.
#[tokio::test]
async fn a_successful_record_rescans_a_stale_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let config = SpoolConfig {
        flush_interval: Duration::from_millis(50),
        ..spool_config(2_000)
    };
    let a = AuditLogService::new(db.clone())
        .with_spool(&spool_dir, config)
        .unwrap();
    let b = AuditLogService::new(db)
        .with_spool(&spool_dir, config)
        .unwrap();
    take_offline(&pool).await;
    b.record(sample_entry("create", "items", "admin")).await;
    drop(b);
    bring_back(&pool).await;

    tokio::time::sleep(Duration::from_millis(100)).await;
    a.record(sample_entry("update", "items", "admin")).await;
    assert!(eventually(|| async { count_rows(&pool).await == 2 }).await);
    assert!(eventually(|| async { spool_files(&spool_dir).is_empty() }).await);
}

#[test]
fn spooled_detail_merges_into_objects_and_wraps_the_rest() {
    assert_eq!(spooled_detail(None), json!({ "spooled": true }));
    assert_eq!(
        spooled_detail(Some(&json!({ "a": 1 }))),
        json!({ "a": 1, "spooled": true })
    );
    assert_eq!(
        spooled_detail(Some(&json!([1, 2]))),
        json!({ "value": [1, 2], "spooled": true })
    );
}

#[test]
fn pending_ts_matches_each_default_format() {
    let t = std::time::UNIX_EPOCH + Duration::from_micros(1_791_590_400_123_456);
    assert_eq!(pending_ts(Dialect::Sqlite, t), "2026-10-10 00:00:00");
    assert_eq!(
        pending_ts(Dialect::Postgres, t),
        "2026-10-10 00:00:00.123456+00"
    );
    // Fixed instants with trailing zeros: the bound text always has six
    // digits (PostgreSQL parses it; the stored text is PostgreSQL's own
    // output, see `pg_audit_spool_ts_matches_the_default_text_*`).
    let t = std::time::UNIX_EPOCH + Duration::from_micros(1_791_590_400_070_250);
    assert_eq!(pending_ts(Dialect::Sqlite, t), "2026-10-10 00:00:00");
    assert_eq!(
        pending_ts(Dialect::Postgres, t),
        "2026-10-10 00:00:00.070250+00"
    );
    let t = std::time::UNIX_EPOCH + Duration::from_secs(1_791_590_399);
    assert_eq!(pending_ts(Dialect::Sqlite, t), "2026-10-09 23:59:59");
    assert_eq!(
        pending_ts(Dialect::Postgres, t),
        "2026-10-09 23:59:59.000000+00"
    );
}

// --- spool on PostgreSQL (skipped unless BANTO_TEST_PG_URL is set) --------

/// A service on its own schema (selected through `search_path`, same
/// pattern as `users`' `pg_concurrent_setup_*`) with the PostgreSQL DDL
/// of `0005_audit_log.sql` + `0008_audit_log_pending_id.sql`. Returns the
/// admin handle (to drop the schema) and the scoped one.
#[cfg(feature = "postgres")]
async fn pg_scoped(url: &str, schema: &str) -> (Db, Db) {
    let admin = Db::connect_postgres(url).await.unwrap();
    let pool = admin.as_postgres().unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA IF EXISTS {schema} CASCADE"
    )))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(pool)
        .await
        .unwrap();
    let sep = if url.contains('?') { '&' } else { '?' };
    let scoped = Db::connect_postgres(&format!("{url}{sep}options=-c%20search_path%3D{schema}"))
        .await
        .unwrap();
    let p = scoped.as_postgres().unwrap();
    for ddl in [
        "CREATE TABLE audit_log (
                id BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,
                ts TEXT NOT NULL DEFAULT (now()::text),
                actor_username TEXT,
                actor_id INTEGER,
                actor_role TEXT,
                actor_kind TEXT,
                actor_uid TEXT,
                action TEXT NOT NULL,
                resource TEXT NOT NULL,
                entity_id TEXT,
                detail TEXT,
                origin TEXT NOT NULL,
                result TEXT NOT NULL DEFAULT 'ok'
            )",
        "ALTER TABLE audit_log ADD COLUMN pending_id TEXT",
        "CREATE UNIQUE INDEX idx_audit_log_pending_id ON audit_log(pending_id)",
    ] {
        sqlx::query(ddl).execute(p).await.unwrap();
    }
    (admin, scoped)
}

#[cfg(feature = "postgres")]
async fn pg_drop_schema(admin: &Db, schema: &str) {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP SCHEMA IF EXISTS {schema} CASCADE"
    )))
    .execute(admin.as_postgres().unwrap())
    .await
    .unwrap();
}

#[cfg(feature = "postgres")]
async fn pg_count(db: &Db) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM audit_log")
        .fetch_one(db.as_postgres().unwrap())
        .await
        .unwrap()
}

/// The failing-write round trip on PostgreSQL, including the `ts` text
/// (what `now()::text` would have written for that instant).
#[cfg(feature = "postgres")]
#[tokio::test]
async fn pg_audit_spool_round_trip_after_a_failing_write() {
    let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
        return;
    };
    let schema = format!("banto_437a_{}", std::process::id());
    let (admin, db) = pg_scoped(&url, &schema).await;
    let pool = db.as_postgres().unwrap().clone();
    let tmp = tempfile::tempdir().unwrap();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db.clone())
        .with_spool(&spool_dir, spool_config(2_000))
        .unwrap();

    sqlx::query("ALTER TABLE audit_log RENAME TO audit_log_offline")
        .execute(&pool)
        .await
        .unwrap();
    svc.record(sample_entry("create", "items", "admin")).await;
    let files = spool_files(&spool_dir);
    assert_eq!(files.len(), 1);
    let spooled = read_spool_file(&spool_dir, &files[0]);
    let ts = spooled["ts"].as_str().unwrap().to_string();
    sqlx::query("ALTER TABLE audit_log_offline RENAME TO audit_log")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(pg_count(&db).await, 0);

    assert_eq!(svc.flush_spool().await.unwrap().flushed, 1);
    let (row_ts, pending_id, detail): (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT ts, pending_id, detail FROM audit_log")
            .fetch_one(&pool)
            .await
            .unwrap();
    let expected: String = sqlx::query_scalar("SELECT CAST(CAST($1 AS timestamptz) AS text)")
        .bind(&ts)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(row_ts, expected);
    assert_eq!(
        pending_id,
        spooled["pendingId"].as_str().map(str::to_string)
    );
    let detail: serde_json::Value = serde_json::from_str(detail.as_deref().unwrap()).unwrap();
    assert_eq!(detail, json!({ "name": "Widget", "spooled": true }));

    assert_eq!(
        svc.flush_spool().await.unwrap(),
        SpoolFlushReport::default()
    );
    std::fs::write(
        spool_dir.join(&files[0]),
        serde_json::to_vec(&spooled).unwrap(),
    )
    .unwrap();
    assert_eq!(svc.flush_spool().await.unwrap().flushed, 1);
    assert_eq!(pg_count(&db).await, 1);
    pg_drop_schema(&admin, &schema).await;
}

/// The hang on PostgreSQL: another transaction holds an exclusive lock
/// on `audit_log`, so the INSERT waits; `record` spools after the
/// timeout, the INSERT completes once the lock is released, and the
/// flush does not add a second row.
#[cfg(feature = "postgres")]
#[tokio::test]
async fn pg_audit_spool_after_a_hang_does_not_duplicate_the_late_insert() {
    let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
        return;
    };
    let schema = format!("banto_437b_{}", std::process::id());
    let (admin, db) = pg_scoped(&url, &schema).await;
    let pool = db.as_postgres().unwrap().clone();
    let tmp = tempfile::tempdir().unwrap();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db.clone())
        .with_spool(&spool_dir, spool_config(300))
        .unwrap();

    let mut lock = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE audit_log IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *lock)
        .await
        .unwrap();
    let started = Instant::now();
    svc.record(sample_entry("create", "items", "admin")).await;
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(spool_files(&spool_dir).len(), 1);
    assert_eq!(svc.spool_backlog().last_error.as_deref(), Some("timeout"));
    lock.rollback().await.unwrap();

    assert!(eventually(|| async { pg_count(&db).await == 1 }).await);
    assert_eq!(svc.flush_spool().await.unwrap().flushed, 1);
    assert_eq!(
        pg_count(&db).await,
        1,
        "the flush does not write a second row"
    );
    pg_drop_schema(&admin, &schema).await;
}

/// The `ts` text the pending INSERT stores is exactly what the column
/// DEFAULT (`now()::text`, a `timestamptz` cast to `text`) produces for
/// the same instant, in the session's time zone - including fractional
/// seconds with trailing zeros (`.070250` is written `.07025`) and none
/// (`.000000` has no fraction). The reference instant is built in SQL
/// from integer seconds + microseconds, so it is exact (no clock, no
/// float rounding).
#[cfg(feature = "postgres")]
#[tokio::test]
async fn pg_audit_spool_ts_matches_the_default_text_for_the_same_instant() {
    let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
        return;
    };
    let db = Db::connect_postgres(&url).await.unwrap();
    let mut conn = db.as_postgres().unwrap().acquire().await.unwrap();
    let cases: [(u64, u32, &str); 3] = [
        (1_791_590_400, 70_250, "2026-10-10 00:00:00.07025+00"),
        (1_791_590_400, 0, "2026-10-10 00:00:00+00"),
        (1_791_590_399, 123_456, "2026-10-09 23:59:59.123456+00"),
    ];
    for tz in ["UTC", "Asia/Tokyo"] {
        sqlx::query(sqlx::AssertSqlSafe(format!("SET TIME ZONE '{tz}'")))
            .execute(&mut *conn)
            .await
            .unwrap();
        for (secs, micros, utc_text) in cases {
            let t = std::time::UNIX_EPOCH
                + Duration::from_secs(secs)
                + Duration::from_micros(u64::from(micros));
            let ours = pending_ts(Dialect::Postgres, t);
            let (stored, default_text): (String, String) = sqlx::query_as(
                "SELECT CAST(CAST($1 AS timestamptz) AS text),                      CAST(to_timestamp($2::bigint) + $3::bigint * INTERVAL '1 microsecond' AS text)",
            )
            .bind(&ours)
            .bind(secs as i64)
            .bind(i64::from(micros))
            .fetch_one(&mut *conn)
            .await
            .unwrap();
            assert_eq!(stored, default_text, "{tz}: {ours}");
            if tz == "UTC" {
                assert_eq!(stored, utc_text);
            }
        }
    }
}

// --- log sink (with_log_sink) ---------------------------------------------

type Lines = Arc<std::sync::Mutex<Vec<String>>>;

fn collecting_sink() -> (Lines, impl Fn(&str) + Send + Sync + 'static) {
    let lines: Lines = Arc::default();
    let sink = lines.clone();
    (lines, move |line: &str| {
        sink.lock().unwrap().push(line.to_string())
    })
}

fn has_line(lines: &Lines, needle: &str) -> bool {
    lines.lock().unwrap().iter().any(|l| l.contains(needle))
}

/// Spooling and flushing log through the sink, with the `banto: ` text.
#[tokio::test]
async fn log_sink_receives_spooled_and_flushed_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let (lines, sink) = collecting_sink();
    let svc = AuditLogService::new(db)
        .with_spool(tmp.path().join("spool"), spool_config(2_000))
        .unwrap()
        .with_log_sink(sink);

    take_offline(&pool).await;
    svc.record(sample_entry("create", "items", "admin")).await;
    assert!(has_line(&lines, "保留ファイルに退避しました"));
    assert!(lines
        .lock()
        .unwrap()
        .iter()
        .all(|l| l.starts_with("banto: ")));

    bring_back(&pool).await;
    assert_eq!(svc.flush_spool().await.unwrap().flushed, 1);
    assert!(has_line(&lines, "流し込みました"));
}

/// The public `AuditLogSink` type can be stored, cloned and passed
/// straight to `with_shared_log_sink` (it cannot go to `with_log_sink`).
#[tokio::test]
async fn shared_log_sink_accepts_the_public_type() {
    let lines: Lines = Arc::default();
    let store = lines.clone();
    let sink: AuditLogSink = Arc::new(move |l: &str| store.lock().unwrap().push(l.to_string()));
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let svc = AuditLogService::new(db)
        .with_spool(tmp.path().join("spool"), spool_config(2_000))
        .unwrap()
        .with_shared_log_sink(sink.clone());
    take_offline(&pool).await;
    svc.record(sample_entry("create", "items", "admin")).await;
    assert!(has_line(&lines, "保留ファイルに退避しました"));
}

/// The sink works whether it is set before or after `with_spool`.
#[tokio::test]
async fn log_sink_works_before_and_after_with_spool() {
    for sink_first in [true, false] {
        let tmp = tempfile::tempdir().unwrap();
        let db = file_db(tmp.path(), 4, true).await;
        let pool = db.as_sqlite().unwrap().clone();
        let (lines, sink) = collecting_sink();
        let spool_dir = tmp.path().join("spool");
        let svc = if sink_first {
            AuditLogService::new(db)
                .with_log_sink(sink)
                .with_spool(&spool_dir, spool_config(2_000))
                .unwrap()
        } else {
            AuditLogService::new(db)
                .with_spool(&spool_dir, spool_config(2_000))
                .unwrap()
                .with_log_sink(sink)
        };
        take_offline(&pool).await;
        svc.record(sample_entry("create", "items", "admin")).await;
        assert!(
            has_line(&lines, "保留ファイルに退避しました"),
            "sink_first={sink_first}"
        );
    }
}

/// Without a spool the `record` failure goes to the sink too.
#[tokio::test]
async fn log_sink_receives_the_record_failure_without_a_spool() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let (lines, sink) = collecting_sink();
    let svc = AuditLogService::new(db).with_log_sink(sink);
    take_offline(&pool).await;
    svc.record(sample_entry("create", "items", "admin")).await;
    assert!(has_line(&lines, "監査ログの記録に失敗しました"));
}

/// A drop on a full spool reaches the sink.
#[tokio::test]
async fn log_sink_receives_the_dropped_line() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let (lines, sink) = collecting_sink();
    let svc = AuditLogService::new(db)
        .with_spool(
            tmp.path().join("spool"),
            SpoolConfig {
                max_files: 1,
                ..spool_config(2_000)
            },
        )
        .unwrap()
        .with_log_sink(sink);
    take_offline(&pool).await;
    svc.record(sample_entry("a", "items", "admin")).await;
    svc.record(sample_entry("b", "items", "admin")).await;
    assert!(has_line(&lines, "記録を破棄しました"));
}

// --- ADR-0034 section 3: the audit actor ---------------------------------

/// The four actor columns are written together and read back on the
/// wire as `actorId` / `actorKind`; `actorKind` is filterable.
#[tokio::test]
async fn an_actor_is_recorded_with_its_id_and_kind() {
    let svc = service().await;
    let account = AuditActor::account("alice", 7, Some("uid-alice"), "editor");
    svc.try_record(AuditEntry::by(
        Some(&account),
        "rest",
        "update",
        "items",
        Some("3"),
        None,
        "ok",
    ))
    .await
    .unwrap();
    svc.try_record(AuditEntry::by(
        None,
        "rest",
        "restore_applied",
        "backups",
        None,
        None,
        "ok",
    ))
    .await
    .unwrap();

    let rows = svc.list(ListParams::default()).await.unwrap().rows;
    let with = rows.iter().find(|r| r.action == "update").unwrap();
    assert_eq!(with.actor_username.as_deref(), Some("alice"));
    assert_eq!(with.actor_id, Some(7));
    assert_eq!(with.actor_role.as_deref(), Some("editor"));
    assert_eq!(with.actor_kind.as_deref(), Some("account"));
    assert_eq!(with.actor_uid.as_deref(), Some("uid-alice"));
    let wire = serde_json::to_value(with).unwrap();
    assert_eq!(
        (&wire["actorId"], &wire["actorKind"], &wire["actorUid"]),
        (
            &serde_json::json!(7),
            &serde_json::json!("account"),
            &serde_json::json!("uid-alice")
        )
    );
    let without = rows.iter().find(|r| r.action == "restore_applied").unwrap();
    assert_eq!(
        (
            without.actor_username.clone(),
            without.actor_id,
            without.actor_role.clone(),
            without.actor_kind.clone(),
            without.actor_uid.clone()
        ),
        (None, None, None, None, None)
    );
    let wire = serde_json::to_value(without).unwrap();
    assert_eq!(wire["actorUid"], serde_json::Value::Null);
}

/// ADR-0042 section 8: `actor_uid` is written for an account (its own
/// `account_uid`) and for a joining app's actor (the assertion's `sub`,
/// with no `actor_id`), stays NULL for an actor that is no account, and
/// is a filterable / searchable wire field (`actorUid`).
#[tokio::test]
async fn actor_uid_is_recorded_per_kind_of_actor_and_is_filterable() {
    let svc = service().await;
    let own = AuditActor::account("alice", 7, Some("uid-alice"), "editor");
    let joined = AuditActor::shared_account("bob", "uid-bob", "viewer");
    let grant = AuditActor::attribute(
        ActorSession {
            username: "kiosk",
            account_id: None,
            account_uid: None,
            role: "viewer",
            kind: "grant:kiosk",
            audit_as_builtin_admin: true,
        },
        Some(1),
    );
    for (actor, id) in [(&own, "1"), (&joined, "2"), (&grant, "3")] {
        svc.try_record(AuditEntry::by(
            Some(actor),
            "rest",
            "update",
            "items",
            Some(id),
            None,
            "ok",
        ))
        .await
        .unwrap();
    }

    let rows = svc.list(ListParams::default()).await.unwrap().rows;
    let of = |entity: &str| {
        let row = rows
            .iter()
            .find(|r| r.entity_id.as_deref() == Some(entity))
            .unwrap();
        (row.actor_id, row.actor_kind.clone(), row.actor_uid.clone())
    };
    assert_eq!(
        of("1"),
        (
            Some(7),
            Some("account".to_string()),
            Some("uid-alice".to_string())
        )
    );
    assert_eq!(
        of("2"),
        (
            None,
            Some("account".to_string()),
            Some("uid-bob".to_string())
        )
    );
    assert_eq!(of("3"), (Some(1), Some("grant:kiosk".to_string()), None));

    let filtered = svc
        .list(ListParams {
            filters: vec![banto_core::FilterState {
                field: "actorUid".to_string(),
                op: banto_core::FilterOp::Eq,
                value: serde_json::json!("uid-bob"),
            }],
            ..ListParams::default()
        })
        .await
        .unwrap();
    assert_eq!(filtered.total_count, 1);
    assert_eq!(filtered.rows[0].actor_username.as_deref(), Some("bob"));
}

/// The attribution looks at the mark only (conventions section 10): a
/// session NAMED `admin` without the mark is itself, a marked session of
/// any name is the built-in `admin` with the built-in row's id - and
/// keeps its own role and kind.
#[test]
fn attribute_follows_the_mark_and_nothing_else() {
    let session = |username: &'static str, mark: bool| ActorSession {
        username,
        account_id: None,
        account_uid: None,
        role: "viewer",
        kind: "grant:kiosk",
        audit_as_builtin_admin: mark,
    };
    let marked = AuditActor::attribute(session("kiosk", true), Some(1));
    assert_eq!(
        marked,
        AuditActor {
            username: "admin".to_string(),
            id: Some(1),
            role: "viewer".to_string(),
            kind: "grant:kiosk".to_string(),
            uid: None,
        }
    );
    // The built-in `admin` has no `account_uid`: a marked session drops
    // whatever uid its wiring passed (ADR-0042 section 8).
    let marked_with_uid = AuditActor::attribute(
        ActorSession {
            account_uid: Some("uid-of-nobody"),
            ..session("kiosk", true)
        },
        Some(1),
    );
    assert_eq!(marked_with_uid, marked);
    let unmarked = AuditActor::attribute(session("admin", false), Some(1));
    assert_eq!((unmarked.username.as_str(), unmarked.id), ("admin", None));
    assert_eq!(unmarked.kind, "grant:kiosk");

    let account = AuditActor::attribute(
        ActorSession {
            username: "alice",
            account_id: Some(7),
            account_uid: Some("uid-alice"),
            role: "admin",
            kind: ACTOR_KIND_ACCOUNT,
            audit_as_builtin_admin: false,
        },
        Some(1),
    );
    assert_eq!(
        account,
        AuditActor::account("alice", 7, Some("uid-alice"), "admin")
    );
    assert_eq!(account.uid.as_deref(), Some("uid-alice"));
    // A joining app's session (ADR-0042 section 8): no `users.id`, the
    // uid is the assertion's `sub`.
    let joined = AuditActor::attribute(
        ActorSession {
            username: "bob",
            account_id: None,
            account_uid: Some("uid-bob"),
            role: "viewer",
            kind: ACTOR_KIND_ACCOUNT,
            audit_as_builtin_admin: false,
        },
        Some(1),
    );
    assert_eq!(
        joined,
        AuditActor::shared_account("bob", "uid-bob", "viewer")
    );
    assert_eq!((joined.id, joined.uid.as_deref()), (None, Some("uid-bob")));
    assert_eq!(grant_actor_kind("publicViewer"), "grant:publicViewer");
    assert_eq!((ACTOR_KIND_LOCAL, ACTOR_KIND_CLI), ("local", "cli"));
}

/// Issue #1324: no cap by default; with one, an over-cap request is refused,
/// and `without_max_rows` (the CSV export) reads as before.
#[tokio::test]
async fn max_rows_refuses_until_it_is_dropped() {
    let svc = service().await.with_max_rows(10);
    let refused = svc.list(ListParams::default()).await;
    assert!(matches!(refused, Err(BantoError::BadRequest(_))));
    let refused = svc.list(page(0, 11, ts_desc())).await;
    assert!(matches!(refused, Err(BantoError::BadRequest(_))));
    assert!(svc.list(page(0, 10, ts_desc())).await.is_ok());
    assert!(svc
        .without_max_rows()
        .list(ListParams::default())
        .await
        .is_ok());
}

// --- record_many (Issue #1362) ---------------------------------------------

/// `count` entries of one bulk write: `entity_id` and `detail.n` are the
/// position, so a row tells where in the call it came from.
fn many_ids(count: usize) -> Vec<String> {
    (0..count).map(|n| n.to_string()).collect()
}

fn many_entries(ids: &[String]) -> Vec<AuditEntry<'_>> {
    ids.iter()
        .enumerate()
        .map(|(n, id)| AuditEntry {
            entity_id: Some(id),
            detail: Some(json!({ "n": n })),
            ..sample_entry("update", "items", "admin")
        })
        .collect()
}

/// `entity_id` of every row, by `id`.
async fn entity_ids(pool: &sqlx::SqlitePool) -> Vec<String> {
    sqlx::query_scalar("SELECT entity_id FROM audit_log ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// Make the INSERT of the row with this `entity_id` fail.
async fn fail_on_entity(pool: &sqlx::SqlitePool, entity_id: &str) {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE TRIGGER audit_log_boom BEFORE INSERT ON audit_log \
         WHEN NEW.entity_id = '{entity_id}' BEGIN SELECT RAISE(ABORT, 'boom'); END"
    )))
    .execute(pool)
    .await
    .unwrap();
}

async fn stop_failing(pool: &sqlx::SqlitePool) {
    sqlx::query("DROP TRIGGER audit_log_boom")
        .execute(pool)
        .await
        .unwrap();
}

fn line_count(lines: &Lines) -> usize {
    lines.lock().unwrap().len()
}

/// Every column of every entry is stored, in the order given, and `ts`
/// has the text a single `record` writes.
#[tokio::test]
async fn record_many_writes_every_column_in_order() {
    let svc = service().await;
    let pool = pool_of(&svc);
    svc.record(sample_entry("create", "items", "admin")).await;

    let account = AuditActor::account("alice", 7, Some("uid-7"), "operator");
    let entries = [
        AuditEntry::by(
            Some(&account),
            "rest",
            "update",
            "items",
            Some("10"),
            Some(json!({ "changed": ["price"], "bulk": { "id": "b1", "count": 3 } })),
            "ok",
        ),
        AuditEntry::by(None, "tauri", "denied", "users", None, None, "denied"),
        AuditEntry::by(
            Some(&account),
            "rest",
            "update",
            "items",
            Some("11"),
            Some(json!("text")),
            "failed",
        ),
    ];
    assert!(svc.record_many_confirmed(&entries).await);

    type Row = (
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        String,
        Option<String>,
        Option<String>,
        String,
        String,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT actor_username, actor_id, actor_role, actor_kind, actor_uid, action, resource, \
         entity_id, detail, origin, result, pending_id FROM audit_log ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let s = |v: &str| Some(v.to_string());
    assert_eq!(
        rows[1..],
        [
            (
                s("alice"),
                Some(7),
                s("operator"),
                s(ACTOR_KIND_ACCOUNT),
                s("uid-7"),
                "update".to_string(),
                "items".to_string(),
                s("10"),
                s(r#"{"bulk":{"count":3,"id":"b1"},"changed":["price"]}"#),
                "rest".to_string(),
                "ok".to_string(),
                None,
            ),
            (
                None,
                None,
                None,
                None,
                None,
                "denied".to_string(),
                "users".to_string(),
                None,
                None,
                "tauri".to_string(),
                "denied".to_string(),
                None,
            ),
            (
                s("alice"),
                Some(7),
                s("operator"),
                s(ACTOR_KIND_ACCOUNT),
                s("uid-7"),
                "update".to_string(),
                "items".to_string(),
                s("11"),
                s(r#""text""#),
                "rest".to_string(),
                "failed".to_string(),
                None,
            ),
        ]
    );

    // `ts` comes from the same column DEFAULT as the single `record`.
    let ts: Vec<String> = sqlx::query_scalar("SELECT ts FROM audit_log ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap();
    let shape = |t: &str| -> String {
        t.chars()
            .map(|c| if c.is_ascii_digit() { '0' } else { c })
            .collect()
    };
    for t in &ts {
        assert_eq!(shape(t), "0000-00-00 00:00:00");
    }
}

/// Nothing to write is a success that touches nothing - with a spool too.
#[tokio::test]
async fn record_many_with_no_entries_does_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let (lines, sink) = collecting_sink();
    let plain = AuditLogService::new(db.clone()).with_log_sink(sink);
    // Even with the table gone: no statement runs.
    take_offline(&pool).await;
    plain.try_record_many(&[]).await.unwrap();
    assert!(plain.record_many_confirmed(&[]).await);
    plain.record_many(&[]).await;
    let spooled = plain.with_spool(&spool_dir, spool_config(2_000)).unwrap();
    assert!(spooled.record_many_confirmed(&[]).await);
    assert!(spool_files(&spool_dir).is_empty());
    assert_eq!(line_count(&lines), 0);
    bring_back(&pool).await;
    assert_eq!(count_rows(&pool).await, 0);
}

/// 1,000 entries and the counts around the statement boundary
/// (`MANY_CHUNK` rows an INSERT) all arrive, in order, without and with
/// a spool.
#[tokio::test]
async fn record_many_keeps_the_order_across_statements() {
    let chunk = super::MANY_CHUNK;
    for count in [
        1,
        chunk - 1,
        chunk,
        chunk + 1,
        2 * chunk,
        2 * chunk + 1,
        1_000,
    ] {
        let ids = many_ids(count);
        let entries = many_entries(&ids);

        let tmp = tempfile::tempdir().unwrap();
        let db = file_db(tmp.path(), 4, false).await;
        let pool = db.as_sqlite().unwrap().clone();
        let svc = AuditLogService::new(db);
        svc.try_record_many(&entries).await.unwrap();
        assert_eq!(entity_ids(&pool).await, ids, "{count} entries, no spool");

        let tmp = tempfile::tempdir().unwrap();
        let db = file_db(tmp.path(), 4, true).await;
        let pool = db.as_sqlite().unwrap().clone();
        let spool_dir = tmp.path().join("spool");
        let svc = AuditLogService::new(db)
            .with_spool(&spool_dir, spool_config(30_000))
            .unwrap();
        assert!(svc.record_many_confirmed(&entries).await);
        assert_eq!(entity_ids(&pool).await, ids, "{count} entries, spool");
        assert!(spool_files(&spool_dir).is_empty());
        // One `ts` for the call, and a `pending_id` on every row.
        let rows = audit_rows(&pool).await;
        assert!(rows.iter().all(|(ts, _, _)| *ts == rows[0].0));
        let pending: std::collections::HashSet<_> =
            rows.iter().map(|(_, id, _)| id.clone().unwrap()).collect();
        assert_eq!(pending.len(), count);
    }
}

/// A failure in a later statement leaves no row of the call: it is one
/// transaction. Without a spool `record_many` logs one line and returns.
#[tokio::test]
async fn record_many_failing_midway_writes_no_row() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, false).await;
    let pool = db.as_sqlite().unwrap().clone();
    let (lines, sink) = collecting_sink();
    let svc = AuditLogService::new(db).with_log_sink(sink);
    svc.record(sample_entry("create", "items", "admin")).await;

    let ids = many_ids(200);
    let entries = many_entries(&ids);
    // In the third statement (rows 152..).
    fail_on_entity(&pool, "180").await;
    assert!(svc.try_record_many(&entries).await.is_err());
    assert_eq!(count_rows(&pool).await, 1, "only the earlier single record");

    assert!(!svc.record_many_confirmed(&entries).await);
    svc.record_many(&entries).await;
    assert_eq!(count_rows(&pool).await, 1);
    let logged = lines.lock().unwrap().clone();
    assert_eq!(logged.len(), 2, "one line a call: {logged:?}");
    assert!(
        logged[0]
            .contains("監査ログの記録に失敗しました（件数=200, action=update, resource=items）"),
        "{}",
        logged[0]
    );

    stop_failing(&pool).await;
    assert!(svc.record_many_confirmed(&entries).await);
    assert_eq!(count_rows(&pool).await, 201);
}

/// With a spool a failing transaction leaves no row and spools every
/// entry; one flush then writes each once, in the order given, with the
/// call's `ts` and `spooled: true`. A second flush, and the same files
/// reappearing, add nothing.
#[tokio::test]
async fn record_many_spools_every_entry_after_a_failing_write() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let (lines, sink) = collecting_sink();
    let svc = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(30_000))
        .unwrap()
        .with_log_sink(sink);

    let ids = many_ids(200);
    let entries = many_entries(&ids);
    fail_on_entity(&pool, "180").await;
    let started = Instant::now();
    assert!(
        svc.record_many_confirmed(&entries).await,
        "every entry is in the spool"
    );
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "an error must not wait out the timeout"
    );
    assert_eq!(count_rows(&pool).await, 0, "no part of the transaction");
    let files = spool_files(&spool_dir);
    assert_eq!(files.len(), 200);
    let backlog = svc.spool_backlog();
    assert_eq!(
        (backlog.count, backlog.dropped, backlog.failed),
        (200, 0, 0)
    );
    let logged = lines.lock().unwrap().clone();
    assert_eq!(logged.len(), 1, "one line for the call: {logged:?}");
    assert!(
        logged[0].contains("監査ログ 200 件を DB に書けないため保留ファイルに退避しました")
            && logged[0].contains("退避 200 件、破棄 0 件、失敗 0 件、保留 200 件"),
        "{}",
        logged[0]
    );
    // File-name order is the order given, and every file has the one `ts`.
    let spooled: Vec<serde_json::Value> = files
        .iter()
        .map(|name| read_spool_file(&spool_dir, name))
        .collect();
    let ts = spooled[0]["ts"].as_str().unwrap().to_string();
    for (n, file) in spooled.iter().enumerate() {
        assert_eq!(file["entityId"], json!(n.to_string()));
        assert_eq!(file["ts"], json!(ts));
        assert!(file["spooledReason"]
            .as_str()
            .unwrap()
            .starts_with("error:"));
    }

    stop_failing(&pool).await;
    let report = svc.flush_spool().await.unwrap();
    assert_eq!((report.flushed, report.remaining), (200, 0));
    assert_eq!(entity_ids(&pool).await, ids);
    for (n, (row_ts, pending_id, detail)) in audit_rows(&pool).await.into_iter().enumerate() {
        assert_eq!(row_ts, ts);
        assert_eq!(pending_id.as_deref(), spooled[n]["pendingId"].as_str());
        let detail: serde_json::Value = serde_json::from_str(&detail.unwrap()).unwrap();
        assert_eq!(detail, json!({ "n": n, "spooled": true }));
    }
    assert!(spool_files(&spool_dir).is_empty());

    assert_eq!(
        svc.flush_spool().await.unwrap(),
        SpoolFlushReport::default()
    );
    for (name, file) in files.iter().zip(&spooled) {
        std::fs::write(spool_dir.join(name), serde_json::to_vec(file).unwrap()).unwrap();
    }
    assert_eq!(svc.flush_spool().await.unwrap().flushed, 200);
    assert_eq!(count_rows(&pool).await, 200, "each entry once");
}

/// The transaction hangs past the timeout: every entry is spooled, the
/// transaction then commits on its own, and the flush adds no second row.
#[tokio::test]
async fn record_many_after_a_hang_does_not_duplicate_the_late_insert() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 1, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db.clone())
        .with_spool(&spool_dir, spool_config(200))
        .unwrap();

    let ids = many_ids(150);
    let entries = many_entries(&ids);
    let held = pool.acquire().await.unwrap();
    let started = Instant::now();
    assert!(
        tokio::time::timeout(
            Duration::from_secs(120),
            svc.record_many_confirmed(&entries)
        )
        .await
        .expect("record_many returns"),
        "every entry is in the spool"
    );
    assert!(started.elapsed() >= Duration::from_millis(200));
    assert_eq!(spool_files(&spool_dir).len(), 150);
    assert_eq!(svc.spool_backlog().last_error.as_deref(), Some("timeout"));

    drop(held);
    assert!(
        eventually(|| async { count_rows(&pool).await == 150 }).await,
        "the timed-out transaction commits on its own"
    );

    let flusher = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(30_000))
        .unwrap();
    let report = flusher.flush_spool().await.unwrap();
    assert_eq!((report.flushed, report.remaining), (150, 0));
    assert_eq!(entity_ids(&pool).await, ids, "no second row, same order");
    for (n, (_, _, detail)) in audit_rows(&pool).await.into_iter().enumerate() {
        let detail: serde_json::Value = serde_json::from_str(&detail.unwrap()).unwrap();
        assert_eq!(detail, json!({ "n": n }), "the late original won");
    }
    assert!(spool_files(&spool_dir).is_empty());
}

/// The flush gets to some entries before the late transaction does: the
/// transaction skips those rows and commits the rest, each entry once (`id`
/// does not follow the order given here, and is not promised to).
#[tokio::test]
async fn record_many_late_insert_skips_rows_a_flush_already_wrote() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let ts = pending_ts(Dialect::Sqlite, SystemTime::now());
    let ids = many_ids(100);
    let pending: Vec<PendingEntry> = many_entries(&ids)
        .iter()
        .zip(super::ordered_pending_ids(100))
        .map(|(entry, id)| PendingEntry::new(entry, id, ts.clone()))
        .collect();
    // What a flush does, for every third entry.
    for entry in pending.iter().step_by(3) {
        super::insert_pending(&db, entry, true).await.unwrap();
    }
    super::insert_pending_many(&db, &pending).await.unwrap();
    assert_eq!(count_rows(&pool).await, 100);
    let mut stored = entity_ids(&pool).await;
    stored.sort_by_key(|id| id.parse::<usize>().unwrap());
    assert_eq!(stored, ids);
    // And the flush of the rest is a no-op afterwards.
    for entry in &pending {
        super::insert_pending(&db, entry, true).await.unwrap();
    }
    assert_eq!(count_rows(&pool).await, 100);
}

/// Flushes running while the spool files of one call are being written take
/// none of them until all are there, so the rows keep the order given (a
/// flush that read the directory halfway would insert later entries first).
#[tokio::test]
async fn record_many_files_are_not_flushed_before_all_are_written() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let svc = AuditLogService::new(db)
        .with_spool(tmp.path().join("spool"), spool_config(30_000))
        .unwrap();
    let ts = pending_ts(Dialect::Sqlite, SystemTime::now());
    let ids = many_ids(300);
    let pending: Vec<PendingEntry> = many_entries(&ids)
        .iter()
        .zip(super::ordered_pending_ids(300))
        .map(|(entry, id)| PendingEntry::new(entry, id, ts.clone()))
        .collect();
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flusher = {
        let (svc, done) = (svc.clone(), done.clone());
        tokio::spawn(async move {
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                svc.flush_spool().await.unwrap();
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
    };
    let spool = svc.spool.as_ref().unwrap();
    assert!(
        spool
            .write_many(&svc.log, pending, "test".to_string())
            .await
    );
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    flusher.await.unwrap();
    svc.flush_spool().await.unwrap();
    assert_eq!(entity_ids(&pool).await, ids);
    assert_eq!(svc.spool_backlog().count, 0);
}

/// The wait is spent once for the call, not once an entry: 200 entries
/// against a held connection return after one 300 ms timeout, not 200 of
/// them (60 s). The spool takes nothing here (`max_files: 0`), so the
/// time is the database wait alone, with no spool-file `sync_all` in it
/// (#399) - and every entry is counted as dropped, in one log line.
#[tokio::test]
async fn record_many_waits_once_not_once_an_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 1, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let (lines, sink) = collecting_sink();
    let svc = AuditLogService::new(db)
        .with_spool(
            &spool_dir,
            SpoolConfig {
                max_files: 0,
                ..spool_config(300)
            },
        )
        .unwrap()
        .with_log_sink(sink);

    let ids = many_ids(200);
    let entries = many_entries(&ids);
    let held = pool.acquire().await.unwrap();
    let started = Instant::now();
    assert!(!svc.record_many_confirmed(&entries).await);
    let elapsed = started.elapsed();
    drop(held);
    assert!(elapsed >= Duration::from_millis(300), "{elapsed:?}");
    assert!(
        elapsed < Duration::from_secs(20),
        "one timeout for the call, got {elapsed:?}"
    );
    assert!(spool_files(&spool_dir).is_empty());
    let backlog = svc.spool_backlog();
    assert_eq!(
        (backlog.count, backlog.dropped, backlog.failed),
        (0, 200, 0)
    );
    let logged = lines.lock().unwrap().clone();
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert!(
        logged[0].contains("退避 0 件、破棄 200 件、失敗 0 件")
            && logged[0].contains("理由=timeout"),
        "{}",
        logged[0]
    );
}

/// The spool has room for only some of the call: the first entries that
/// fit are spooled, the rest are counted as dropped, the caller is told
/// (`false`) and nothing fails.
#[tokio::test]
async fn record_many_spools_what_fits_and_drops_the_rest() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let (lines, sink) = collecting_sink();
    let svc = AuditLogService::new(db)
        .with_spool(
            &spool_dir,
            SpoolConfig {
                max_files: 5,
                ..spool_config(2_000)
            },
        )
        .unwrap()
        .with_log_sink(sink);

    take_offline(&pool).await;
    svc.record(sample_entry("create", "items", "admin")).await;
    svc.record(sample_entry("create", "items", "admin")).await;
    let before = line_count(&lines);
    let ids = many_ids(10);
    assert!(!svc.record_many_confirmed(&many_entries(&ids)).await);
    assert_eq!(spool_files(&spool_dir).len(), 5);
    let backlog = svc.spool_backlog();
    assert_eq!((backlog.count, backlog.dropped, backlog.failed), (5, 7, 0));
    let logged = lines.lock().unwrap().clone();
    assert_eq!(logged.len(), before + 1, "{logged:?}");
    let line = logged.last().unwrap();
    assert!(
        line.contains("退避 3 件、破棄 7 件、失敗 0 件、保留 5 件")
            && line.contains("保留の上限 5 件、破棄の累計 7 件"),
        "{line}"
    );

    bring_back(&pool).await;
    assert_eq!(svc.flush_spool().await.unwrap().flushed, 5);
    let mut stored = entity_ids(&pool).await;
    stored.sort();
    assert_eq!(
        stored,
        ["0", "1", "1", "1", "2"],
        "the first three of the call"
    );
    assert_eq!(svc.spool_backlog().dropped, 7, "dropped stays counted");
}

/// One spool file cannot be written: it is counted in `failed`, the
/// entries after it are still spooled, and the flush writes those.
#[tokio::test]
async fn record_many_keeps_spooling_after_a_file_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let (lines, sink) = collecting_sink();
    let svc = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(2_000))
        .unwrap()
        .with_log_sink(sink);
    let spool = svc.spool.clone().unwrap();

    let ts = pending_ts(Dialect::Sqlite, SystemTime::now());
    let ids = many_ids(5);
    let pending: Vec<PendingEntry> = many_entries(&ids)
        .iter()
        .zip(super::ordered_pending_ids(5))
        .map(|(entry, id)| PendingEntry::new(entry, id, ts.clone()))
        .collect();
    // The third entry's temporary name is taken (by a directory), so its
    // file cannot be created.
    std::fs::create_dir(spool_dir.join(format!("{}.json.tmp", pending[2].pending_id))).unwrap();

    assert!(
        !spool
            .write_many(&svc.log, pending, "error: down".to_string())
            .await
    );
    assert_eq!(spool_files(&spool_dir).len(), 4);
    let backlog = svc.spool_backlog();
    assert_eq!((backlog.count, backlog.dropped, backlog.failed), (4, 0, 1));
    assert!(backlog
        .last_error
        .unwrap()
        .starts_with("保留ファイルの書き込みに失敗"));
    let logged = lines.lock().unwrap().clone();
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert!(
        logged[0].contains("退避 4 件、破棄 0 件、失敗 1 件、保留 4 件")
            && logged[0].contains("保留ファイルの書き込みに失敗"),
        "{}",
        logged[0]
    );

    assert_eq!(svc.flush_spool().await.unwrap().flushed, 4);
    assert_eq!(entity_ids(&pool).await, ["0", "1", "3", "4"]);
    assert_eq!(svc.flush_spool().await.unwrap().flushed, 0);
    assert_eq!(count_rows(&pool).await, 4);
}

/// The caller goes away while the entries are being stored: the work still
/// runs to its end. The file that cannot be written gives its slot back and
/// is counted, and the others are spooled and flushed once.
#[tokio::test]
async fn record_many_finishes_when_the_caller_is_cancelled() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(30_000))
        .unwrap();
    let spool = svc.spool.clone().unwrap();
    fail_on_entity(&pool, "0").await;

    let ts = pending_ts(Dialect::Sqlite, SystemTime::now());
    let ids = many_ids(40);
    let pending: Vec<PendingEntry> = many_entries(&ids)
        .iter()
        .zip(super::ordered_pending_ids(40))
        .map(|(entry, id)| PendingEntry::new(entry, id, ts.clone()))
        .collect();
    std::fs::create_dir(spool_dir.join(format!("{}.json.tmp", pending[2].pending_id))).unwrap();

    // Polled once (the work has started), then dropped.
    {
        let mut call = std::pin::pin!(svc.store_pending_many(&spool, pending));
        let polled = std::future::poll_fn(|cx| {
            std::task::Poll::Ready(std::future::Future::poll(call.as_mut(), cx).is_ready())
        })
        .await;
        assert!(!polled, "still running when it is dropped");
    }

    let give_up = Instant::now() + Duration::from_secs(60);
    while svc.spool_backlog().failed == 0 {
        assert!(Instant::now() < give_up, "the work stopped with the caller");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let backlog = svc.spool_backlog();
    assert_eq!((backlog.count, backlog.dropped, backlog.failed), (39, 0, 1));

    stop_failing(&pool).await;
    let report = svc.flush_spool().await.unwrap();
    assert_eq!((report.flushed, report.remaining), (39, 0));
    let expected: Vec<String> = ids.iter().filter(|id| *id != "2").cloned().collect();
    assert_eq!(entity_ids(&pool).await, expected);
    assert_eq!(svc.flush_spool().await.unwrap().flushed, 0);
    assert_eq!(count_rows(&pool).await, 39);
}

/// `try_record_many` never spools: its caller sees the error.
#[tokio::test]
async fn try_record_many_does_not_spool() {
    let tmp = tempfile::tempdir().unwrap();
    let db = file_db(tmp.path(), 4, true).await;
    let pool = db.as_sqlite().unwrap().clone();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db)
        .with_spool(&spool_dir, spool_config(2_000))
        .unwrap();
    take_offline(&pool).await;
    let ids = many_ids(3);
    assert!(svc.try_record_many(&many_entries(&ids)).await.is_err());
    assert!(spool_files(&spool_dir).is_empty());
}

// --- record_many on PostgreSQL (skipped unless BANTO_TEST_PG_URL is set;
// the names keep the `pg_audit_spool` prefix CI filters on) -----------------

#[cfg(feature = "postgres")]
async fn pg_entity_ids(db: &Db) -> Vec<String> {
    sqlx::query_scalar("SELECT entity_id FROM audit_log ORDER BY id")
        .fetch_all(db.as_postgres().unwrap())
        .await
        .unwrap()
}

/// Without a spool: 1,000 rows in order with the DEFAULT `ts`, and a
/// failure in a later statement (an `actor_id` beyond the column's
/// `INTEGER`) leaves no row.
#[cfg(feature = "postgres")]
#[tokio::test]
async fn pg_audit_spool_record_many_without_a_spool_is_one_transaction() {
    let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
        return;
    };
    let schema = format!("banto_1362a_{}", std::process::id());
    let (admin, db) = pg_scoped(&url, &schema).await;
    let svc = AuditLogService::new(db.clone());

    let ids = many_ids(1_000);
    let mut entries = many_entries(&ids);
    entries[900].actor_id = Some(i64::MAX);
    assert!(svc.try_record_many(&entries).await.is_err());
    assert!(!svc.record_many_confirmed(&entries).await);
    assert_eq!(pg_count(&db).await, 0);

    entries[900].actor_id = Some(7);
    svc.try_record_many(&entries).await.unwrap();
    assert_eq!(pg_entity_ids(&db).await, ids);
    let distinct_ts: i64 = sqlx::query_scalar("SELECT COUNT(DISTINCT ts) FROM audit_log")
        .fetch_one(db.as_postgres().unwrap())
        .await
        .unwrap();
    assert_eq!(distinct_ts, 1, "one transaction, one now()");
    pg_drop_schema(&admin, &schema).await;
}

/// With a spool: a committed call keeps the order and stores the `ts`
/// text of the instant; a failing one spools every entry, and flushing
/// (twice) writes each once, in order.
#[cfg(feature = "postgres")]
#[tokio::test]
async fn pg_audit_spool_record_many_round_trip_after_a_failing_write() {
    let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
        return;
    };
    let schema = format!("banto_1362b_{}", std::process::id());
    let (admin, db) = pg_scoped(&url, &schema).await;
    let pool = db.as_postgres().unwrap().clone();
    let tmp = tempfile::tempdir().unwrap();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db.clone())
        .with_spool(&spool_dir, spool_config(30_000))
        .unwrap();

    let ids = many_ids(1_000);
    let entries = many_entries(&ids);
    assert!(svc.record_many_confirmed(&entries).await);
    assert_eq!(pg_entity_ids(&db).await, ids);
    assert!(spool_files(&spool_dir).is_empty());
    sqlx::query("TRUNCATE audit_log")
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query("ALTER TABLE audit_log RENAME TO audit_log_offline")
        .execute(&pool)
        .await
        .unwrap();
    assert!(svc.record_many_confirmed(&entries[..200]).await);
    let files = spool_files(&spool_dir);
    assert_eq!(files.len(), 200);
    let ts = read_spool_file(&spool_dir, &files[0])["ts"]
        .as_str()
        .unwrap()
        .to_string();
    sqlx::query("ALTER TABLE audit_log_offline RENAME TO audit_log")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(pg_count(&db).await, 0);

    assert_eq!(svc.flush_spool().await.unwrap().flushed, 200);
    assert_eq!(pg_entity_ids(&db).await, ids[..200]);
    let expected: String = sqlx::query_scalar("SELECT CAST(CAST($1 AS timestamptz) AS text)")
        .bind(&ts)
        .fetch_one(&pool)
        .await
        .unwrap();
    let stored: Vec<String> = sqlx::query_scalar("SELECT DISTINCT ts FROM audit_log")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(stored, [expected]);

    assert_eq!(
        svc.flush_spool().await.unwrap(),
        SpoolFlushReport::default()
    );
    assert_eq!(pg_count(&db).await, 200);
    pg_drop_schema(&admin, &schema).await;
}

/// The hang on PostgreSQL (a table lock): one wait for the call, every
/// entry spooled, the transaction commits once the lock is gone, and the
/// flush adds no second row.
#[cfg(feature = "postgres")]
#[tokio::test]
async fn pg_audit_spool_record_many_after_a_hang_does_not_duplicate_the_late_insert() {
    let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
        return;
    };
    let schema = format!("banto_1362c_{}", std::process::id());
    let (admin, db) = pg_scoped(&url, &schema).await;
    let pool = db.as_postgres().unwrap().clone();
    let tmp = tempfile::tempdir().unwrap();
    let spool_dir = tmp.path().join("spool");
    let svc = AuditLogService::new(db.clone())
        .with_spool(&spool_dir, spool_config(300))
        .unwrap();

    let ids = many_ids(150);
    let entries = many_entries(&ids);
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE audit_log IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *lock)
        .await
        .unwrap();
    assert!(svc.record_many_confirmed(&entries).await);
    assert_eq!(spool_files(&spool_dir).len(), 150);
    assert_eq!(svc.spool_backlog().last_error.as_deref(), Some("timeout"));
    lock.rollback().await.unwrap();

    assert!(eventually(|| async { pg_count(&db).await == 150 }).await);
    let flusher = AuditLogService::new(db.clone())
        .with_spool(&spool_dir, spool_config(30_000))
        .unwrap();
    assert_eq!(flusher.flush_spool().await.unwrap().flushed, 150);
    assert_eq!(pg_entity_ids(&db).await, ids, "no second row, same order");
    pg_drop_schema(&admin, &schema).await;
}

/// The flush wrote some entries before the late transaction reached
/// them: the transaction skips those rows and commits the rest, and a
/// flush of all of them afterwards adds nothing.
#[cfg(feature = "postgres")]
#[tokio::test]
async fn pg_audit_spool_record_many_late_insert_skips_rows_a_flush_already_wrote() {
    let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
        return;
    };
    let schema = format!("banto_1362d_{}", std::process::id());
    let (admin, db) = pg_scoped(&url, &schema).await;
    let ts = pending_ts(Dialect::Postgres, SystemTime::now());
    let ids = many_ids(100);
    let pending: Vec<PendingEntry> = many_entries(&ids)
        .iter()
        .zip(super::ordered_pending_ids(100))
        .map(|(entry, id)| PendingEntry::new(entry, id, ts.clone()))
        .collect();
    for entry in pending.iter().step_by(3) {
        super::insert_pending(&db, entry, true).await.unwrap();
    }
    super::insert_pending_many(&db, &pending).await.unwrap();
    assert_eq!(pg_count(&db).await, 100);
    for entry in &pending {
        super::insert_pending(&db, entry, true).await.unwrap();
    }
    assert_eq!(pg_count(&db).await, 100);
    pg_drop_schema(&admin, &schema).await;
}
