//! App-layer PostgreSQL smoke test (V2 "PostgreSQL アプリ全体対応", PR3).
//!
//! This is the first place the whole app service stack is exercised against a
//! real PostgreSQL server: `init_db_from_target` runs `migrations-postgres` +
//! the demo seed, then the four core services (`items`/`users`/`settings`/
//! `audit`) perform representative CRUD. It proves the strict-typed Postgres
//! DDL and the service layer's Postgres enum-dispatch arms actually work
//! end-to-end - not just that they compile (which PR2 already guaranteed).
//!
//! Gated two ways so it never breaks a PostgreSQL-less build:
//! - The whole file is `#![cfg(feature = "postgres")]`, so a default
//!   (SQLite-only) build does not even compile it.
//! - At runtime it early-returns unless `BANTO_TEST_PG_URL` is set, so a local
//!   `cargo test --features postgres` with no server still passes. CI's
//!   `app-postgres` job sets the env var against a `postgres:16` service
//!   container (mirroring the existing `storage-postgres` job).
#![cfg(feature = "postgres")]

use admin_template_core::audit::{AuditEntry, AuditLogService};
use admin_template_core::backup::BackupService;
use admin_template_core::db::{init_db_from_target, init_db_from_target_with_pg_max_connections};
use admin_template_core::items::{
    BulkDeleteItem, BulkDeleteTarget, BulkUpdateRequest, ImportResult, ItemImportRow, ItemInput,
    ItemsService,
};
use admin_template_core::settings::SettingsService;
use admin_template_core::users::{Role, UserKind, UsersService};
use banto_core::ListParams;
use std::path::PathBuf;

mod ui_settings_cases;

/// Drop every table and helper function this app owns (plus sqlx's migration
/// bookkeeping) so the smoke test starts from a clean schema even if a
/// previous run left state behind. `CASCADE` also drops the identity sequences. Uses the public
/// `connect_postgres` helper to get a raw pool for the DDL.
async fn reset_schema(url: &str) {
    let pool = banto_storage::connect_postgres(url)
        .await
        .expect("connect for schema reset");
    for stmt in [
        "DROP TABLE IF EXISTS attachments, audit_log, ui_settings, user_permissions, users, settings, items CASCADE",
        // Issue #938 (`0016_config_drafts.sql`). `IF EXISTS`, so this also holds
        // in an app that removed the option.
        "DROP TABLE IF EXISTS config_locks, config_drafts, config_history, config_published CASCADE",
        // Issue #1266 (`0018_message_overrides.sql`, `0019_message_languages.sql`).
        "DROP TABLE IF EXISTS message_overrides, message_languages CASCADE",
        // Issue #1295 (0020_machine_tokens.sql).
        "DROP TABLE IF EXISTS machine_tokens CASCADE",
        // Issue #1361 (`0026_trash.sql`).
        "DROP TABLE IF EXISTS trash CASCADE",
        // [scaffold:line-items] begin
        // Issue #1360 (`0025_quotes.sql`, the line-items sample).
        "DROP TABLE IF EXISTS quote_lines, quotes CASCADE",
        // [scaffold:line-items] end
        // [scaffold:comments] begin
        // Issue #1365 (`0027_record_comments.sql`).
        "DROP TABLE IF EXISTS record_comments CASCADE",
        // [scaffold:comments] end
        "DROP FUNCTION IF EXISTS banto_audit_parent_detail(TEXT, TEXT)",
        "DROP TABLE IF EXISTS _sqlx_migrations",
    ] {
        sqlx::query(stmt)
            .execute(&pool)
            .await
            .expect("drop for reset");
    }
    pool.close().await;
}

#[tokio::test]
async fn app_layer_crud_round_trips_on_postgres() {
    let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
        eprintln!("pg_smoke: BANTO_TEST_PG_URL unset - skipping (no PostgreSQL server)");
        return;
    };

    reset_schema(&url).await;

    // v8.0.0 baseline rebuild (ADR-0034 §9, plan §4.1): a v7.11.0 database is
    // refused with the explicit message before any new migration touches it.
    a_v7_database_is_refused_on_postgres(&url).await;
    reset_schema(&url).await;

    // Issue #1195 stage B4 (ADR-0042 §8): `0017` adds `audit_log.actor_uid`
    // and leaves the rows that were already there NULL.
    migration_0017_leaves_existing_audit_rows_null_on_postgres(&url).await;
    reset_schema(&url).await;

    // migrations-postgres + deterministic 1,000-row seed.
    let db = init_db_from_target(&url)
        .await
        .expect("init_db_from_target should run migrations-postgres and seed");
    the_baseline_schema_holds_on_postgres(&db).await;
    the_first_boot_seed_runs_once_on_postgres(&db).await;
    // ADR-0034 §7/§10: the first administrator comes from the offline CLI
    // (never started database -> CLI -> start -> login), beside the built-in row.
    let existing = the_first_admin_cli_on_postgres(&url, &db).await;
    assert_eq!(existing.auth_epoch, 0);
    period_filter_uses_the_collate_c_index(&url).await;

    // --- items: seed count, create, update, list, delete ---------------------
    // The `updated_at` date is bound from the app side (local date), so pin it
    // and check it round-trips through the TEXT column unchanged.
    let items = ItemsService::new(db.clone()).with_today(|| "2031-02-03".to_string());

    let seeded = items
        .list(ListParams::default())
        .await
        .expect("items list after seed");
    assert_eq!(
        seeded.total_count, 1_000,
        "seed should insert exactly 1,000 rows"
    );

    // A create must land AFTER the seeded ids (the seed took 1..=1000
    // from the identity sequence), proving id order == insertion
    // order still holds.
    let created = items
        .create(ItemInput {
            name: "テスト商品".to_string(),
            price: 123,
            stock: 7,
            version: None,
        })
        .await
        .expect("items create");
    assert!(
        created.id > 1_000,
        "new id must be past the seed, got {}",
        created.id
    );
    assert_eq!(created.price, 123);
    assert_eq!(
        created.updated_at.len(),
        10,
        "updated_at is a YYYY-MM-DD date"
    );
    assert_eq!(created.updated_at, "2031-02-03");

    let updated = items
        .update(
            created.id,
            ItemInput {
                name: "テスト商品(改)".to_string(),
                price: 200,
                stock: 3,
                version: None,
            },
        )
        .await
        .expect("items update");
    assert_eq!(updated.price, 200);
    assert_eq!(updated.stock, 3);
    // Issue #638: migration 0011's BIGINT `version` - 1 on create, +1 per
    // update; a stale version is a Conflict (the FOR UPDATE read path).
    assert_eq!(created.version, 1);
    assert_eq!(updated.version, 2);
    let stale = items
        .update(
            created.id,
            ItemInput {
                name: "古い版".to_string(),
                price: 1,
                stock: 1,
                version: Some(1),
            },
        )
        .await;
    assert!(
        matches!(stale, Err(banto_core::BantoError::Conflict { .. })),
        "stale update must conflict, got {stale:?}"
    );
    let stale_delete = items.delete_returning_previous(created.id, Some(1)).await;
    assert!(
        matches!(stale_delete, Err(banto_core::BantoError::Conflict { .. })),
        "stale delete must conflict, got {stale_delete:?}"
    );

    let removed_item = items
        .delete_returning_previous(created.id, Some(2))
        .await
        .expect("items delete returning previous");
    assert_eq!(
        removed_item, updated,
        "the RETURNING row uses TEXT updated_at"
    );
    let after_delete = items
        .list(ListParams::default())
        .await
        .expect("items list after delete");
    assert_eq!(after_delete.total_count, 1_000);

    // --- folded search (#1357): the Postgres expression on the items list ----
    let folded = items
        .create(ItemInput {
            name: "ｳﾞｨﾝﾃｰｼﾞ Ａ１".to_string(),
            price: 1,
            stock: 1,
            version: None,
        })
        .await
        .expect("create folded row");
    let found = items
        .list(ListParams {
            search: Some("ゔぃんてーじ a1".to_string()),
            ..Default::default()
        })
        .await
        .expect("folded search");
    assert_eq!(found.total_count, 1);
    assert_eq!(found.rows[0].id, folded.id);
    items
        .delete_returning_previous(folded.id, Some(folded.version))
        .await
        .expect("remove the folded row");

    // --- items bulk update (Issue #1362): the Postgres arm of the transaction
    // (`ORDER BY id FOR UPDATE` read of the ids, then one
    // `UPDATE ... WHERE id IN (...) RETURNING`). Its three rows are deleted
    // at the end, so the table is at the 1,000 seeded rows again.
    let mut bulk = Vec::new();
    for name in ["一括更新A", "一括更新B", "一括更新C"] {
        bulk.push(
            items
                .create(ItemInput {
                    name: name.to_string(),
                    price: 1,
                    stock: 1,
                    version: None,
                })
                .await
                .expect("create bulk update row"),
        );
    }
    let bulk_update = |last_version: i64| {
        BulkUpdateRequest::from_value(serde_json::json!({
            "kind": "ids",
            // Named in the other order than the ids.
            "items": [
                { "id": bulk[2].id, "version": last_version },
                { "id": bulk[1].id, "version": 1 },
                { "id": bulk[0].id, "version": 1 },
            ],
            "changes": { "price": 1, "stock": 42 },
        }))
        .expect("bulk update request")
    };
    let stale_update = items.bulk_update(&bulk_update(9)).await;
    assert!(
        matches!(stale_update, Err(banto_core::BantoError::Conflict { .. })),
        "a stale version must refuse the whole bulk update, got {stale_update:?}"
    );
    for row in &bulk {
        assert_eq!(
            &items.get(row.id).await.expect("row after a refusal"),
            row,
            "the bulk update is all-or-nothing"
        );
    }
    // One row already has the stock: it is left alone.
    let already = items
        .update(
            bulk[1].id,
            ItemInput {
                name: bulk[1].name.clone(),
                price: 1,
                stock: 42,
                version: Some(1),
            },
        )
        .await
        .expect("single update before the bulk update");
    let request = BulkUpdateRequest::from_value(serde_json::json!({
        "kind": "ids",
        "items": [
            { "id": bulk[2].id, "version": 1 },
            { "id": bulk[1].id, "version": 2 },
            { "id": bulk[0].id, "version": 1 },
        ],
        "changes": { "price": 1, "stock": 42 },
    }))
    .expect("bulk update request");
    let bulk_updated = items.bulk_update(&request).await.expect("bulk update");
    assert_eq!(bulk_updated.unchanged, 1);
    assert_eq!(
        bulk_updated
            .changed
            .iter()
            .map(|(before, after)| (before.id, before.stock, after.stock, after.version))
            .collect::<Vec<_>>(),
        vec![(bulk[0].id, 1, 42, 2), (bulk[2].id, 1, 42, 2)],
        "the written rows, in the order of the ids"
    );
    assert_eq!(
        items.get(bulk[1].id).await.expect("the untouched row"),
        already
    );
    items
        .bulk_delete(&BulkDeleteTarget::Ids {
            items: bulk
                .iter()
                .map(|row| BulkDeleteItem {
                    id: row.id,
                    version: None,
                })
                .collect(),
        })
        .await
        .expect("remove the bulk update rows");

    // --- items bulk delete (Issue #713): the Postgres arm of the transaction --
    // (FOR UPDATE read of the ids, then a chunked `DELETE ... WHERE id IN`).
    // Leaves the table at the 1,000 seeded rows again.
    let mut bulk = Vec::new();
    for name in ["一括A", "一括B", "一括C"] {
        bulk.push(
            items
                .create(ItemInput {
                    name: name.to_string(),
                    price: 1,
                    stock: 1,
                    version: None,
                })
                .await
                .expect("create bulk row"),
        );
    }
    let ids_target = |last_version: i64| BulkDeleteTarget::Ids {
        items: vec![
            BulkDeleteItem {
                id: bulk[0].id,
                version: Some(1),
            },
            BulkDeleteItem {
                id: bulk[1].id,
                version: Some(last_version),
            },
        ],
    };
    let stale_bulk = items.bulk_delete(&ids_target(9)).await;
    assert!(
        matches!(stale_bulk, Err(banto_core::BantoError::Conflict { .. })),
        "a stale version must refuse the whole bulk delete, got {stale_bulk:?}"
    );
    assert!(
        items.get(bulk[0].id).await.is_ok(),
        "the bulk delete is all-or-nothing"
    );
    assert_eq!(
        items.bulk_delete(&ids_target(1)).await.expect("bulk ids"),
        vec![bulk[0].id, bulk[1].id]
    );
    assert_eq!(
        items
            .bulk_delete(&BulkDeleteTarget::Ids {
                items: vec![BulkDeleteItem {
                    id: bulk[2].id,
                    version: Some(1),
                }],
            })
            .await
            .expect("bulk single id"),
        vec![bulk[2].id]
    );
    let after_bulk = items
        .list(ListParams::default())
        .await
        .expect("items list after bulk delete");
    assert_eq!(after_bulk.total_count, 1_000);

    // --- items bulk update against bulk delete (Issue #1362): the same 600 rows
    // - two `SELECT ... FOR UPDATE` chunks each - named in opposite orders by
    // two requests at the same time. Both lock in the order of the ids, so one
    // waits for the other and is then refused as a whole; locking in the order
    // of the request could end in a deadlock (a `Storage` error).
    for round in 0..4 {
        let rows = (0..600)
            .map(|n| ItemImportRow {
                id: None,
                name: format!("同時{round}-{n}"),
                price: 1,
                stock: 1,
            })
            .collect();
        let seeded = items.import(rows).await.expect("seed concurrent rows");
        assert!(seeded.errors.is_empty());
        let concurrent = || async {
            let mut rows = items
                .list(ListParams::default())
                .await
                .expect("list concurrent rows")
                .rows;
            rows.retain(|row| row.name.starts_with("同時"));
            rows.sort_by_key(|row| row.id);
            rows
        };
        let before = concurrent().await;
        assert_eq!(before.len(), 600);
        let request = BulkUpdateRequest::from_value(serde_json::json!({
            "kind": "ids",
            "items": before
                .iter()
                .map(|row| serde_json::json!({ "id": row.id, "version": row.version }))
                .collect::<Vec<_>>(),
            "changes": { "stock": 7 },
        }))
        .expect("concurrent bulk update request");
        let target = BulkDeleteTarget::Ids {
            items: before
                .iter()
                .rev()
                .map(|row| BulkDeleteItem {
                    id: row.id,
                    version: Some(row.version),
                })
                .collect(),
        };
        // Each goes first in half of the rounds.
        let (update, delete) = if round % 2 == 0 {
            tokio::join!(items.bulk_update(&request), items.bulk_delete(&target))
        } else {
            let (delete, update) =
                tokio::join!(items.bulk_delete(&target), items.bulk_update(&request));
            (update, delete)
        };
        let after = concurrent().await;
        match (update, delete) {
            (Ok(updated), Err(banto_core::BantoError::Conflict { .. })) => {
                assert_eq!((updated.changed.len(), updated.unchanged), (600, 0));
                assert_eq!(after.len(), 600, "the refused delete removed nothing");
                assert!(after.iter().all(|row| (row.stock, row.version) == (7, 2)));
                items
                    .bulk_delete(&BulkDeleteTarget::Ids {
                        items: after
                            .iter()
                            .map(|row| BulkDeleteItem {
                                id: row.id,
                                version: Some(row.version),
                            })
                            .collect(),
                    })
                    .await
                    .expect("remove the concurrent rows");
            }
            (Err(banto_core::BantoError::Conflict { .. }), Ok(deleted)) => {
                assert_eq!(deleted.len(), 600);
                assert!(after.is_empty(), "the refused update left no row behind");
            }
            (update, delete) => panic!(
                "exactly one must win and the other be a conflict: update {:?}, delete {:?}",
                update.map(|updated| updated.changed.len()),
                delete.map(|ids| ids.len())
            ),
        }
    }

    // --- items import: round-trip + all-or-nothing rollback (spec M15) --------
    // Exercises `import_apply_postgres` - the hand-written Postgres mirror of
    // the SQLite transaction body that no other test or CI path reached
    // (M-review 2026-08 M-12). Both of its branches (commit / rollback) run
    // here against real Postgres.
    //
    // Round-trip: two INSERTs (`id: None`) plus one UPDATE of a seeded row
    // (ids 1..=1000) commit together.
    let import_ok = items
        .import(vec![
            ItemImportRow {
                id: None,
                name: "取込A".to_string(),
                price: 111,
                stock: 1,
            },
            ItemImportRow {
                id: None,
                name: "取込B".to_string(),
                price: 222,
                stock: 2,
            },
            ItemImportRow {
                id: Some(1),
                name: "既存1(改)".to_string(),
                price: 333,
                stock: 3,
            },
        ])
        .await
        .expect("items import (round-trip)");
    assert_eq!(
        import_ok,
        ImportResult {
            created: 2,
            updated: 1,
            errors: Vec::new(),
        }
    );
    let after_import = items
        .list(ListParams::default())
        .await
        .expect("items list after import");
    assert_eq!(
        after_import.total_count, 1_002,
        "the two INSERTs in the batch committed"
    );
    let seeded_one = items.get(1).await.expect("get updated seed row");
    assert_eq!(
        seeded_one.price, 333,
        "the UPDATE in the same batch committed too"
    );

    // All-or-nothing rollback: a batch whose second row UPDATEs a NON-existent
    // id (so `rows_affected == 0`) must roll the WHOLE thing back - the
    // otherwise-valid INSERT before it must NOT land, and `import` returns
    // `Ok(ImportResult { errors })`, not `Err`. NOTE: the trigger has to be a
    // missing-id UPDATE, not a bad-value row - validation runs BEFORE any
    // transaction opens, so a validation error never reaches
    // `import_apply_postgres`'s rollback branch.
    let import_rollback = items
        .import(vec![
            ItemImportRow {
                id: None,
                name: "巻き戻るはず".to_string(),
                price: 999,
                stock: 9,
            },
            ItemImportRow {
                id: Some(10_000_000),
                name: "存在しないid".to_string(),
                price: 1,
                stock: 1,
            },
        ])
        .await
        .expect("items import rollback returns Ok(with errors), never Err");
    assert_eq!(import_rollback.created, 0);
    assert_eq!(import_rollback.updated, 0);
    assert_eq!(
        import_rollback.errors.len(),
        1,
        "only the missing-id row is an error"
    );
    assert_eq!(
        import_rollback.errors[0].row, 1,
        "0-based index of the failing row"
    );
    let after_rollback = items
        .list(ListParams::default())
        .await
        .expect("items list after rollback");
    assert_eq!(
        after_rollback.total_count, 1_002,
        "the valid INSERT in the rolled-back batch must not have landed"
    );

    // --- users: create + list ------------------------------------------------
    let users = UsersService::new(db.clone());
    let identity = users
        .create_user("alice", "correct horse battery", "Alice", Role::Editor)
        .await
        .expect("users create_user");
    assert_eq!(identity.username, "alice");
    let listed_users = users.list_users().await.expect("users list");
    assert!(
        listed_users.iter().any(|u| u.username == "alice"),
        "created user should appear in list"
    );

    // --- users: auth_epoch (Issue #204, migration 0007) ---------------------
    // The Postgres arms of the epoch writes: `CASE WHEN role = $2` reuses a
    // text parameter, and `RETURNING auth_epoch` decodes BIGINT -> i64.
    assert_eq!(identity.auth_epoch, 0);
    let epoch = |users: UsersService| async move {
        users
            .get_by_username("alice")
            .await
            .expect("users get_by_username")
            .expect("alice exists")
            .auth_epoch
    };
    users
        .update_user(identity.id, "Alice A.", Role::Editor)
        .await
        .expect("users update_user (name only)");
    assert_eq!(epoch(users.clone()).await, 0, "a name edit keeps sessions");
    users
        .update_user(identity.id, "Alice A.", Role::Viewer)
        .await
        .expect("users update_user (role)");
    assert_eq!(epoch(users.clone()).await, 1, "a role change ends sessions");
    let changed = users
        .change_password("alice", "correct horse battery", "battery staple horse")
        .await
        .expect("users change_password");
    assert_eq!(changed, 2);
    users
        .reset_password(identity.id, "reset horse battery")
        .await
        .expect("users reset_password");
    assert_eq!(epoch(users.clone()).await, 3);
    let verified = users
        .verify("alice", "reset horse battery")
        .await
        .expect("users verify")
        .expect("alice verifies with the reset password");
    assert_eq!(verified.auth_epoch, 3);
    // Issue #651 (migration 0012): the BIGINT `version` decodes into i64, two
    // updates took it 1 -> 3 (the password changes above left it alone), and a
    // stale version conflicts inside the write transaction.
    //
    // Issue #697 (migration 0013): grant two permissions (version 3 -> 4),
    // read them back through the session read, the admin listing and the
    // update path, then let the delete below cascade them away.
    let catalog = admin_template_core::users::PermissionCatalog::empty()
        .register("equipment.operate", "perm.operate", "perm.operate_desc")
        .unwrap()
        .register("alarm.ack", "perm.ack", "perm.ack_desc")
        .unwrap();
    let perm_users = users.clone().with_permission_catalog(catalog);
    let key = |raw: &str| admin_template_core::users::PermissionKey::parse(raw).unwrap();
    let diff = perm_users
        .set_permissions(
            identity.id,
            &[key("equipment.operate"), key("alarm.ack")],
            Some(3),
            "smoke-admin",
        )
        .await
        .expect("set_permissions on postgres");
    assert_eq!(diff.added.len(), 2);
    assert!(perm_users
        .session_permissions(identity.id)
        .await
        .unwrap()
        .has(&key("alarm.ack")));
    // The catalog-less service holds none (unregistered = not held), but the
    // stored rows are listed.
    assert!(users
        .session_permissions(identity.id)
        .await
        .unwrap()
        .is_empty());
    let listed = users
        .list_users()
        .await
        .unwrap()
        .into_iter()
        .find(|u| u.id == identity.id)
        .unwrap();
    assert_eq!(listed.version, 4);
    assert_eq!(
        users.permissions_by_user().await.unwrap().get(&identity.id),
        Some(&vec![key("alarm.ack"), key("equipment.operate")])
    );
    let unknown = perm_users
        .set_permissions(identity.id, &[key("other.thing")], Some(4), "smoke-admin")
        .await;
    assert!(
        matches!(unknown, Err(banto_core::BantoError::Validation { .. })),
        "{unknown:?}"
    );
    let outcome = perm_users
        .update_user_with_permissions(
            identity.id,
            "Alice A.",
            Role::Viewer,
            Some(&[key("equipment.operate"), key("alarm.ack")]),
            Some(4),
            "smoke-admin",
        )
        .await
        .expect("update_user_with_permissions on postgres");
    assert!(outcome.permission_diff.is_empty());
    assert_eq!(outcome.updated.version, 5);

    let stale = users
        .delete_user_checked_returning_previous(identity.id, Some(existing.id), Some(1))
        .await;
    assert!(
        matches!(stale, Err(banto_core::BantoError::Conflict { .. })),
        "stale version must conflict: {stale:?}"
    );
    let removed_user = users
        .delete_user_checked_returning_previous(identity.id, Some(existing.id), Some(5))
        .await
        .expect("users delete returning previous");
    assert_eq!(removed_user.version, 5);

    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_permissions WHERE user_id = $1")
        .bind(identity.id)
        .fetch_one(db.as_postgres().unwrap())
        .await
        .unwrap();
    assert_eq!(left, 0, "ON DELETE CASCADE on postgres");
    assert_eq!(removed_user.username, "alice");
    assert_eq!(removed_user.display_name, "Alice A.");
    assert_eq!(removed_user.role, Role::Viewer);
    assert!(
        !removed_user.created_at.is_empty(),
        "created_at decodes as TEXT"
    );

    // --- settings: set + get -------------------------------------------------
    let settings = SettingsService::new(db.clone());
    settings
        .set("smoke.key", "smoke.value")
        .await
        .expect("settings set");
    let got = settings.get("smoke.key").await.expect("settings get");
    assert_eq!(got.as_deref(), Some("smoke.value"));
    // `set_auth_config` writes its four keys in ONE transaction (`set_many`,
    // freshness audit of #266 P2-3): the round trip on PostgreSQL.
    let mut auth = settings.auth_config().await.expect("auth config");
    auth.disabled = true;
    auth.disabled_role = Role::Viewer;
    settings
        .set_auth_config(&auth)
        .await
        .expect("set_auth_config");
    let auth = settings.auth_config().await.expect("auth config again");
    assert!(auth.disabled);
    assert_eq!(auth.disabled_role, Role::Viewer);
    let disabled_catalog = admin_template_core::users::PermissionCatalog::empty()
        .register("alarm.ack", "perm.ack", "perm.ack_desc")
        .unwrap();
    settings
        .set_auth_disabled_permissions(&["alarm.ack".to_string()], &disabled_catalog)
        .await
        .expect("auth.disabled_permissions write on postgres");
    assert_eq!(
        settings.auth_disabled_permissions().await.unwrap(),
        vec![key("alarm.ack")]
    );

    // --- audit: record, list, prune (both branches) --------------------------
    let audit = AuditLogService::new(db.clone());
    for i in 0..3 {
        audit
            .try_record(AuditEntry {
                actor_username: Some("alice"),
                actor_id: None,
                actor_role: Some("editor"),
                actor_kind: None,
                actor_uid: None,
                action: "create",
                resource: "items",
                entity_id: Some(&i.to_string()),
                detail: None,
                origin: "rest",
                result: "ok",
            })
            .await
            .expect("audit try_record");
    }
    let audit_rows = audit.list(ListParams::default()).await.expect("audit list");
    assert_eq!(audit_rows.total_count, 3, "three audit rows recorded");

    // retention_days > 0 exercises the `ts::timestamptz < NOW() - interval`
    // Postgres path; our entries are "now", so a 1-day cutoff deletes nothing
    // (the point is that the TEXT->timestamptz cast does not error).
    let deleted_by_age = audit
        .prune(Some(1), None)
        .await
        .expect("audit prune by age");
    assert_eq!(deleted_by_age, 0);

    // retention_rows keeps only the newest row, deleting the two oldest by id
    // (id order == insertion order via IDENTITY).
    let deleted_by_rows = audit
        .prune(None, Some(1))
        .await
        .expect("audit prune by rows");
    assert_eq!(deleted_by_rows, 2);
    let remaining = audit
        .list(ListParams::default())
        .await
        .expect("audit list after prune");
    assert_eq!(remaining.total_count, 1);

    audit_snapshot_boundary_on_postgres(&audit, &db).await;
    audit_related_record_history_on_postgres(&audit, &db).await;

    concurrent_admin_removals_on_postgres(&url).await;
    ui_settings_conditional_writes_on_postgres(&url).await;
    shared_views_conditional_writes_on_postgres(&db).await;
    // [scaffold:config-drafts] begin
    config_drafts_on_postgres(&db).await;
    // [scaffold:config-drafts] end
    // [scaffold:line-items] begin
    quotes_on_postgres(&db).await;
    // [scaffold:line-items] end
    // [scaffold:comments] begin
    comments_on_postgres(&db).await;
    comments_of_a_parent_that_goes_on_postgres(&db).await;
    // [scaffold:comments] end
    message_overrides_on_postgres(&db).await;
    restoring_a_row_by_its_id_on_postgres(&db).await;
    trash_on_postgres(&db).await;
    items_trash_on_postgres(&db).await;
    seeding_again_uses_new_ids_on_postgres(&url, &db).await;

    // --- backup: SQLite-only, so every op must Err (never panic) on Postgres --
    // V2 owner decision D3 (PR4): backup/restore is a SQLite-only feature.
    // Against a Postgres handle each public operation returns `Err` instead of
    // the old `sqlite_pool()` `expect` panic. The `db_path` here is irrelevant
    // (the backend gate fires before any filesystem access), so a placeholder
    // name is fine.
    let backup = BackupService::new(PathBuf::from("banto-unused.sqlite3"), db.clone());
    assert!(
        backup.create().await.is_err(),
        "backup create must error on Postgres, not panic"
    );
    assert!(
        backup.list().await.is_err(),
        "backup list must error on Postgres"
    );
    assert!(
        backup.read("banto-anything.sqlite3").await.is_err(),
        "backup read must error on Postgres"
    );
    assert!(
        backup
            .stage_restore_from_file("banto-anything.sqlite3")
            .await
            .is_err(),
        "stage_restore_from_file must error on Postgres"
    );
    assert!(
        backup.stage_restore_from_bytes(b"anything").await.is_err(),
        "stage_restore_from_bytes must error on Postgres"
    );
    assert!(
        backup
            .import_from_bytes("banto-anything.sqlite3", b"anything")
            .await
            .is_err(),
        "import_from_bytes must error on Postgres"
    );
    assert!(
        backup.cancel_pending_restore().await.is_err(),
        "cancel_pending_restore must error on Postgres"
    );
    assert!(
        backup.pending_restore().await.is_none(),
        "pending_restore reports nothing staged on Postgres"
    );

    smallest_allowed_pool_starts_and_writes(&url).await;
}

/// Issue #1333: the smallest `BANTO_PG_MAX_CONNECTIONS` that `banto-serve`
/// takes (2) is enough for a start on an empty database and for audited writes,
/// two of them at once. Called at the end of the test above (the schema is
/// shared); a pool that waits for itself fails here by timing out.
async fn smallest_allowed_pool_starts_and_writes(url: &str) {
    reset_schema(url).await;
    tokio::time::timeout(std::time::Duration::from_secs(120), async {
        let db = init_db_from_target_with_pg_max_connections(url, Some(2))
            .await
            .expect("start with 2 connections");
        let pool = db.as_postgres().unwrap();
        assert_eq!(pool.options().get_max_connections(), 2);

        let users = UsersService::new(db.clone());
        let audit = AuditLogService::new(db.clone());
        let write = |name: &'static str| {
            let (users, audit) = (&users, &audit);
            async move {
                users
                    .create_user(name, "correct horse battery", name, Role::Editor)
                    .await
                    .expect("create_user");
                audit
                    .try_record(AuditEntry {
                        actor_username: Some(name),
                        actor_id: None,
                        actor_role: Some("editor"),
                        actor_kind: None,
                        actor_uid: None,
                        action: "create",
                        resource: "users",
                        entity_id: None,
                        detail: None,
                        origin: "rest",
                        result: "ok",
                    })
                    .await
                    .expect("audit try_record");
            }
        };
        tokio::join!(write("poola"), write("poolb"));
        let rows = audit.list(ListParams::default()).await.expect("audit list");
        assert_eq!(rows.total_count, 2);
        pool.close().await;
    })
    .await
    .expect("2 connections must be enough");
}

async fn audit_related_record_history_on_postgres(audit: &AuditLogService, db: &banto_storage::Db) {
    use banto_core::{FilterOp, FilterState, Pagination, SortDirection, SortState};
    use serde_json::json;

    // Audit entity IDs are TEXT. Namespace this fixture so later smoke
    // additions cannot accidentally enter the same record history.
    const TARGET_ID: &str = "pg-hist-42";
    for (resource, entity_id, detail) in [
        ("items", TARGET_ID, None),
        (
            "attachments",
            "pg-hist-a101",
            Some(json!({ "parentResource": "items", "parentId": TARGET_ID, "fileName": "a.txt" })),
        ),
        (
            "attachments",
            "pg-hist-a102",
            Some(json!({ "parentResource": "items", "parentId": "pg-hist-420" })),
        ),
        (
            "attachments",
            "pg-hist-a103",
            Some(json!({ "parentResource": "items", "parentId": 42 })),
        ),
        (
            "attachments",
            "pg-hist-a105",
            Some(json!({ "parentResource": "items", "parentId": "\u{0000}" })),
        ),
        (
            "attachments",
            "pg-hist-a106",
            Some(
                json!({ "parentResource": "items", "parentId": TARGET_ID, "fileName": "\u{0000}" }),
            ),
        ),
        (
            "attachments",
            "pg-hist-a107",
            Some(json!({ "parentResource": "items", "parentId": 42.5 })),
        ),
    ] {
        audit
            .try_record(AuditEntry {
                actor_username: Some("alice"),
                actor_id: None,
                actor_role: Some("editor"),
                actor_kind: None,
                actor_uid: None,
                action: "create",
                resource,
                entity_id: Some(entity_id),
                detail,
                origin: "rest",
                result: "ok",
            })
            .await
            .expect("record related history fixture");
    }
    let pool = db.as_postgres().expect("PostgreSQL history pool");
    sqlx::query("INSERT INTO audit_log (action, resource, entity_id, detail, origin) VALUES ('create', 'attachments', 'pg-hist-a104', 'not-json', 'rest')")
        .execute(pool)
        .await
        .expect("malformed historical detail");
    let params = ListParams {
        pagination: Some(Pagination {
            offset: 0,
            limit: 50,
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
                value: json!(TARGET_ID),
            },
        ],
        ..Default::default()
    };
    let history = audit
        .list_as_of(params, None)
        .await
        .expect("related history list");
    assert_eq!(history.total_count, 2);
    assert_eq!(history.rows[0].resource, "attachments");
    assert_eq!(history.rows[0].entity_id.as_deref(), Some("pg-hist-a101"));
    assert_eq!(history.rows[1].resource, "items");
    let nul_detail_row: String = sqlx::query_scalar(
        "SELECT record_resource FROM audit_log WHERE resource = 'attachments' AND entity_id = 'pg-hist-a106'",
    )
    .fetch_one(pool)
    .await
    .expect("NUL detail row falls back to its direct resource");
    assert_eq!(nul_detail_row, "attachments");
    let numeric_parent_row: String = sqlx::query_scalar(
        "SELECT record_resource FROM audit_log WHERE resource = 'attachments' AND entity_id = 'pg-hist-a103'",
    )
    .fetch_one(pool)
    .await
    .expect("numeric parent id row falls back to its direct resource");
    assert_eq!(numeric_parent_row, "attachments");

    let sorted = audit
        .list(ListParams {
            sort: vec![SortState {
                field: "recordResource".into(),
                direction: SortDirection::Asc,
            }],
            ..Default::default()
        })
        .await
        .expect("sort by record scope without filters");
    assert!(sorted.total_count >= 4);

    let mut tx = pool.begin().await.expect("begin history EXPLAIN");
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .expect("disable seqscan");
    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT id FROM (SELECT * FROM audit_log WHERE id <= 1000000) AS audit_log \
         WHERE record_resource = 'items' AND record_id = 'pg-hist-42'",
    )
    .fetch_all(&mut *tx)
    .await
    .expect("explain record scope");
    assert!(
        plan.join("\n").contains("idx_audit_log_record_scope"),
        "record history should use its scope index: {plan:?}"
    );
}

// Issue #248: `list_as_of` on PostgreSQL - the boundary pins the set across
// blocks (rows recorded between two blocks stay out, the count stays), rows
// sharing one `ts` keep one order across `OFFSET` blocks in both directions
// (`ORDER BY` ends with `id`), and an omitted boundary keeps `list`'s result.
// Runs inside the smoke test (shared schema, see the note below).
async fn audit_snapshot_boundary_on_postgres(audit: &AuditLogService, db: &banto_storage::Db) {
    use banto_core::{Pagination, SortDirection, SortState};

    let record = |n: usize| async move {
        for _ in 0..n {
            audit
                .try_record(AuditEntry {
                    actor_username: Some("alice"),
                    actor_id: None,
                    actor_role: Some("admin"),
                    actor_kind: None,
                    actor_uid: None,
                    action: "create",
                    resource: "items",
                    entity_id: None,
                    detail: None,
                    origin: "rest",
                    result: "ok",
                })
                .await
                .expect("audit try_record");
        }
    };
    let page = |offset: u64, direction: SortDirection| ListParams {
        pagination: Some(Pagination { offset, limit: 3 }),
        sort: vec![SortState {
            field: "ts".to_string(),
            direction,
        }],
        ..Default::default()
    };
    let ids = |list: &admin_template_core::audit::AuditLogList| -> Vec<i64> {
        list.rows.iter().map(|r| r.id).collect()
    };

    record(5).await;
    let pool = db.as_postgres().expect("a PostgreSQL handle");
    sqlx::query("UPDATE audit_log SET ts = '2026-09-29 12:00:00+00'")
        .execute(pool)
        .await
        .expect("same ts for every row");
    let all = audit.list(ListParams::default()).await.expect("audit list");
    let mut all_ids: Vec<i64> = all.rows.iter().map(|r| r.id).collect();
    all_ids.sort();
    assert_eq!(all_ids.len(), 6);
    let max_id = *all_ids.last().unwrap();

    let first = audit
        .list_as_of(page(0, SortDirection::Desc), None)
        .await
        .expect("first block");
    assert_eq!(
        first.as_of_id, max_id,
        "an omitted boundary is the newest id"
    );
    assert_eq!(first.total_count, 6);

    // Two rows recorded between the blocks (same second as the rest).
    record(2).await;
    sqlx::query("UPDATE audit_log SET ts = '2026-09-29 12:00:00+00'")
        .execute(pool)
        .await
        .expect("same ts for the new rows");

    let second = audit
        .list_as_of(page(3, SortDirection::Desc), Some(first.as_of_id))
        .await
        .expect("second block");
    assert_eq!(second.as_of_id, first.as_of_id);
    assert_eq!(second.total_count, 6, "the pinned count is unchanged");
    let mut seen = ids(&first);
    seen.extend(ids(&second));
    let mut expected_desc = all_ids.clone();
    expected_desc.reverse();
    assert_eq!(seen, expected_desc, "no duplicate, no gap, id DESC on ties");

    let mut seen_asc = Vec::new();
    for offset in [0, 3] {
        let block = audit
            .list_as_of(page(offset, SortDirection::Asc), Some(first.as_of_id))
            .await
            .expect("ascending block");
        seen_asc.extend(ids(&block));
    }
    assert_eq!(seen_asc, all_ids, "id ASC on ties");

    let fresh = audit
        .list_as_of(page(0, SortDirection::Desc), None)
        .await
        .expect("fresh generation");
    assert_eq!(fresh.total_count, 8);
    assert_eq!(fresh.as_of_id, max_id + 2);
    let old = audit
        .list(page(0, SortDirection::Desc))
        .await
        .expect("list without a boundary");
    assert_eq!(old.total_count, fresh.total_count);
    assert_eq!(old.rows, fresh.rows);

    // Issue #248 review: a row with a lower id committing late (+1) and a
    // prune of the same size (-1) leave the pinned count unchanged while the
    // set changed - the block after the edge repeats a row. Reproduced with a
    // real open transaction: IDENTITY hands out ids outside transactions, so
    // the row inserted in `late` gets a lower id than the one committed
    // after it. Only the deletion epoch tells the two reads apart.
    let by_id_desc = |offset: u64| ListParams {
        pagination: Some(Pagination { offset, limit: 2 }),
        sort: vec![SortState {
            field: "id".to_string(),
            direction: SortDirection::Desc,
        }],
        ..Default::default()
    };
    let mut late = pool.begin().await.expect("begin the late writer");
    sqlx::query(
        "INSERT INTO audit_log (action, resource, origin) VALUES ('create', 'items', 'rest')",
    )
    .execute(&mut *late)
    .await
    .expect("insert in the late transaction");
    record(1).await;

    let first = audit
        .list_as_of(by_id_desc(0), None)
        .await
        .expect("first block before the late commit");
    let before = audit
        .list(ListParams::default())
        .await
        .expect("count before the late commit")
        .total_count;
    assert_eq!(first.total_count, before);

    late.commit().await.expect("the late writer commits");
    let pruned = audit
        .prune(None, Some(before as i64))
        .await
        .expect("another tab's unbounded read prunes");
    assert_eq!(pruned, 1);

    let second = audit
        .list_as_of(by_id_desc(2), Some(first.as_of_id))
        .await
        .expect("second block after the late commit and the prune");
    assert_eq!(
        second.total_count, first.total_count,
        "the count alone cannot see the change"
    );
    assert_eq!(
        second.rows[0].id, first.rows[1].id,
        "the edge row repeats: the set shifted"
    );
    assert_ne!(
        second.deletion_epoch, first.deletion_epoch,
        "the deletion epoch catches it"
    );
}

const V7_USERS: &str = include_str!("fixtures/v7.11.0/postgres-0003_users.sql");
const V7_AUDIT_LOG: &str = include_str!("fixtures/v7.11.0/postgres-0005_audit_log.sql");

/// PostgreSQL twin of `db::tests::migration_0017_adds_actor_uid_and_leaves_existing_rows_null`
/// (Issue #1195 stage B4, ADR-0042 §8): a database before `0017` with an account
/// and an audit row of it is brought up by the normal startup; the old row's
/// `actor_uid` stays NULL (no backfill - the owner's decision 7), a row
/// written afterwards carries the uid, and `actorUid` is filterable.
async fn migration_0017_leaves_existing_audit_rows_null_on_postgres(url: &str) {
    use admin_template_core::audit::AuditActor;
    use banto_core::{FilterOp, FilterState};

    let pool = banto_storage::connect_postgres(url)
        .await
        .expect("connect for the schema before 0017");
    sqlx::migrate!("./migrations-postgres")
        .run_to(15, &pool)
        .await
        .expect("migrations up to 0015");
    let alice_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash, display_name, account_uid) \
         VALUES ('alice', 'unused', 'Alice', 'uid-alice') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .expect("an account before 0017");
    sqlx::query(
        "INSERT INTO audit_log \
         (actor_username, actor_id, actor_role, actor_kind, action, resource, origin, result) \
         VALUES ('alice', $1, 'admin', 'account', 'update', 'items', 'rest', 'ok')",
    )
    .bind(alice_id)
    .execute(&pool)
    .await
    .expect("an audit row before 0017");
    pool.close().await;

    let db = init_db_from_target(url)
        .await
        .expect("startup applies 0017 to a database at 0015");
    let audit = AuditLogService::new(db.clone());
    let alice = AuditActor::account("alice", alice_id, Some("uid-alice"), "admin");
    audit
        .try_record(AuditEntry::by(
            Some(&alice),
            "rest",
            "update",
            "items",
            None,
            None,
            "ok",
        ))
        .await
        .expect("an audit row after 0017");
    // The spool path's INSERT (`record`) writes the column too.
    audit
        .record(AuditEntry::by(
            Some(&AuditActor::shared_account("bob", "uid-bob", "viewer")),
            "rest",
            "login",
            "auth",
            None,
            None,
            "ok",
        ))
        .await;
    let mut rows = audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.sort_by_key(|row| row.id);
    let uids: Vec<_> = rows
        .iter()
        .map(|row| (row.actor_id, row.actor_uid.as_deref()))
        .collect();
    assert_eq!(
        uids,
        [
            (Some(alice_id), None),
            (Some(alice_id), Some("uid-alice")),
            (None, Some("uid-bob"))
        ]
    );
    let filtered = audit
        .list(ListParams {
            filters: vec![FilterState {
                field: "actorUid".to_string(),
                op: FilterOp::Eq,
                value: serde_json::json!("uid-alice"),
            }],
            ..ListParams::default()
        })
        .await
        .expect("audit list filtered by actorUid");
    assert_eq!(filtered.total_count, 1);
    db.as_postgres().expect("postgres handle").close().await;
}

/// Plan §4.1 / §9.1 on PostgreSQL: a database built by the v7.11.0 migrations
/// (0001-0013, with the original `0003`/`0005`) stops at startup with the
/// explicit message, and `0014` has not been applied to it.
async fn a_v7_database_is_refused_on_postgres(url: &str) {
    use sqlx::migrate::Migration;
    use sqlx::SqlSafeStr;

    let pool = banto_storage::connect_postgres(url)
        .await
        .expect("connect for the v7 schema");
    let mut v7 = sqlx::migrate!("./migrations-postgres");
    v7.migrations = v7
        .migrations
        .iter()
        .filter(|m| m.version < 14)
        .map(|m| {
            let old = match m.version {
                3 => V7_USERS,
                5 => V7_AUDIT_LOG,
                _ => return m.clone(),
            };
            Migration::new(
                m.version,
                m.description.clone(),
                m.migration_type,
                sqlx::AssertSqlSafe(old).into_sql_str(),
                m.no_tx,
            )
        })
        .collect::<Vec<_>>()
        .into();
    v7.run(&pool).await.expect("the v7.11.0 schema");
    sqlx::query(
        "INSERT INTO users (username, password_hash, display_name, role) \
         VALUES ('existing', 'unused', 'Existing', 'admin')",
    )
    .execute(&pool)
    .await
    .expect("a v7 account");

    let err = init_db_from_target(url)
        .await
        .expect_err("a v7 database is refused");
    let message = err.to_string();
    assert!(message.contains("v8.0.0 より前の版"), "{message}");
    assert!(message.contains("DB を作り直してください"), "{message}");

    let ui_settings: Option<String> = sqlx::query_scalar("SELECT to_regclass('ui_settings')::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(ui_settings, None, "0014 was not applied");
    let kind_columns: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.columns \
         WHERE table_schema = current_schema() AND table_name = 'users' AND column_name = 'kind'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kind_columns, 0, "the users table is unchanged");
    let applied: i64 = sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(applied, 13);

    // A mismatch that is not the known v7 history is not called "pre-v8": it
    // names the migration and does not suggest recreating the database.
    sqlx::query("UPDATE _sqlx_migrations SET checksum = '\\x00' WHERE version = 3")
        .execute(&pool)
        .await
        .unwrap();
    let message = init_db_from_target(url)
        .await
        .expect_err("an unexplained mismatch stops the start")
        .to_string();
    assert!(!message.contains("v8.0.0 より前"), "{message}");
    assert!(message.contains("migration 3 の内容"), "{message}");
    assert!(message.contains("DB は変更していません"), "{message}");
    pool.close().await;
}

/// Plan §4.1 on PostgreSQL: a new database has exactly one built-in `admin`,
/// the CHECKs refuse a malformed row, a second built-in row cannot exist, and
/// `ui_settings` rows are tied to their owner. Leaves the tables as it found
/// them (only the built-in row).
async fn the_baseline_schema_holds_on_postgres(db: &banto_storage::Db) {
    let pool = db.as_postgres().expect("postgres handle");
    type Row = (String, String, String, Option<String>, Option<String>);
    let rows: Vec<Row> =
        sqlx::query_as("SELECT username, kind, role, password_hash, account_uid FROM users")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(
        rows,
        vec![(
            "admin".to_string(),
            "builtin".to_string(),
            "admin".to_string(),
            None,
            None
        )]
    );
    for (what, sql) in [
        (
            "a second built-in row",
            "INSERT INTO users (username, display_name, kind) VALUES ('admin2', 'x', 'builtin')",
        ),
        (
            "an account without account_uid",
            "INSERT INTO users (username, password_hash, display_name) VALUES ('a', 'h', 'x')",
        ),
        (
            "an account without a password hash",
            "INSERT INTO users (username, display_name, account_uid) VALUES ('a', 'x', 'u1')",
        ),
        (
            "a built-in row with a password hash",
            "INSERT INTO users (username, password_hash, display_name, kind) \
             VALUES ('b', 'h', 'x', 'builtin')",
        ),
        (
            "a built-in row with an account_uid",
            "INSERT INTO users (username, display_name, kind, account_uid) \
             VALUES ('b', 'x', 'builtin', 'u1')",
        ),
    ] {
        assert!(sqlx::query(sql).execute(pool).await.is_err(), "{what}");
    }

    let users = UsersService::new(db.clone());
    assert!(!users.has_admin().await.unwrap());
    assert!(users.verify("admin", "admin").await.unwrap().is_none());
    let listed = users.list_users().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].kind, UserKind::Builtin);
    let builtin_id = listed[0].id;
    assert!(users
        .update_user(builtin_id, "x", Role::Viewer)
        .await
        .is_err());
    assert!(users
        .reset_password(builtin_id, "password123")
        .await
        .is_err());
    assert!(users.delete_user(builtin_id, None).await.is_err());
    assert_eq!(users.list_users().await.unwrap(), listed);

    // ui_settings: an account's row needs the matching user_id and goes away
    // with the account; a synthetic owner has none.
    let op = users
        .create_user("uiowner", "password123", "UI", Role::Viewer)
        .await
        .unwrap();
    let insert = "INSERT INTO ui_settings (owner, key, value, revision, user_id) \
                  VALUES ($1, 'k', 'v', 'r', $2)";
    for (owner, user_id, ok) in [
        (format!("acct:{}", op.id), Some(op.id), true),
        ("local".to_string(), None, true),
        (format!("acct:{}", op.id), None, false),
        ("local".to_string(), Some(op.id), false),
        ("acct:999999".to_string(), Some(999_999), false),
    ] {
        let result = sqlx::query(insert)
            .bind(&owner)
            .bind(user_id)
            .execute(pool)
            .await;
        assert_eq!(result.is_ok(), ok, "owner {owner:?} user_id {user_id:?}");
    }
    // Deleted with plain SQL so this fixture leaves only the built-in row.
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(op.id)
        .execute(pool)
        .await
        .unwrap();
    let owners: Vec<String> = sqlx::query_scalar("SELECT owner FROM ui_settings ORDER BY owner")
        .fetch_all(pool)
        .await
        .unwrap();
    assert_eq!(owners, ["local"]);
    sqlx::query("DELETE FROM ui_settings")
        .execute(pool)
        .await
        .unwrap();
}

/// ADR-0034 §5 on PostgreSQL: the seed's marker is taken at the start of the
/// transaction, so two starts on the same unseeded database cannot both seed.
/// The second waits for the first; after the first's ROLLBACK it seeds, after
/// the first's COMMIT it writes nothing - not even over a setting that was
/// changed in between. Leaves `settings` as the migrations left it (no marker).
async fn the_first_boot_seed_runs_once_on_postgres(db: &banto_storage::Db) {
    use admin_template_core::settings::seed_first_boot_postgres;
    use std::time::Duration;

    const SEED: &[(&str, &str)] = &[("server.viewer_public", "true")];
    let pool = db.as_postgres().expect("postgres handle").clone();
    let settings = SettingsService::new(db.clone());
    assert_eq!(
        settings.get("first_boot.seeded").await.unwrap(),
        None,
        "never started"
    );

    // First start fails after the seed: the waiting second start then seeds.
    let mut first = pool.begin().await.unwrap();
    assert!(seed_first_boot_postgres(&mut first, SEED).await.unwrap());
    let waiting = {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut second = pool.begin().await.unwrap();
            let wrote = seed_first_boot_postgres(&mut second, SEED).await.unwrap();
            second.commit().await.unwrap();
            wrote
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !waiting.is_finished(),
        "the second start waits for the first"
    );
    first.rollback().await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(10), waiting)
            .await
            .expect("the second start is released")
            .unwrap(),
        "after a rollback the marker is gone and the second start seeds"
    );
    assert_eq!(
        settings
            .get("server.viewer_public")
            .await
            .unwrap()
            .as_deref(),
        Some("true")
    );

    // Start over: the first start commits, the waiting one writes nothing.
    sqlx::query("DELETE FROM settings WHERE key IN ('first_boot.seeded', 'server.viewer_public')")
        .execute(&pool)
        .await
        .unwrap();
    let mut first = pool.begin().await.unwrap();
    assert!(seed_first_boot_postgres(&mut first, SEED).await.unwrap());
    sqlx::query("UPDATE settings SET value = 'false' WHERE key = 'server.viewer_public'")
        .execute(&mut *first)
        .await
        .unwrap();
    let waiting = {
        let pool = pool.clone();
        tokio::spawn(async move {
            let mut second = pool.begin().await.unwrap();
            let wrote = seed_first_boot_postgres(&mut second, SEED).await.unwrap();
            second.commit().await.unwrap();
            wrote
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !waiting.is_finished(),
        "the second start waits for the first"
    );
    first.commit().await.unwrap();
    assert!(
        !tokio::time::timeout(Duration::from_secs(10), waiting)
            .await
            .expect("the second start is released")
            .unwrap(),
        "after a commit the second start does not seed"
    );
    assert_eq!(
        settings
            .get("server.viewer_public")
            .await
            .unwrap()
            .as_deref(),
        Some("false"),
        "the committed settings are not written again"
    );
    assert!(!settings.seed_first_boot(SEED).await.unwrap());

    sqlx::query("DELETE FROM settings WHERE key IN ('first_boot.seeded', 'server.viewer_public')")
        .execute(&pool)
        .await
        .unwrap();
}

/// `action, resource, actor_id, actor_username, actor_kind, origin` of an audit row.
type CliAuditRow = (
    String,
    String,
    Option<i64>,
    Option<String>,
    Option<String>,
    String,
);

/// ADR-0034 §5/§7/§10 on PostgreSQL (the display preset's seed): a database
/// that has never started does not start headless; the CLI seeds, creates the
/// administrator, requires login and writes the audit rows in ONE transaction;
/// the next start does not put the seed's `auth.disabled = true` back; the
/// account logs in. A failed run leaves nothing - not even the seed marker.
///
/// Leaves the account (`existing`, admin) and `auth.disabled = false`; the
/// seed's other rows, the marker and the audit rows are removed again.
async fn the_first_admin_cli_on_postgres(
    url: &str,
    db: &banto_storage::Db,
) -> admin_template_core::users::UserIdentity {
    use admin_template_core::first_account::{
        create_admin_and_require_login, create_admin_and_require_login_on, NewAdmin,
    };
    use admin_template_core::startup::{self, Wiring};

    const DISPLAY_SEED: &[(&str, &str)] = &[
        ("auth.disabled", "true"),
        ("auth.disabled_role", "viewer"),
        ("server.enabled", "true"),
        ("server.bind", "0.0.0.0"),
        ("server.viewer_public", "true"),
    ];
    let headless = Wiring::Headless {
        seed_viewer_public: false,
    };
    let pool = db.as_postgres().expect("postgres handle").clone();
    let settings = SettingsService::new(db.clone());
    let users = UsersService::new(db.clone());

    // A new database: no login (0015), so this server would not listen.
    let fresh = settings.auth_config().await.expect("0015 wrote the mode");
    assert!(fresh.disabled);
    assert_eq!(fresh.disabled_role, Role::Admin);
    let err = startup::check(db, headless).await.unwrap_err();
    assert!(err.to_string().contains("create-admin"), "{err}");
    startup::check(db, Wiring::Desktop)
        .await
        .expect("the desktop app starts on a new database");

    // A failed run (a reserved name, refused after the seed was written in the
    // same transaction) leaves no account, no lock-down and no marker.
    let err = create_admin_and_require_login_on(
        db,
        DISPLAY_SEED,
        NewAdmin {
            username: "Admin",
            password: "password123",
            display_name: "x",
        },
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err, banto_core::BantoError::Validation { .. }),
        "{err}"
    );
    assert_eq!(settings.get("first_boot.seeded").await.unwrap(), None);
    assert!(settings.auth_config().await.unwrap().disabled);
    assert!(!settings.server_config().await.unwrap().viewer_public);
    assert!(!users.has_admin().await.unwrap());

    // The CLI on the never-started database.
    let created = create_admin_and_require_login_on(
        db,
        DISPLAY_SEED,
        NewAdmin {
            username: "existing",
            password: "password123",
            display_name: "Existing",
        },
    )
    .await
    .expect("create-admin");
    assert!(created.seeded);
    assert_eq!(created.user.role, Role::Admin);

    // The next start: the seed finds its marker, the check passes, login works.
    assert!(!settings.seed_first_boot(DISPLAY_SEED).await.unwrap());
    let started = startup::check(db, headless).await.expect("starts now");
    assert!(!started.auth.disabled, "the lock-down stayed over the seed");
    let server = settings.server_config().await.unwrap();
    assert!(server.viewer_public && server.enabled);
    assert!(users
        .verify("existing", "password123")
        .await
        .unwrap()
        .is_some());
    let rows: Vec<CliAuditRow> = sqlx::query_as(
        "SELECT action, resource, actor_id, actor_username, actor_kind, origin \
             FROM audit_log WHERE origin = 'cli' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        (rows[0].0.as_str(), rows[0].1.as_str()),
        ("create", "users")
    );
    assert_eq!(
        (rows[1].0.as_str(), rows[1].1.as_str()),
        ("settings_change", "settings")
    );
    for row in &rows {
        assert_eq!(
            row.2,
            Some(started.users.as_ref().unwrap().builtin_admin_id)
        );
        assert_eq!(row.3.as_deref(), Some("admin"));
        assert_eq!(row.4.as_deref(), Some("cli"));
    }

    // The whole entry point (`BANTO_DB` = this URL) on the started database:
    // it seeds nothing, and a duplicate name writes nothing.
    let err = create_admin_and_require_login(
        url,
        NewAdmin {
            username: "existing",
            password: "password123",
            display_name: "again",
        },
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err, banto_core::BantoError::Validation { .. }),
        "{err}"
    );

    // Back to what the rest of this smoke test expects.
    for sql in [
        "TRUNCATE audit_log RESTART IDENTITY",
        "DELETE FROM settings WHERE key = 'first_boot.seeded' OR key LIKE 'server.%'",
        "UPDATE settings SET value = 'admin' WHERE key = 'auth.disabled_role'",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    created.user
}

/// Issue #786 / plan §4.4 on PostgreSQL: the shared conditional-write cases
/// (`ui_settings_cases`, also run on SQLite by `ui_settings_sqlite.rs`) on two
/// SEPARATE pools - under the default READ COMMITTED level a read followed by
/// an unconditional write would let both of two writers through, so this is
/// what shows the check and the write are one statement. Kept in this smoke
/// test for the same reason as the case below (the schema is shared). Leaves
/// no account and no `ui_settings` row behind.
async fn ui_settings_conditional_writes_on_postgres(url: &str) {
    use banto_storage::Db;

    let first = Db::connect_postgres(url).await.unwrap();
    let second = Db::connect_postgres(url).await.unwrap();
    let a = SettingsService::new(first.clone());
    let b = SettingsService::new(second.clone());
    let users = UsersService::new(first.clone());

    ui_settings_cases::run_all(&a, &b, &users).await;

    let pool = first.as_postgres().unwrap();
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ui_settings")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(left, 0, "a ui_settings row was left behind");
    let accounts: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE username LIKE 'uicase%'")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(accounts, 0);
    pool.close().await;
    second.as_postgres().unwrap().close().await;
}
// [scaffold:config-drafts] begin

/// Issue #938 (config-draft-publish-design §7, S4) on the REAL PostgreSQL
/// migration (`migrations-postgres/0016_config_drafts.sql`): the wiring's
/// `open_config_drafts`, then one target through seed -> lock -> draft ->
/// publish -> revert. The rules themselves (conflicts, locks, two
/// connections) run on a copy of these tables in `banto-admin-services`
/// (`pg_config_drafts`); this is what shows the app's own migration is the
/// schema the service writes. Leaves no row behind.
async fn config_drafts_on_postgres(db: &banto_storage::Db) {
    use admin_template_core::config_drafts::{
        ConfigDraftsService, ConfigEditor, ConfigTarget, ConfigTargetRegistry, PublishStamp,
        CONFIG_DRAFT_ABSENT_REVISION,
    };
    use serde_json::json;

    // What the servers call at startup: the template registers no target.
    let wired = admin_template_core::open_config_drafts(db)
        .await
        .expect("open_config_drafts on the migrated schema");
    assert!(wired.list().await.expect("list").is_empty());

    const TARGET: &str = "pgsmoke.config";
    let targets = ConfigTargetRegistry::empty()
        .register(ConfigTarget::new(TARGET, json!({"limit": 1}), &[]).expect("target"))
        .expect("register");
    let service = ConfigDraftsService::new(db.clone(), targets);
    service.ensure_targets().await.expect("seed the target");
    service
        .ensure_targets()
        .await
        .expect("seeding twice is fine");

    let editor = ConfigEditor {
        holder: "acct:1".to_string(),
        name: "pgsmoke".to_string(),
    };
    let stamp = PublishStamp {
        actor_username: "pgsmoke",
        actor_id: Some(1),
        actor_kind: "account",
        origin: "rest",
        comment: Some("pg smoke"),
    };
    let state = service.state(TARGET, &editor).await.expect("state");
    assert_eq!(state.published.version, 0);
    assert!(state.draft.is_none() && state.lock.is_none());

    service.lock_acquire(TARGET, &editor).await.expect("lock");
    let saved = service
        .draft_put(
            TARGET,
            &editor,
            &json!({"limit": 2}),
            CONFIG_DRAFT_ABSENT_REVISION,
            Some(&state.published.revision),
        )
        .await
        .expect("save the draft");
    assert!(saved.validation.is_empty());
    let published = service
        .publish(TARGET, &editor, &saved.revision, &stamp)
        .await
        .expect("publish");
    assert_eq!((published.version, published.previous_version), (1, 0));
    let reverted = service
        .revert(TARGET, &editor, 0, &published.revision, &stamp)
        .await
        .expect("revert");
    assert_eq!((reverted.version, reverted.reverted_to), (2, Some(0)));
    assert_eq!(
        service.published(TARGET).await.expect("published").value,
        json!({"limit": 1})
    );
    let history = service.history(TARGET, None, 10).await.expect("history");
    assert_eq!(
        history
            .iter()
            .map(|entry| (entry.version, entry.kind.as_str()))
            .collect::<Vec<_>>(),
        vec![(2, "revert"), (1, "publish"), (0, "initial")]
    );
    assert_eq!(history[0].actor_id, Some(1));
    let listed = service.list().await.expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].version, 2);

    let pool = db.as_postgres().unwrap();
    for table in [
        "config_locks",
        "config_drafts",
        "config_history",
        "config_published",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {table}")))
            .execute(pool)
            .await
            .expect("clean up");
    }
}
// [scaffold:config-drafts] end
// [scaffold:line-items] begin

/// Issue #1360 (the line-items sample) on the REAL PostgreSQL migration
/// (`migrations-postgres/0025_quotes.sql`): a quote and its lines through the
/// service's PostgreSQL arms - the multi-row inserts, the `FOR UPDATE` lock,
/// the single-statement read, the cascade. The SQLite twins are in
/// `src/quotes/tests.rs`. Leaves no row behind.
async fn quotes_on_postgres(db: &banto_storage::Db) {
    use admin_template_core::quotes::{
        LinesInput, Quote, QuoteInput, QuoteLine, QuoteLineInput, QuotesService, MAX_LINES,
    };
    use banto_core::BantoError;

    fn new_line(description: &str, quantity: i64, unit_price: i64) -> QuoteLineInput {
        QuoteLineInput {
            id: None,
            description: description.to_string(),
            quantity: Some(quantity),
            unit_price: Some(unit_price),
        }
    }
    fn kept(line: &QuoteLine) -> QuoteLineInput {
        QuoteLineInput {
            id: Some(line.id),
            description: line.description.clone(),
            quantity: Some(line.quantity),
            unit_price: Some(line.unit_price),
        }
    }
    fn input(title: &str, version: Option<i64>, lines: LinesInput) -> QuoteInput {
        QuoteInput {
            title: title.to_string(),
            customer: String::new(),
            issued_on: Some("2031-02-03".to_string()),
            version,
            lines,
        }
    }
    fn refused_field(result: Result<Quote, BantoError>) -> String {
        match result {
            Err(BantoError::Validation { field_errors }) => field_errors[0].field.clone(),
            other => panic!("expected Validation, got {other:?}"),
        }
    }
    fn conflict_current(result: Result<Quote, BantoError>) -> serde_json::Value {
        match result {
            Err(BantoError::Conflict { current, .. }) => current.expect("current"),
            other => panic!("expected Conflict, got {other:?}"),
        }
    }
    let pool = db.as_postgres().expect("a PostgreSQL handle");
    let line_count = |quote_id: i64| async move {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM quote_lines WHERE quote_id = $1")
            .bind(quote_id)
            .fetch_one(pool)
            .await
            .expect("count the lines")
    };

    let svc = QuotesService::new(db.clone());

    // Create with lines: the order is the sent order, the total the server's.
    let created = svc
        .create(input(
            "A 社 12 月分",
            None,
            LinesInput::Rows(vec![
                new_line("部品 A", 2, 1500),
                new_line("送料", 1, 800),
                new_line("梱包", 3, 100),
            ]),
        ))
        .await
        .expect("create a quote on Postgres");
    assert_eq!((created.version, created.total), (1, 4100));
    let names: Vec<&str> = created
        .lines
        .iter()
        .map(|line| line.description.as_str())
        .collect();
    assert_eq!(names, ["部品 A", "送料", "梱包"]);
    assert_eq!(svc.get(created.id).await.expect("get"), created);
    let other = svc
        .create(input(
            "別の見積",
            None,
            LinesInput::Rows(vec![new_line("別の行", 1, 1)]),
        ))
        .await
        .expect("create another quote");

    // Refused requests change nothing: no version, `lines: null`, a stale
    // version (its `current` has the lines), another quote's line, 201 lines.
    assert_eq!(
        refused_field(
            svc.update(created.id, input("変更", None, LinesInput::Rows(vec![])))
                .await
        ),
        "version"
    );
    assert_eq!(
        refused_field(
            svc.update(created.id, input("変更", Some(1), LinesInput::Null))
                .await
        ),
        "lines"
    );
    assert_eq!(
        refused_field(svc.create(input("新規", None, LinesInput::Null)).await),
        "lines"
    );
    let current = conflict_current(
        svc.update(created.id, input("変更", Some(9), LinesInput::Rows(vec![])))
            .await,
    );
    assert_eq!(current, serde_json::to_value(&created).expect("quote"));
    assert_eq!(
        refused_field(
            svc.update(
                created.id,
                input(
                    "変更",
                    Some(1),
                    LinesInput::Rows(vec![kept(&created.lines[0]), kept(&other.lines[0])]),
                ),
            )
            .await
        ),
        "lines"
    );
    let too_many: Vec<QuoteLineInput> = (0..=MAX_LINES).map(|_| new_line("x", 1, 1)).collect();
    assert_eq!(
        refused_field(
            svc.update(
                created.id,
                input("変更", Some(1), LinesInput::Rows(too_many))
            )
            .await
        ),
        "lines"
    );
    assert!(matches!(
        svc.delete_returning_previous(created.id, None).await,
        Err(BantoError::Validation { .. })
    ));
    assert!(matches!(
        svc.delete_returning_previous(created.id, Some(9)).await,
        Err(BantoError::Conflict { .. })
    ));
    assert_eq!(svc.get(created.id).await.expect("get"), created);
    assert_eq!(svc.get(other.id).await.expect("get"), other);

    // Update: 梱包 first, a new line, 部品 A changed; 送料 is gone. Ids stay.
    let mut part = kept(&created.lines[0]);
    part.quantity = Some(5);
    let (previous, updated) = svc
        .update_returning_previous(
            created.id,
            input(
                "A 社 12 月分",
                Some(1),
                LinesInput::Rows(vec![
                    kept(&created.lines[2]),
                    new_line("値引き", 1, 0),
                    part,
                ]),
            ),
        )
        .await
        .expect("update a quote on Postgres");
    assert_eq!(previous, created);
    assert_eq!((updated.version, updated.total), (2, 300 + 7500));
    assert_eq!(updated.lines[0].id, created.lines[2].id);
    assert_eq!(updated.lines[2].id, created.lines[0].id);
    assert_eq!(updated.lines[1].description, "値引き");
    assert_eq!(svc.get(created.id).await.expect("get"), updated);
    assert_eq!(line_count(created.id).await, 3);

    // Without `lines` the lines and the total stay; `[]` deletes them all.
    let renamed = svc
        .update(created.id, input("題だけ", Some(2), LinesInput::Absent))
        .await
        .expect("update the header alone");
    assert_eq!(renamed.lines, updated.lines);
    assert_eq!((renamed.version, renamed.total), (3, 7800));
    let emptied = svc
        .update(
            created.id,
            input("題だけ", Some(3), LinesInput::Rows(vec![])),
        )
        .await
        .expect("delete every line");
    assert_eq!((emptied.lines.len(), emptied.total), (0, 0));
    assert_eq!(line_count(created.id).await, 0);

    // A quote without lines: the LEFT JOIN's row of NULLs is not a line - in
    // the read, in the save's answer and in a conflict's `current`.
    let read = svc.get(created.id).await.expect("get");
    assert_eq!(read, emptied);
    assert_eq!(
        serde_json::to_value(&read).expect("quote")["lines"],
        serde_json::json!([])
    );
    let current = conflict_current(
        svc.update(created.id, input("古い", Some(1), LinesInput::Absent))
            .await,
    );
    assert_eq!(current["lines"], serde_json::json!([]));
    assert_eq!(current["total"], 0);
    assert_eq!(current["version"], 4);

    // The most lines one quote holds, at the bounds (more than one chunk).
    let full: Vec<QuoteLineInput> = (0..MAX_LINES)
        .map(|_| new_line(&"あ".repeat(80), 9_999, 9_999_999))
        .collect();
    let filled = svc
        .update(created.id, input("満杯", Some(4), LinesInput::Rows(full)))
        .await
        .expect("200 lines");
    assert_eq!(filled.lines.len(), MAX_LINES);
    assert_eq!(filled.total, 200 * 9_999 * 9_999_999);
    assert_eq!(line_count(created.id).await, MAX_LINES as i64);

    // One point in time: while another task keeps saving (each save writes
    // lines that name the version it produces), `get` never pairs a parent of
    // one version with the lines of another.
    let lines_for = |version: i64| -> LinesInput {
        LinesInput::Rows(
            (0..=(version % 5))
                .map(|_| new_line(&format!("v{version}"), version, 3))
                .collect(),
        )
    };
    let start = svc
        .update(created.id, input("同時", Some(5), lines_for(6)))
        .await
        .expect("the first save of the loop")
        .version;
    assert_eq!(start, 6);
    const SAVES: i64 = 120;
    let writer = {
        let svc = svc.clone();
        let id = created.id;
        tokio::spawn(async move {
            for version in start..start + SAVES {
                svc.update(id, input("同時", Some(version), lines_for(version + 1)))
                    .await
                    .expect("save");
            }
        })
    };
    let mut versions_seen = std::collections::BTreeSet::new();
    loop {
        let finished = writer.is_finished();
        let quote = svc.get(created.id).await.expect("get");
        let name = format!("v{}", quote.version);
        assert_eq!(quote.lines.len() as i64, quote.version % 5 + 1, "{quote:?}");
        assert!(
            quote.lines.iter().all(|line| line.description == name),
            "{quote:?}"
        );
        let sum: i64 = quote
            .lines
            .iter()
            .map(|line| line.quantity * line.unit_price)
            .sum();
        assert_eq!(quote.total, sum, "{quote:?}");
        versions_seen.insert(quote.version);
        if finished {
            assert_eq!(quote.version, start + SAVES);
            break;
        }
    }
    writer.await.expect("writer");
    assert!(versions_seen.len() > 1, "{versions_seen:?}");

    // Two saves with the same version: exactly one wins, the other conflicts.
    let version = start + SAVES;
    let (first, second) = tokio::join!(
        svc.update(
            created.id,
            input("一方", Some(version), lines_for(version + 1))
        ),
        svc.update(
            created.id,
            input("他方", Some(version), lines_for(version + 1))
        ),
    );
    assert_eq!(
        [&first, &second].iter().filter(|r| r.is_ok()).count(),
        1,
        "{first:?} / {second:?}"
    );
    assert!([&first, &second]
        .iter()
        .any(|r| matches!(r, Err(BantoError::Conflict { .. }))));

    // The list has the parents only.
    let listed = svc.list(ListParams::default()).await.expect("list");
    assert_eq!(listed.total_count, 2);

    // Deleting the parent deletes its lines (`ON DELETE CASCADE`), and only its.
    let removed = svc
        .delete_returning_previous(created.id, Some(version + 1))
        .await
        .expect("delete a quote on Postgres");
    assert_eq!(removed.version, version + 1);
    assert!(!removed.lines.is_empty());
    assert_eq!(line_count(created.id).await, 0);
    assert_eq!(line_count(other.id).await, 1);
    assert!(matches!(
        svc.get(created.id).await,
        Err(BantoError::NotFound { .. })
    ));
    svc.delete_returning_previous(other.id, Some(1))
        .await
        .expect("delete the other quote");
    assert_eq!(
        svc.list(ListParams::default())
            .await
            .expect("list")
            .total_count,
        0
    );
}
// [scaffold:line-items] end

/// Issue #1361, what restoring from the trash stands on (design §4.2): a row
/// of a `GENERATED BY DEFAULT AS IDENTITY` table can be inserted again under
/// its old `id`, ids handed out afterwards go on from where they were, and a
/// restore onto a taken id or a taken unique value is told apart by
/// `banto_storage::is_unique_violation`. On the real `items` table (the first
/// resource that uses the trash) and the real `trash` table. Leaves no row
/// behind.
async fn restoring_a_row_by_its_id_on_postgres(db: &banto_storage::Db) {
    let pool = db.as_postgres().expect("a PostgreSQL handle");
    const INSERT: &str = "INSERT INTO items (name, price, stock, updated_at) \
         VALUES ($1, 1, 1, '2031-01-01') RETURNING id";
    const INSERT_AS: &str = "INSERT INTO items (id, name, price, stock, updated_at, version) \
         VALUES ($1, $2, 1, 1, '2031-01-01', $3)";

    let first: i64 = sqlx::query_scalar(INSERT)
        .bind("pg_smoke trash first")
        .fetch_one(pool)
        .await
        .expect("insert first");
    let second: i64 = sqlx::query_scalar(INSERT)
        .bind("pg_smoke trash second")
        .fetch_one(pool)
        .await
        .expect("insert second");
    assert!(second > first);
    sqlx::query("DELETE FROM items WHERE id = $1")
        .bind(first)
        .execute(pool)
        .await
        .expect("delete first");

    // The old id (and the old version) can be given explicitly.
    sqlx::query(INSERT_AS)
        .bind(first)
        .bind("pg_smoke trash first")
        .bind(7_i64)
        .execute(pool)
        .await
        .expect("an identity column takes the old id");
    let version: i64 = sqlx::query_scalar("SELECT version FROM items WHERE id = $1")
        .bind(first)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(version, 7);

    // The sequence did not go back: the next id is past every id it gave.
    let third: i64 = sqlx::query_scalar(INSERT)
        .bind("pg_smoke trash third")
        .fetch_one(pool)
        .await
        .expect("insert after the restore");
    assert!(third > second, "{third} after {second}");

    // Restoring onto an id that is taken: a primary-key violation.
    let err = sqlx::query(INSERT_AS)
        .bind(second)
        .bind("pg_smoke trash clash")
        .bind(1_i64)
        .execute(pool)
        .await
        .expect_err("the id is taken");
    assert!(banto_storage::is_unique_violation(&err), "{err}");
    // A unique index (the trash's own, one row per record).
    const INSERT_TRASH: &str =
        "INSERT INTO trash (resource, resource_id, title, snapshot, deleted_at) \
         VALUES ('pg_smoke_unique', '1', 't', '{}', '2031-01-01T00:00:00Z')";
    sqlx::query(INSERT_TRASH).execute(pool).await.unwrap();
    let err = sqlx::query(INSERT_TRASH)
        .execute(pool)
        .await
        .expect_err("one row per record");
    assert!(banto_storage::is_unique_violation(&err), "{err}");
    // Another constraint is not a unique violation.
    let err =
        sqlx::query("INSERT INTO items (name, price, stock, updated_at) VALUES (NULL, 1, 1, 'x')")
            .execute(pool)
            .await
            .expect_err("NOT NULL");
    assert!(!banto_storage::is_unique_violation(&err), "{err}");

    sqlx::query("DELETE FROM items WHERE id = ANY($1)")
        .bind(vec![first, second, third])
        .execute(pool)
        .await
        .expect("clean up items");
    sqlx::query("DELETE FROM trash WHERE resource = 'pg_smoke_unique'")
        .execute(pool)
        .await
        .expect("clean up trash");
}

/// Marks every expired row, one batch at a time, like the wiring does.
async fn mark_all_expired(
    service: banto_admin_services::trash::TrashService,
    now: std::time::SystemTime,
) -> Result<Vec<banto_admin_services::trash::PurgedRow>, banto_core::BantoError> {
    let mut marked = Vec::new();
    loop {
        let batch = service.begin_purge_expired(now).await?;
        assert!(batch.len() as i64 <= banto_admin_services::trash::PURGE_BATCH);
        if batch.is_empty() {
            return Ok(marked);
        }
        marked.extend(batch);
    }
}

/// Issue #1361: `banto_admin_services::trash` on the REAL PostgreSQL
/// migration (`migrations-postgres/0026_trash.sql`) - the multi-row insert
/// that returns the ids, the savepoints, `DELETE ... RETURNING` and the purge's
/// `UPDATE ... RETURNING` under two transactions at once, the list, and the
/// retention purge's text comparison. The SQLite twins are in
/// `banto-admin-services` (`src/trash/tests.rs`). Leaves no row behind.
async fn trash_on_postgres(db: &banto_storage::Db) {
    use banto_admin_services::trash::{
        put_on_postgres, take_on_postgres, PurgedRow, TrashEntry, TrashService, TrashedRow,
        PURGE_GRACE_HOURS, RESOURCE, RETENTION_DAYS,
    };
    use banto_core::{BantoError, FilterOp, FilterState, SortDirection, SortState};
    use std::time::{Duration, UNIX_EPOCH};

    const SECRET: &str = "pg-smoke-secret-row-value";
    const ITEMS: &str = "pg_smoke_items";
    const ORDERS: &str = "pg_smoke_orders";

    fn entry(id: impl ToString, title: &str) -> TrashEntry {
        let id = id.to_string();
        TrashEntry {
            snapshot: serde_json::json!({ "id": id, "name": title, "note": SECRET }),
            resource_id: id,
            title: title.to_string(),
        }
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
    async fn put(pool: &sqlx::PgPool, resource: &str, entries: &[TrashEntry]) -> Vec<i64> {
        let mut tx = pool.begin().await.unwrap();
        let ids = put_on_postgres(&mut tx, resource, Some("alice"), entries)
            .await
            .expect("put");
        tx.commit().await.unwrap();
        ids
    }
    async fn take(
        pool: sqlx::PgPool,
        resource: &'static str,
        asked: Vec<i64>,
    ) -> Result<Vec<TrashedRow>, BantoError> {
        let mut tx = pool.begin().await.unwrap();
        let rows = take_on_postgres(&mut tx, resource, &asked).await?;
        tx.commit().await.unwrap();
        Ok(rows)
    }
    async fn count(pool: &sqlx::PgPool) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM trash WHERE resource LIKE 'pg\\_smoke\\_%'")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    let pool = db.as_postgres().expect("a PostgreSQL handle");
    let service = TrashService::new(db.clone());
    // Fixed clocks: a purge is marked at 2027-01-15T08:00:00Z, and its row
    // may be deleted `PURGE_GRACE_HOURS` later.
    let at = |seconds: u64| UNIX_EPOCH + Duration::from_secs(seconds);
    let grace = PURGE_GRACE_HOURS * 60 * 60;
    let marked_at = at(1_800_000_000);
    let after_grace = at(1_800_000_000 + grace);
    let mine = || FilterState {
        field: "resource".to_string(),
        op: FilterOp::StartsWith,
        value: serde_json::json!("pg_smoke"),
    };
    assert_eq!(count(pool).await, 0, "the trash starts empty");

    // A rolled-back delete leaves nothing.
    {
        let mut tx = pool.begin().await.unwrap();
        put_on_postgres(&mut tx, ITEMS, None, &[entry(1, "Widget")])
            .await
            .unwrap();
    }
    assert_eq!(count(pool).await, 0);

    // A refused put (the same id twice) keeps nothing, even if committed.
    {
        let mut tx = pool.begin().await.unwrap();
        let err = put_on_postgres(&mut tx, ITEMS, None, &[entry(1, "a"), entry(1, "b")])
            .await
            .expect_err("a repeated id");
        assert!(!err.to_string().contains(SECRET), "{err}");
        tx.commit().await.unwrap();
    }
    assert_eq!(count(pool).await, 0);

    // A trash id names one deletion: delete, restore, delete again - the
    // first deletion's id does not reach the second.
    let first = put(pool, ITEMS, &[entry(1, "Widget")]).await[0];
    take(pool.clone(), ITEMS, vec![first])
        .await
        .expect("restore");
    let second = put(pool, ITEMS, &[entry(1, "old name")]).await[0];
    assert!(second > first);
    assert_eq!(
        missing_id(take(pool.clone(), ITEMS, vec![first]).await),
        first
    );
    assert_eq!(
        missing_id(service.begin_purge(&[first], marked_at).await),
        first
    );
    assert_eq!(count(pool).await, 1);

    // A record that still has a row in the trash - waiting, then being purged
    // - is refused, and neither its row nor the rest of the put changes, even
    // if committed.
    let marked = put(pool, ITEMS, &[entry("marked", "to purge")]).await[0];
    service
        .begin_purge(&[marked], marked_at)
        .await
        .expect("begin_purge");
    for taken in ["1", "marked"] {
        let mut tx = pool.begin().await.unwrap();
        let err = put_on_postgres(
            &mut tx,
            ITEMS,
            None,
            &[entry("new", "new"), entry(taken, "again")],
        )
        .await
        .expect_err("the record is in the trash");
        assert!(!err.to_string().contains(SECRET), "{err}");
        tx.commit().await.unwrap();
        assert_eq!(count(pool).await, 2, "{taken}");
    }
    assert!(service
        .pending_purges()
        .await
        .unwrap()
        .iter()
        .any(|row| row.id == marked));
    assert_eq!(
        service.finish_purge(&[marked], after_grace).await.unwrap(),
        1
    );
    let kept = take(pool.clone(), ITEMS, vec![second]).await.expect("take");
    assert_eq!(kept[0].title, "old name");

    let ids = put(
        pool,
        ITEMS,
        &[entry(1, "Blue widget"), entry(2, "Red gadget")],
    )
    .await;
    let (widget, gadget) = (ids[0], ids[1]);
    assert!(widget > second && gadget != widget);
    assert_eq!(
        missing_id(take(pool.clone(), ITEMS, vec![second]).await),
        second
    );
    let order = put(pool, ORDERS, &[entry(1, "Widget order")]).await[0];
    assert_eq!(count(pool).await, 3);

    let by_title = vec![SortState {
        field: "title".to_string(),
        direction: SortDirection::Asc,
    }];
    let listed = service
        .list(ListParams {
            sort: by_title.clone(),
            filters: vec![FilterState {
                field: "resource".to_string(),
                op: FilterOp::Eq,
                value: serde_json::json!(ITEMS),
            }],
            ..Default::default()
        })
        .await
        .expect("list");
    assert_eq!(listed.total_count, 2);
    assert_eq!(listed.rows[0].id, widget);
    assert_eq!(listed.rows[0].title, "Blue widget");
    assert_eq!(listed.rows[0].resource_id, "1");
    assert_eq!(listed.rows[0].deleted_by.as_deref(), Some("alice"));
    assert_eq!(
        listed.rows[0].deleted_at.len(),
        "2026-12-30T12:34:56Z".len()
    );
    assert!(listed.rows[0].deleted_at.ends_with('Z'));
    let wire = serde_json::to_string(&listed).unwrap();
    assert!(
        !wire.contains(SECRET) && !wire.contains("snapshot"),
        "{wire}"
    );
    // The quick search looks at the name, case-insensitively, and never at
    // the copy.
    for (term, expected) in [("WIDGET", 2), (SECRET, 0)] {
        let found = service
            .list(ListParams {
                search: Some(term.to_string()),
                filters: vec![mine()],
                ..Default::default()
            })
            .await
            .expect("search");
        assert_eq!(found.total_count, expected, "{term}");
    }

    // A take with a missing row takes nothing, even if committed; another
    // resource's id is missing for this one.
    for (asked, missing) in [
        (vec![widget, i64::MAX, gadget], i64::MAX),
        (vec![gadget, order], order),
    ] {
        let mut tx = pool.begin().await.unwrap();
        assert_eq!(
            missing_id(take_on_postgres(&mut tx, ITEMS, &asked).await),
            missing
        );
        tx.commit().await.unwrap();
        assert_eq!(count(pool).await, 3, "{asked:?}");
    }

    // Take: in the order asked, with the copy; a second take is NotFound.
    let rows = take(pool.clone(), ITEMS, vec![gadget, widget, gadget])
        .await
        .expect("take");
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].id, rows[0].resource_id.as_str()), (gadget, "2"));
    assert_eq!(rows[1].title, "Blue widget");
    assert_eq!(rows[1].snapshot, entry(1, "Blue widget").snapshot);
    assert!(!format!("{rows:?}").contains(SECRET));
    assert_eq!(
        missing_id(take(pool.clone(), ITEMS, vec![widget]).await),
        widget
    );
    assert_eq!(count(pool).await, 1);

    // Two restores of one row at once: one gets it, the other is NotFound.
    for round in 0..10 {
        let id = put(pool, ITEMS, &[entry(format!("race-{round}"), "contested")]).await[0];
        let (first, second) = tokio::join!(
            tokio::spawn(take(pool.clone(), ITEMS, vec![id])),
            tokio::spawn(take(pool.clone(), ITEMS, vec![id])),
        );
        match (first.unwrap(), second.unwrap()) {
            (Ok(rows), lost @ Err(_)) | (lost @ Err(_), Ok(rows)) => {
                assert_eq!(rows.len(), 1);
                assert_eq!(missing_id(lost), id);
            }
            (first, second) => panic!("round {round}: {first:?} / {second:?}"),
        }
    }
    assert_eq!(count(pool).await, 1);

    // A restore and the first step of a purge of one row at once: never both.
    let mut marked_in_races = Vec::new();
    for round in 0..10 {
        let id = put(
            pool,
            ITEMS,
            &[entry(format!("purge-race-{round}"), "contested")],
        )
        .await[0];
        let purging = service.clone();
        let (taken, purged) = tokio::join!(
            tokio::spawn(take(pool.clone(), ITEMS, vec![id])),
            tokio::spawn(async move { purging.begin_purge(&[id], marked_at).await }),
        );
        match (taken.unwrap(), purged.unwrap()) {
            (Ok(rows), lost @ Err(_)) => {
                assert_eq!(rows.len(), 1);
                assert_eq!(missing_id(lost), id);
            }
            (lost @ Err(_), Ok(purged)) => {
                assert_eq!(purged.len(), 1);
                assert_eq!(missing_id(lost), id);
                marked_in_races.push(id);
            }
            (taken, purged) => panic!("round {round}: {taken:?} / {purged:?}"),
        }
    }
    let pending: Vec<i64> = service
        .pending_purges()
        .await
        .expect("pending")
        .into_iter()
        .filter(|row| row.resource == ITEMS)
        .map(|row| row.id)
        .collect();
    assert_eq!(pending, marked_in_races);
    assert_eq!(
        service
            .finish_purge(&marked_in_races, after_grace)
            .await
            .expect("finish"),
        marked_in_races.len() as u64
    );
    assert_eq!(count(pool).await, 1);

    // The steps of a purge: all or nothing; then not restorable, not listed,
    // emptied; pending until finished; finishing never removes a row that is
    // still in the trash.
    let five = put(pool, ITEMS, &[entry(5, "five")]).await[0];
    assert_eq!(
        missing_id(service.begin_purge(&[five, i64::MAX], marked_at).await),
        i64::MAX
    );
    assert!(service.pending_purges().await.unwrap().is_empty());
    let marked = service
        .begin_purge(&[order, five, order], marked_at)
        .await
        .expect("begin_purge");
    let mut expected = vec![
        PurgedRow {
            id: order,
            resource: ORDERS.to_string(),
            resource_id: "1".to_string(),
        },
        PurgedRow {
            id: five,
            resource: ITEMS.to_string(),
            resource_id: "5".to_string(),
        },
    ];
    expected.sort_by_key(|row| row.id);
    assert_eq!(marked, expected);
    assert_eq!(
        missing_id(take(pool.clone(), ITEMS, vec![five]).await),
        five
    );
    assert_eq!(
        missing_id(service.begin_purge(&[five], marked_at).await),
        five
    );
    let listed = service
        .list(ListParams {
            sort: by_title,
            filters: vec![mine()],
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(listed.total_count, 0, "{listed:?}");
    assert!(listed.rows.is_empty());
    let left: Vec<(String, String)> = sqlx::query_as(
        "SELECT title || COALESCE(deleted_by, ''), snapshot FROM trash WHERE id = ANY($1)",
    )
    .bind(vec![order, five])
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(left, vec![(String::new(), String::new()); 2]);
    assert_eq!(service.pending_purges().await.unwrap(), expected);
    let kept = put(pool, ITEMS, &[entry(6, "six")]).await[0];
    // The grace period: one second short keeps the rows, whatever is asked.
    let early = at(1_800_000_000 + grace - 1);
    assert_eq!(
        service.finish_purge(&[five, order], early).await.unwrap(),
        0
    );
    assert_eq!(service.pending_purges().await.unwrap(), expected);
    assert_eq!(
        service
            .finish_purge(&[five, kept], after_grace)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        service
            .finish_purge(&[five, order], after_grace)
            .await
            .unwrap(),
        1
    );
    assert!(service.pending_purges().await.unwrap().is_empty());
    take(pool.clone(), ITEMS, vec![kept])
        .await
        .expect("six is still there");
    assert_eq!(count(pool).await, 0);

    // The retention period's boundary (2026-01-01T00:00:00Z is 1_767_225_600).
    // The table holds only these rows here.
    let ids = put(
        pool,
        ITEMS,
        &[entry("old", "a"), entry("edge", "b"), entry("new", "c")],
    )
    .await;
    for (id, deleted_at) in [
        (ids[0], "2025-12-31T23:59:59Z"),
        (ids[1], "2026-01-01T00:00:00Z"),
        (ids[2], "2026-01-01T00:00:01Z"),
    ] {
        sqlx::query("UPDATE trash SET deleted_at = $1 WHERE id = $2")
            .bind(deleted_at)
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }
    let edge = 1_767_225_600_u64 + RETENTION_DAYS * 24 * 60 * 60;
    assert!(service
        .begin_purge_expired(at(edge - 1))
        .await
        .unwrap()
        .is_empty());
    let marked = service.begin_purge_expired(at(edge)).await.unwrap();
    assert_eq!(record_ids(&marked), ["old"]);
    // Marked once: a second run does not report it again.
    assert!(service
        .begin_purge_expired(at(edge))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(service.pending_purges().await.unwrap(), marked);
    let marked = service.begin_purge_expired(at(edge + 1)).await.unwrap();
    assert_eq!(record_ids(&marked), ["edge"]);
    assert_eq!(
        missing_id(take(pool.clone(), ITEMS, vec![ids[1]]).await),
        ids[1]
    );
    assert_eq!(service.finish_purge(&ids, after_grace).await.unwrap(), 2);
    take(pool.clone(), ITEMS, vec![ids[2]])
        .await
        .expect("new stays");

    // Many rows: the multi-row insert and the `IN` list in chunks, then two
    // purges at once - no error, every row reported by exactly one of them.
    let many = 1_950_usize;
    let entries: Vec<TrashEntry> = (0..many).map(|n| entry(n, "row")).collect();
    let ids = put(pool, ITEMS, &entries).await;
    assert_eq!(ids.len(), many);
    assert_eq!(count(pool).await, many as i64);
    let half = take(pool.clone(), ITEMS, ids[..many / 2].to_vec())
        .await
        .expect("take half");
    // Each id is the id of its own entry.
    assert!(half
        .iter()
        .enumerate()
        .all(|(n, row)| row.id == ids[n] && row.resource_id == n.to_string()));
    sqlx::query("UPDATE trash SET deleted_at = '2020-01-01T00:00:00Z' WHERE resource = $1")
        .bind(ITEMS)
        .execute(pool)
        .await
        .unwrap();
    let fresh = put(pool, ORDERS, &[entry("fresh", "row")]).await[0];
    // A fixed clock (2020-03-01T00:00:00Z), so the test does not depend on
    // the machine's: past the old rows' period, before the fresh row's.
    let now = at(1_583_020_800);
    let (first, second) = tokio::join!(
        tokio::spawn(mark_all_expired(service.clone(), now)),
        tokio::spawn(mark_all_expired(service.clone(), now)),
    );
    let mut marked = first.unwrap().expect("first purge");
    marked.extend(second.unwrap().expect("second purge"));
    let marked_ids: Vec<i64> = marked.iter().map(|row| row.id).collect();
    let distinct: std::collections::HashSet<i64> = marked_ids.iter().copied().collect();
    assert_eq!(marked.len(), many - many / 2);
    assert_eq!(distinct.len(), marked.len());
    assert_eq!(
        service
            .finish_purge(&marked_ids, after_grace)
            .await
            .unwrap(),
        marked.len() as u64
    );
    assert_eq!(count(pool).await, 1, "the fresh row stays");

    take(pool.clone(), ORDERS, vec![fresh])
        .await
        .expect("clean up");
    assert_eq!(count(pool).await, 0);
}

/// Issue #1312: the shared views' conditional statements (insert, update,
/// delete by the old value) on PostgreSQL.
async fn shared_views_conditional_writes_on_postgres(db: &banto_storage::Db) {
    let settings = SettingsService::new(db.clone());
    let one = r#"{"version":1,"views":[{"id":"a","label":"A"}]}"#;
    let two = r#"{"version":1,"views":[{"id":"a","label":"B"}]}"#;
    let (first, second) = tokio::join!(
        settings.shared_views_set("pg_smoke", one, "0"),
        settings.shared_views_set("pg_smoke", two, "0"),
    );
    assert_ne!(first.is_ok(), second.is_ok(), "exactly one insert wins");
    let current = settings.shared_views_get("pg_smoke").await.unwrap();
    let updated = settings
        .shared_views_set(
            "pg_smoke",
            r#"{"version":1,"views":[{"id":"b","label":"C"}]}"#,
            &current.revision,
        )
        .await
        .expect("update");
    settings
        .shared_views_set("pg_smoke", one, &current.revision)
        .await
        .expect_err("stale revision");
    let emptied = settings
        .shared_views_set(
            "pg_smoke",
            r#"{"version":1,"views":[]}"#,
            &updated.current.revision,
        )
        .await
        .expect("delete");
    assert_eq!(emptied.current.revision, "0");
    assert_eq!(
        settings.get("list.shared_views.pg_smoke").await.unwrap(),
        None
    );
}

/// Issue #1266 (ADR-0044): message overrides on the standard set's
/// PostgreSQL migrations (`0018_message_overrides.sql` and, for the added
/// languages, `0019_message_languages.sql`), through the service
/// the app opens. The keys are picked from the catalog (no key of the
/// template is named: a scaffold preset removes groups of them).
async fn message_overrides_on_postgres(db: &banto_storage::Db) {
    use admin_template_core::message_overrides::{MessageOverrideInput, MessageOverrideStatus};

    let service = admin_template_core::open_message_overrides(db).expect("open_message_overrides");
    let catalog = service.catalog().clone();
    let base = admin_template_core::MESSAGE_BASE_LOCALE;
    let overridable = |key: &&str| {
        !admin_template_core::MESSAGE_OVERRIDE_EXCLUDED_PREFIXES
            .iter()
            .any(|prefix| key.starts_with(prefix))
    };
    let keys: Vec<&str> = catalog.keys().filter(overridable).take(3).collect();
    let entries: Vec<MessageOverrideInput> = keys
        .iter()
        .map(|key| {
            let mut text = "override".to_string();
            for name in catalog.placeholders(key).unwrap() {
                text.push_str(&format!(" {{{name}}}"));
            }
            MessageOverrideInput {
                locale: base.to_string(),
                key: key.to_string(),
                text,
            }
        })
        .collect();
    assert_eq!(
        service.save(&entries, "tester").await.expect("save").len(),
        keys.len()
    );
    // All or nothing: one unknown key, and the valid entry is not written.
    let mut refused = entries.clone();
    refused[0].text = "not written".to_string();
    refused.push(MessageOverrideInput {
        locale: base.to_string(),
        key: "no.such.key.of.this.app".to_string(),
        text: "x".to_string(),
    });
    service
        .save(&refused, "tester")
        .await
        .expect_err("an unknown key");

    let delivery = service.delivery().await.expect("delivery");
    assert_eq!(delivery.fingerprint, catalog.fingerprint());
    assert_eq!(delivery.overrides[base].len(), keys.len());
    assert_eq!(delivery.overrides[base][keys[0]], entries[0].text);
    let rows = service.list().await.expect("list").rows;
    assert_eq!(rows.len(), keys.len());
    assert!(rows
        .iter()
        .all(|row| row.status == MessageOverrideStatus::Active && !row.updated_at.is_empty()));

    assert!(service.reset(base, keys[0]).await.expect("reset").is_some());
    assert_eq!(
        service
            .reset_locale(base)
            .await
            .expect("reset_locale")
            .len(),
        keys.len() - 1
    );
    assert!(service.list().await.expect("list").rows.is_empty());

    // The added languages (ADR-0044 stage 4): the BOOLEAN column and
    // its default, and a removal that takes the texts with it.
    use admin_template_core::message_overrides::MessageLanguageSettings;
    let added = service
        .add_language("pt-br", "Português", base, "tester")
        .await
        .expect("add_language")
        .after
        .expect("the added language");
    assert_eq!((added.code.as_str(), added.published), ("pt-BR", false));
    let mut translated = entries[0].clone();
    translated.locale = "pt-BR".to_string();
    service
        .save(std::slice::from_ref(&translated), "tester")
        .await
        .expect("save a text of the added language");
    let delivery = service.delivery_with_languages().await.expect("delivery");
    assert_eq!(delivery.languages.as_deref(), Some(&[][..]));
    assert!(delivery.overrides.is_empty(), "in preparation: not served");
    service
        .update_language(
            "pt-BR",
            &added.revision,
            &MessageLanguageSettings {
                name: "Português".to_string(),
                fallback_locale: base.to_string(),
                published: true,
            },
            "tester",
        )
        .await
        .expect("update_language");
    let delivery = service.delivery_with_languages().await.expect("delivery");
    assert_eq!(delivery.languages.expect("languages")[0].code, "pt-BR");
    assert_eq!(delivery.overrides["pt-BR"][keys[0]], translated.text);
    let list = service.list_languages().await.expect("list_languages");
    assert_eq!(list[0].translated, 1);
    assert_ne!(list[0].language.revision, added.revision);
    let texts = service.list().await.expect("list").texts_revisions["pt-BR"].clone();
    let removed = service
        .remove_language("pt-BR", &list[0].language.revision, &texts)
        .await
        .expect("remove_language");
    assert_eq!(removed.removed_overrides, 1);
    assert!(service.list().await.expect("list").rows.is_empty());
}

// Issue #207 / roadmap M10: keep this in the existing smoke test so no other
// test resets the shared schema while these concurrent transactions are live.
async fn concurrent_admin_removals_on_postgres(url: &str) {
    use banto_core::BantoError;
    use banto_storage::Db;
    use sqlx::postgres::PgPoolOptions;
    use std::time::Duration;

    // Separate pools rule out a service-local mutex masquerading as DB locking.
    // A stricter session default verifies that the service explicitly selects
    // READ COMMITTED, so a lock waiter sees the preceding writer's commit.
    let options = PgPoolOptions::new()
        .max_connections(2)
        .after_connect(|connection, _| {
            Box::pin(async move {
                sqlx::query("SET default_transaction_isolation = 'repeatable read'")
                    .execute(connection)
                    .await?;
                Ok(())
            })
        });
    let first_pool = options.clone().connect(url).await.unwrap();
    let second_pool = options.connect(url).await.unwrap();
    let control = banto_storage::connect_postgres(url).await.unwrap();
    let first = UsersService::new(Db::Postgres(first_pool.clone()));
    let second = UsersService::new(Db::Postgres(second_pool.clone()));

    /// One way an administrator stops being one that can log in (`Disable`:
    /// Issue #1351).
    #[derive(Clone, Copy)]
    enum Removal {
        Demote,
        Delete,
        Disable,
    }
    use Removal::{Delete, Demote, Disable};

    for (first_op, second_op) in [
        (Demote, Demote),
        (Delete, Delete),
        (Demote, Delete),
        (Disable, Disable),
        (Disable, Demote),
        (Delete, Disable),
    ] {
        sqlx::query("DELETE FROM users WHERE kind = 'account'")
            .execute(&control)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO users (username, password_hash, display_name, role, account_uid) VALUES
             ('owner1', '$argon2id$v=19$m=65536,t=2,p=1$gZiV/M1gPc22ElAH/Jh1Hw$CWOrkoo7oJBQ/iyh7uJ0LO2aLEfrHwTWllSAxT0zRno', 'Original 1', 'admin', 'uid-owner1'),
             ('owner2', '$argon2id$v=19$m=65536,t=2,p=1$gZiV/M1gPc22ElAH/Jh1Hw$CWOrkoo7oJBQ/iyh7uJ0LO2aLEfrHwTWllSAxT0zRno', 'Original 2', 'admin', 'uid-owner2')",
        )
        .execute(&control)
        .await
        .unwrap();
        let before = first.list_users().await.unwrap();
        let first_id = before
            .iter()
            .find(|user| user.username == "owner1")
            .unwrap()
            .id;
        let second_id = before
            .iter()
            .find(|user| user.username == "owner2")
            .unwrap()
            .id;
        let mut gate = control.begin().await.unwrap();
        sqlx::query("LOCK TABLE users IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *gate)
            .await
            .unwrap();

        let launch = |svc: UsersService, id, actor_id, op: Removal| {
            tokio::spawn(async move {
                match op {
                    Delete => svc.delete_user(id, Some(actor_id)).await,
                    Demote => svc
                        .update_user(id, "Changed", Role::Viewer)
                        .await
                        .map(|_| ()),
                    Disable => svc
                        .set_disabled(id, true, Some(actor_id), None)
                        .await
                        .map(|_| ()),
                }
            })
        };
        let a = launch(first.clone(), first_id, second_id, first_op);
        let b = launch(second.clone(), second_id, first_id, second_op);
        // The gate allows SELECTs but blocks mutations. In the old code both
        // calls pass the count check before waiting at their writes; with the
        // fix both wait before their protected reads. Observe real lock waits,
        // rather than assuming an arbitrary sleep was enough to reach them.
        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM pg_locks
                     WHERE relation = 'users'::regclass AND NOT granted",
                )
                .fetch_one(&control)
                .await
                .unwrap();
                if waiting == 2 {
                    break;
                }
                assert!(
                    !a.is_finished() && !b.is_finished(),
                    "operations must wait for the gate"
                );
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("both concurrent operations must reach the database lock gate");
        gate.commit().await.unwrap();
        let (a, b) = tokio::time::timeout(Duration::from_secs(15), async {
            let (a, b) = tokio::join!(a, b);
            (a.unwrap(), b.unwrap())
        })
        .await
        .expect("both operations must complete once the gate opens");
        assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
        let (refused_id, refused_op, error) = if let Err(error) = a {
            (first_id, first_op, error)
        } else {
            (second_id, second_op, b.unwrap_err())
        };
        let expected = match refused_op {
            Demote | Delete => "最後の管理者を降格・削除することはできません",
            Disable => "最後の管理者を無効にすることはできません",
        };
        match error {
            BantoError::Other(message) => assert_eq!(message, expected),
            other => panic!("expected last-admin refusal, got {other:?}"),
        }
        let after = first.list_users().await.unwrap();
        assert_eq!(
            after
                .iter()
                .filter(|user| user.role.is_admin()
                    && user.kind == UserKind::Account
                    && user.disabled_at.is_none())
                .count(),
            1
        );
        assert!(first.has_admin().await.unwrap());
        assert_eq!(
            after.iter().find(|user| user.id == refused_id),
            before.iter().find(|user| user.id == refused_id),
            "a refused operation must preserve its display name and role"
        );
        tokio::time::timeout(
            Duration::from_secs(5),
            second.update_user(refused_id, "Still admin", Role::Admin),
        )
        .await
        .expect("refusal must release its transaction lock")
        .unwrap();
    }

    // Issue #1351 on PostgreSQL: the stamp in `created_at`'s format, the
    // epoch and version of the same UPDATE, the login and the session
    // re-check of a disabled account, and enabling.
    let survivor = first
        .list_users()
        .await
        .unwrap()
        .into_iter()
        .find(|user| user.kind == UserKind::Account && user.role.is_admin())
        .expect("one administrator is left");
    let target = first
        .create_user("disable-me", "password123", "対象", Role::Editor)
        .await
        .unwrap();
    let (before, after) = first
        .set_disabled(target.id, true, Some(survivor.id), Some(1))
        .await
        .unwrap();
    assert_eq!(before.disabled_at, None);
    let stamp = after.disabled_at.clone().expect("disabled_at");
    // `NOW()` stored as text, like `created_at`: `YYYY-MM-DD hh:mm:ss...`.
    assert!(
        stamp.len() >= 19 && stamp.as_bytes()[4] == b'-' && stamp.as_bytes()[10] == b' ',
        "{stamp} / {}",
        after.created_at
    );
    assert_eq!(after.version, 2);
    let epoch: i64 = sqlx::query_scalar("SELECT auth_epoch FROM users WHERE id = $1")
        .bind(target.id)
        .fetch_one(&control)
        .await
        .unwrap();
    assert_eq!(epoch, target.auth_epoch + 1);
    assert!(first.get_by_username("disable-me").await.unwrap().is_none());
    assert!(first
        .verify("disable-me", "password123")
        .await
        .unwrap()
        .is_none());
    first
        .change_password("disable-me", "password123", "newpassword1")
        .await
        .expect_err("a disabled account cannot change its password");
    // Already disabled: nothing moves.
    let (same_before, same_after) = second
        .set_disabled(target.id, true, None, None)
        .await
        .unwrap();
    assert_eq!((&same_before, &same_after), (&after, &after));
    let stale = second
        .set_disabled(target.id, false, None, Some(1))
        .await
        .unwrap_err();
    assert!(matches!(stale, BantoError::Conflict { .. }), "{stale:?}");
    let (_, enabled) = second
        .set_disabled(target.id, false, None, Some(2))
        .await
        .unwrap();
    assert_eq!((enabled.disabled_at, enabled.version), (None, 3));
    let back = first
        .verify("disable-me", "password123")
        .await
        .unwrap()
        .expect("enabled again");
    assert_eq!(back.auth_epoch, target.auth_epoch + 1);

    // Issue #1351 on PostgreSQL: a recorded login stamps `last_login_at` in
    // `created_at`'s format and moves nothing else; verifying alone (above)
    // recorded nothing; an edit with the version read before is no conflict.
    type Stamps = (i64, i64, String, Option<String>);
    const STAMPS_SQL: &str =
        "SELECT auth_epoch, version, updated_at, last_login_at FROM users WHERE id = $1";
    let stamps: Stamps = sqlx::query_as(STAMPS_SQL)
        .bind(target.id)
        .fetch_one(&control)
        .await
        .unwrap();
    assert_eq!(stamps.3, None, "verify records no login");
    assert_eq!(stamps.1, enabled.version);
    first.record_login(target.id).await.unwrap();
    let recorded: Stamps = sqlx::query_as(STAMPS_SQL)
        .bind(target.id)
        .fetch_one(&control)
        .await
        .unwrap();
    assert_eq!(
        (recorded.0, recorded.1, &recorded.2),
        (stamps.0, stamps.1, &stamps.2)
    );
    let login_stamp = recorded.3.expect("last_login_at");
    assert!(
        login_stamp.len() >= 19
            && login_stamp.as_bytes()[4] == b'-'
            && login_stamp.as_bytes()[10] == b' ',
        "{login_stamp}"
    );
    let listed = second
        .list_users()
        .await
        .unwrap()
        .into_iter()
        .find(|user| user.id == target.id)
        .unwrap();
    assert_eq!(listed.last_login_at.as_deref(), Some(login_stamp.as_str()));
    let (_, edited) = second
        .update_user_checked_returning_previous(
            target.id,
            "対象（編集）",
            Role::Editor,
            Some(enabled.version),
        )
        .await
        .expect("a login in between is not a conflict");
    assert_eq!(edited.last_login_at.as_deref(), Some(login_stamp.as_str()));
    // The built-in row is never written.
    let builtin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE kind = 'builtin'")
        .fetch_one(&control)
        .await
        .unwrap();
    first.record_login(builtin_id).await.unwrap();
    let builtin_login: Option<String> =
        sqlx::query_scalar("SELECT last_login_at FROM users WHERE kind = 'builtin'")
            .fetch_one(&control)
            .await
            .unwrap();
    assert_eq!(builtin_login, None);

    // Issue #1363 on PostgreSQL: ending the sessions advances the epoch by
    // one and moves neither `version` nor `updated_at`; the built-in row is
    // refused.
    let before_end: Stamps = sqlx::query_as(STAMPS_SQL)
        .bind(target.id)
        .fetch_one(&control)
        .await
        .unwrap();
    let (ended, new_epoch) = second.end_sessions(target.id).await.unwrap();
    assert_eq!(ended.id, target.id);
    assert_eq!(new_epoch, before_end.0 + 1);
    let after_end: Stamps = sqlx::query_as(STAMPS_SQL)
        .bind(target.id)
        .fetch_one(&control)
        .await
        .unwrap();
    assert_eq!(
        after_end,
        (new_epoch, before_end.1, before_end.2, before_end.3)
    );
    let refused = first.end_sessions(builtin_id).await.unwrap_err();
    assert!(matches!(refused, BantoError::Forbidden), "{refused:?}");

    // Another transaction holds the row: the password still verifies (MVCC),
    assert_eq!(builtin_login, None);

    // Another transaction holds the row: the password still verifies (MVCC),
    // the login goes on without the stamp, and the server gave the statement
    // up, so no backend is left waiting on the lock.
    let mut holder = control.begin().await.unwrap();
    sqlx::query("UPDATE users SET display_name = display_name WHERE id = $1")
        .bind(target.id)
        .execute(&mut *holder)
        .await
        .unwrap();
    assert!(first
        .verify("disable-me", "password123")
        .await
        .unwrap()
        .is_some());
    let started = std::time::Instant::now();
    first.record_login(target.id).await.unwrap_err();
    first.record_login_or_warn(target.id).await;
    let waited = started.elapsed();
    assert!(waited < std::time::Duration::from_secs(10), "{waited:?}");
    let waiting: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pg_stat_activity WHERE datname = current_database() \
         AND wait_event_type = 'Lock' AND query LIKE 'UPDATE users SET last_login_at%'",
    )
    .fetch_one(&mut *holder)
    .await
    .unwrap();
    assert_eq!(waiting, 0);
    holder.rollback().await.unwrap();
    // The limit was for that transaction only, and the pool still works.
    let limits: Vec<String> = {
        let mut conn = first_pool.acquire().await.unwrap();
        sqlx::query_scalar("SELECT current_setting('statement_timeout')")
            .fetch_all(&mut *conn)
            .await
            .unwrap()
    };
    assert_ne!(limits, ["1s"]);
    first.record_login(target.id).await.unwrap();
    first.delete_user(target.id, None).await.unwrap();

    // Issue #1351 on PostgreSQL: "must change the password". The BOOLEAN
    // column, the epoch of the same UPDATE, the reset and the own change.
    type Mark = (bool, i64, i64);
    const MARK_SQL: &str =
        "SELECT must_change_password, auth_epoch, version FROM users WHERE id = $1";
    let mark_of = |id: i64| {
        let control = control.clone();
        async move {
            sqlx::query_as::<_, Mark>(MARK_SQL)
                .bind(id)
                .fetch_one(&control)
                .await
                .unwrap()
        }
    };
    let plain = first
        .create_user("mark-me", "password123", "対象", Role::Editor)
        .await
        .unwrap();
    let e = plain.auth_epoch;
    assert_eq!(mark_of(plain.id).await, (false, e, 1));
    assert!(!first.password_change_required(plain.id).await.unwrap());
    // Set: the epoch and the version move with it.
    let (before, after) = first
        .set_must_change_password(plain.id, true, Some(survivor.id), Some(1))
        .await
        .unwrap();
    assert!(!before.must_change_password && after.must_change_password);
    assert_eq!(mark_of(plain.id).await, (true, e + 1, 2));
    assert!(second.password_change_required(plain.id).await.unwrap());
    assert!(
        second
            .list_users()
            .await
            .unwrap()
            .into_iter()
            .find(|user| user.id == plain.id)
            .unwrap()
            .must_change_password
    );
    // Asked again: nothing moves. A stale version: a conflict.
    first
        .set_must_change_password(plain.id, true, None, None)
        .await
        .unwrap();
    assert_eq!(mark_of(plain.id).await, (true, e + 1, 2));
    first
        .set_must_change_password(plain.id, false, None, Some(1))
        .await
        .expect_err("stale version");
    // Oneself and the built-in row are refused.
    first
        .set_must_change_password(plain.id, true, Some(plain.id), None)
        .await
        .expect_err("not oneself");
    first
        .set_must_change_password(builtin_id, true, None, None)
        .await
        .expect_err("not the built-in row");
    // Cleared: the epoch stays (the session of the account goes on).
    first
        .set_must_change_password(plain.id, false, None, Some(2))
        .await
        .unwrap();
    assert_eq!(mark_of(plain.id).await, (false, e + 1, 3));
    // A reset sets it or clears it; the epoch moves either way.
    first
        .reset_password_with_password_change(plain.id, "temporary-pass-1", true)
        .await
        .unwrap();
    assert_eq!(mark_of(plain.id).await, (true, e + 2, 4));
    // The account still logs in, and the same password is no change.
    assert!(first
        .verify("mark-me", "temporary-pass-1")
        .await
        .unwrap()
        .is_some());
    first
        .change_password("mark-me", "temporary-pass-1", "temporary-pass-1")
        .await
        .expect_err("the same password while the mark is set");
    assert_eq!(mark_of(plain.id).await, (true, e + 2, 4));
    // The own change clears it.
    first
        .change_password("mark-me", "temporary-pass-1", "my-own-password-1")
        .await
        .unwrap();
    assert_eq!(mark_of(plain.id).await, (false, e + 3, 5));
    // Without the mark the same password is accepted, as before.
    first
        .change_password("mark-me", "my-own-password-1", "my-own-password-1")
        .await
        .unwrap();
    assert_eq!(mark_of(plain.id).await, (false, e + 4, 5));
    first
        .reset_password(plain.id, "temporary-pass-2")
        .await
        .unwrap();
    assert_eq!(mark_of(plain.id).await, (false, e + 5, 5));
    // An account created with the mark.
    let marked = first
        .create_user_with_password_change("born-marked", "password123", "新人", Role::Viewer, true)
        .await
        .unwrap();
    assert_eq!(mark_of(marked.id).await, (true, marked.auth_epoch, 1));

    // A change of one's own password that has verified the current one, and
    // an administrator who then marks (or disables) the account before the
    // write: the change writes nothing. The administrator's UPDATE is held
    // open here until the change is waiting on the row, so the order is the
    // one described and not a matter of timing.
    for disable in [false, true] {
        let name = if disable { "race-disable" } else { "race-mark" };
        let racer = first
            .create_user(name, "password123", "競合", Role::Editor)
            .await
            .unwrap();
        let mut admin = control.begin().await.unwrap();
        let sql = if disable {
            "UPDATE users SET disabled_at = to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS'), \
             auth_epoch = auth_epoch + 1, version = version + 1 WHERE id = $1"
        } else {
            "UPDATE users SET must_change_password = TRUE, auth_epoch = auth_epoch + 1, \
             version = version + 1 WHERE id = $1"
        };
        sqlx::query(sql)
            .bind(racer.id)
            .execute(&mut *admin)
            .await
            .unwrap();
        // The change reads the committed row (not marked, epoch 1), verifies,
        // and its UPDATE waits for the administrator's transaction.
        // (Over `control`, whose sessions have the server's default READ
        // COMMITTED like the app's: `first` and `second` are REPEATABLE READ
        // here, where the waiting UPDATE fails with a serialization error
        // instead - no write either, but not the path the app takes.)
        let changer = UsersService::new(Db::Postgres(control.clone()));
        let change = tokio::spawn(async move {
            changer
                .change_password(name, "password123", "my-own-password-1")
                .await
        });
        // Polled outside `admin`: a transaction keeps the `pg_stat_activity`
        // it read first until it ends, so inside it the wait never shows.
        let mut waiting = 0i64;
        for _ in 0..200 {
            waiting = sqlx::query_scalar(
                "SELECT COUNT(*) FROM pg_stat_activity WHERE datname = current_database() \
                 AND wait_event_type = 'Lock' AND query LIKE 'UPDATE users SET password_hash%'",
            )
            .fetch_one(&control)
            .await
            .unwrap();
            if waiting == 1 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(waiting, 1, "{name}: the change never reached its write");
        admin.commit().await.unwrap();
        let refused = tokio::time::timeout(Duration::from_secs(10), change)
            .await
            .expect("the change returns")
            .unwrap()
            .expect_err("the change must not be written");
        assert!(
            matches!(
                &refused,
                banto_core::BantoError::Validation { field_errors }
                    if field_errors.iter().any(|error| error.field == "currentPassword")
            ),
            "{name}: {refused:?}"
        );
        let (mark, epoch, version) = mark_of(racer.id).await;
        assert_eq!(
            (mark, epoch, version),
            (!disable, racer.auth_epoch + 1, 2),
            "{name}"
        );
        let disabled: Option<String> =
            sqlx::query_scalar("SELECT disabled_at FROM users WHERE id = $1")
                .bind(racer.id)
                .fetch_one(&control)
                .await
                .unwrap();
        assert_eq!(disabled.is_some(), disable, "{name}");
        // The password is the old one.
        if !disable {
            assert!(first.verify(name, "password123").await.unwrap().is_some());
            assert!(first
                .verify(name, "my-own-password-1")
                .await
                .unwrap()
                .is_none());
        }
        first.delete_user(racer.id, None).await.unwrap();
    }
    first.delete_user(plain.id, None).await.unwrap();
    first.delete_user(marked.id, None).await.unwrap();

    first_pool.close().await;
    second_pool.close().await;
    control.close().await;
}

/// Migration 0009's expression index must be the very expression
/// `banto-storage`'s PostgreSQL `between` generates
/// (`CAST(col AS TEXT) COLLATE "C"`), or the planner cannot use it. With
/// sequential scans disabled the planner takes any usable index, so an
/// expression mismatch shows up as a `Seq Scan` in the plan.
async fn period_filter_uses_the_collate_c_index(url: &str) {
    let pool = banto_storage::connect_postgres(url)
        .await
        .expect("connect for EXPLAIN");
    let mut conn = pool.acquire().await.expect("acquire for EXPLAIN");
    sqlx::query("ANALYZE items")
        .execute(&mut *conn)
        .await
        .expect("analyze items");
    sqlx::query("SET enable_seqscan = off")
        .execute(&mut *conn)
        .await
        .expect("disable seqscan");
    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT id FROM items \
         WHERE CAST(updated_at AS TEXT) COLLATE \"C\" >= $1 \
         AND CAST(updated_at AS TEXT) COLLATE \"C\" < $2",
    )
    .bind("2020-01-01")
    .bind("2020-01-02")
    .fetch_all(&mut *conn)
    .await
    .expect("explain between");
    let plan = plan.join("\n");
    assert!(
        plan.contains("idx_items_updated_at"),
        "between on items.updated_at should use idx_items_updated_at:\n{plan}"
    );
    drop(conn);
    pool.close().await;
}

/// Issue #1330: the readiness check reaches PostgreSQL, and answers `503`
/// once the database cannot be queried. Reads nothing, so it does not care
/// about the schema the test above resets.
#[tokio::test]
async fn health_ready_follows_the_postgres_connection() {
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    let Ok(url) = std::env::var("BANTO_TEST_PG_URL") else {
        eprintln!("pg_smoke: BANTO_TEST_PG_URL unset - skipping (no PostgreSQL server)");
        return;
    };
    let pool = banto_storage::connect_postgres(&url)
        .await
        .expect("connect");
    let ready = |db| async {
        admin_template_core::rest::health_router(db)
            .oneshot(
                Request::get("/api/health/ready")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };

    let db = banto_storage::Db::Postgres(pool.clone());
    assert_eq!(ready(db.clone()).await, StatusCode::OK);
    pool.close().await;
    // A new router: no result to reuse.
    assert_eq!(ready(db).await, StatusCode::SERVICE_UNAVAILABLE);
}

/// Issue #1361: `ItemsService` with the trash on PostgreSQL - the arms that
/// SQLite's tests cannot stand for. The copy goes in with the delete
/// (`READ COMMITTED`, `DELETE ... RETURNING`), a restore brings the same id,
/// version and `updated_at` back into the `IDENTITY` table, and a refusal in
/// the middle (PostgreSQL aborts the transaction at the failed statement)
/// leaves both tables as they were. Leaves no row behind.
async fn items_trash_on_postgres(db: &banto_storage::Db) {
    use admin_template_core::items::Item;
    use banto_core::BantoError;

    let pool = db.as_postgres().expect("a PostgreSQL handle");
    let items = ItemsService::new(db.clone())
        .with_today(|| "2031-02-03".to_string())
        .with_trash();
    let input = |name: &str, version: Option<i64>| ItemInput {
        name: name.to_string(),
        price: 7,
        stock: 3,
        version,
    };
    let trash_count = || async {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM trash WHERE resource = 'items'")
            .fetch_one(pool)
            .await
            .expect("count the trash")
    };
    let not_in_trash = |result: Result<Vec<Item>, BantoError>| match result {
        Err(BantoError::NotFound { resource, .. }) if resource == "trash" => {}
        other => panic!("expected NotFound in the trash, got {other:?}"),
    };
    assert_eq!(trash_count().await, 0);
    // The parts of the smoke test before this one leave rows of their own.
    let rows_before = items
        .list(ListParams::default())
        .await
        .expect("list")
        .total_count;

    // --- delete -> restore: the same row; the second restore is a 404 --------
    let created = items.create(input("ごみ箱A", None)).await.expect("create");
    let before = items
        .update(created.id, input("ごみ箱A2", Some(1)))
        .await
        .expect("update");
    let stale = items.delete_as(before.id, Some(1), Some("pg")).await;
    assert!(
        matches!(stale, Err(BantoError::Conflict { .. })),
        "{stale:?}"
    );
    let missing = items.delete_as(i64::MAX, None, Some("pg")).await;
    assert!(
        matches!(missing, Err(BantoError::NotFound { .. })),
        "{missing:?}"
    );
    assert_eq!(trash_count().await, 0, "a refused delete copies nothing");

    let deleted = items
        .delete_as(before.id, Some(2), Some("pg"))
        .await
        .expect("delete to the trash");
    assert_eq!(deleted.item, before);
    let first = deleted.trash_id.expect("a trash id");
    assert!(items.get(before.id).await.is_err());
    let (title, deleted_by): (String, Option<String>) =
        sqlx::query_as("SELECT title, deleted_by FROM trash WHERE id = $1")
            .bind(first)
            .fetch_one(pool)
            .await
            .expect("the trash row");
    assert_eq!(
        (title.as_str(), deleted_by.as_deref()),
        ("ごみ箱A2", Some("pg"))
    );
    // #1357: folded only where the application asked for it.
    let list = banto_admin_services::trash::TrashService::new(db.clone());
    for (service, expected) in [(list.clone(), 0), (list.with_folded_search(), 1)] {
        let found = service
            .list(ListParams {
                search: Some("ｺﾞﾐ箱Ａ".to_string()),
                ..Default::default()
            })
            .await
            .expect("search the trash");
        assert_eq!(found.total_count, expected);
    }

    assert_eq!(
        items.restore(&[first]).await.expect("restore"),
        vec![before.clone()]
    );
    assert_eq!(items.get(before.id).await.expect("restored"), before);
    not_in_trash(items.restore(&[first]).await);

    // --- delete -> restore -> delete: the first trash id stays gone ----------
    let second = items
        .delete_as(before.id, None, Some("pg"))
        .await
        .expect("delete again")
        .trash_id
        .expect("a trash id");
    assert_ne!(first, second);
    not_in_trash(items.restore(&[first]).await);
    assert!(items.get(before.id).await.is_err());
    assert_eq!(trash_count().await, 1);

    // --- a copy that is refused rolls the delete back ------------------------
    let blocked = items.create(input("ごみ箱B", None)).await.expect("create");
    let other = items.create(input("ごみ箱C", None)).await.expect("create");
    let in_the_way: i64 = sqlx::query_scalar(
        "INSERT INTO trash (resource, resource_id, title, snapshot, deleted_at) \
         VALUES ('items', $1, 'in the way', '{}', '2031-01-01T00:00:00Z') RETURNING id",
    )
    .bind(blocked.id.to_string())
    .fetch_one(pool)
    .await
    .expect("occupy the record");
    let refused = items.delete_as(blocked.id, None, Some("pg")).await;
    assert!(
        matches!(refused, Err(BantoError::Storage(_))),
        "{refused:?}"
    );
    let bulk = |ids: &[i64]| BulkDeleteTarget::Ids {
        items: ids
            .iter()
            .map(|&id| BulkDeleteItem { id, version: None })
            .collect(),
    };
    let refused = items
        .bulk_delete_as(&bulk(&[other.id, blocked.id]), Some("pg"))
        .await;
    assert!(
        matches!(refused, Err(BantoError::Storage(_))),
        "{refused:?}"
    );
    assert_eq!(items.get(blocked.id).await.expect("kept"), blocked);
    assert_eq!(items.get(other.id).await.expect("kept"), other);
    assert_eq!(trash_count().await, 2);
    sqlx::query("DELETE FROM trash WHERE id = $1")
        .bind(in_the_way)
        .execute(pool)
        .await
        .expect("free the record");

    // --- bulk: trash ids in request order; one row in the way restores none --
    let deleted = items
        .bulk_delete_as(&bulk(&[other.id, blocked.id]), Some("pg"))
        .await
        .expect("bulk delete to the trash");
    assert_eq!(deleted.ids, vec![other.id, blocked.id]);
    let trash_ids = deleted.trash_ids.expect("trash ids");
    let record: String = sqlx::query_scalar("SELECT resource_id FROM trash WHERE id = $1")
        .bind(trash_ids[0])
        .fetch_one(pool)
        .await
        .expect("the first trash row");
    assert_eq!(record, other.id.to_string());

    sqlx::query(
        "INSERT INTO items (id, name, price, stock, updated_at) \
         VALUES ($1, 'squatter', 1, 1, '2031-01-01')",
    )
    .bind(blocked.id)
    .execute(pool)
    .await
    .expect("take the id");
    match items.restore(&trash_ids).await {
        Err(BantoError::Conflict { message, current }) => {
            assert_eq!(message, "同じ値の行があるので戻せません");
            assert!(current.is_none());
        }
        other => panic!("expected Conflict, got {other:?}"),
    }
    assert!(items.get(other.id).await.is_err(), "all or nothing");
    assert_eq!(trash_count().await, 3);
    sqlx::query("DELETE FROM items WHERE id = $1")
        .bind(blocked.id)
        .execute(pool)
        .await
        .expect("free the id");

    // --- a copy that no longer fits: 422, and it stays ----------------------
    let original: String = sqlx::query_scalar("SELECT snapshot FROM trash WHERE id = $1")
        .bind(trash_ids[1])
        .fetch_one(pool)
        .await
        .expect("the copy");
    sqlx::query("UPDATE trash SET snapshot = $1 WHERE id = $2")
        .bind(format!("{{\"id\":{},\"name\":\"x\"}}", blocked.id))
        .bind(trash_ids[1])
        .execute(pool)
        .await
        .expect("break the copy");
    let unfit = items.restore(&trash_ids).await;
    assert!(
        matches!(unfit, Err(BantoError::Validation { .. })),
        "{unfit:?}"
    );
    assert!(items.get(other.id).await.is_err(), "all or nothing");
    assert_eq!(trash_count().await, 3);
    sqlx::query("UPDATE trash SET snapshot = $1 WHERE id = $2")
        .bind(&original)
        .bind(trash_ids[1])
        .execute(pool)
        .await
        .expect("mend the copy");
    assert_eq!(
        items.restore(&trash_ids).await.expect("restore both"),
        vec![other.clone(), blocked.clone()]
    );

    // --- a delete without a version that waits for an update ----------------
    // The update holds the row's lock; the delete (no version, so no read
    // before it) waits, then removes the row AS UPDATED. The copy must be
    // that row, not the one from before the update.
    let mut holder = pool.begin().await.expect("begin the update");
    sqlx::query(
        "UPDATE items SET name = 'updated while deleting', version = version + 1 WHERE id = $1",
    )
    .bind(other.id)
    .execute(&mut *holder)
    .await
    .expect("update under a lock");
    let racing = {
        let items = items.clone();
        let id = other.id;
        tokio::spawn(async move { items.delete_as(id, None, Some("pg")).await })
    };
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(!racing.is_finished(), "the delete waits for the row's lock");
    holder.commit().await.expect("commit the update");
    let raced = racing
        .await
        .expect("join")
        .expect("the delete goes through after the update");
    assert_eq!(raced.item.name, "updated while deleting");
    assert_eq!(raced.item.version, other.version + 1);
    let raced_id = raced.trash_id.expect("a trash id");
    let copy: String = sqlx::query_scalar("SELECT snapshot FROM trash WHERE id = $1")
        .bind(raced_id)
        .fetch_one(pool)
        .await
        .expect("the copy");
    assert_eq!(
        serde_json::from_str::<Item>(&copy).expect("an item"),
        raced.item,
        "the copy is the row the DELETE removed"
    );
    assert_eq!(
        items.restore(&[raced_id]).await.expect("restore"),
        vec![raced.item]
    );

    // --- clean up: for good, through a service without the trash ------------
    items
        .restore(&[second])
        .await
        .expect("restore the first row");
    let for_good = ItemsService::new(db.clone());
    for id in [before.id, blocked.id, other.id] {
        let gone = for_good.delete_as(id, None, None).await.expect("delete");
        assert_eq!(gone.trash_id, None);
    }
    assert_eq!(trash_count().await, 0);
    let left = items.list(ListParams::default()).await.expect("list");
    assert_eq!(left.total_count, rows_before);
}

/// Issue #1361: with every item gone (and nothing in the trash) a start puts
/// the sample rows in again, but as new rows - an id that was ever used does
/// not come back. Two starts at once still seed one set.
async fn seeding_again_uses_new_ids_on_postgres(url: &str, db: &banto_storage::Db) {
    let pool = db.as_postgres().expect("a PostgreSQL handle");
    sqlx::query("DELETE FROM items")
        .execute(pool)
        .await
        .expect("empty the items");
    let last_used: i64 = sqlx::query_scalar("SELECT last_value FROM items_id_seq")
        .fetch_one(pool)
        .await
        .expect("the last id handed out");
    assert!(last_used > 1_000, "got {last_used}");

    let (first, second) = tokio::join!(init_db_from_target(url), init_db_from_target(url));
    for started in [first, second] {
        let started = started.expect("start on the emptied database");
        started.as_postgres().expect("postgres").close().await;
    }
    let (count, lowest): (i64, i64) = sqlx::query_as("SELECT COUNT(*), MIN(id) FROM items")
        .fetch_one(pool)
        .await
        .expect("the sample rows");
    assert_eq!((count, lowest), (1_000, last_used + 1));
}
// [scaffold:comments] begin

/// Issue #1365 on the REAL PostgreSQL migration
/// (`migrations-postgres/0027_record_comments.sql`): the rules of
/// `comment_wiring` through the service's PostgreSQL arms - write, list with
/// `canEdit` / `canDelete`, the writer rule, the conflict's `current`, the
/// parent in the trash. The SQLite twins are in `src/comment_wiring/tests.rs`.
/// Leaves no row behind.
async fn comments_on_postgres(db: &banto_storage::Db) {
    use admin_template_core::comment_wiring::{
        answer_conflict, create_comment, delete_comment, list_comments, update_comment,
        CommentCaller, CommentParents, CommentsService,
    };
    use admin_template_core::resources::AppResources;
    use admin_template_core::users::SessionPermissions;
    use banto_core::BantoError;

    let (events, _rx) = tokio::sync::broadcast::channel(1);
    let items = ItemsService::new(db.clone()).with_trash();
    let parents = CommentParents::new(items.clone(), AppResources::new(db, &events));
    let comments = CommentsService::new(db.clone());
    let none = SessionPermissions::none();
    let caller = |username: &'static str, role: Role, uid: Option<&'static str>| CommentCaller {
        username,
        name: username,
        role,
        permissions: &none,
        uid,
        public_viewer: false,
    };
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    let bob = caller("bob", Role::Editor, Some("uid-bob"));
    let admin = caller("root", Role::Admin, Some("uid-root"));
    let device = caller("panel", Role::Editor, None);

    let item = items
        .create(ItemInput {
            name: "commented on postgres".to_string(),
            price: 1,
            stock: 1,
            version: None,
        })
        .await
        .expect("an item");
    let parent = item.id.to_string();

    let first = create_comment(&comments, &parents, &alice, "items", &parent, "first")
        .await
        .expect("a comment on PostgreSQL")
        .comment;
    assert!(first.can_edit && first.can_delete);
    let by_device = create_comment(&comments, &parents, &device, "items", &parent, "second")
        .await
        .expect("a comment without an account id")
        .comment;
    assert_eq!(by_device.comment.author_uid, None);
    assert!(!by_device.can_edit && !by_device.can_delete);

    let page = list_comments(&comments, &parents, &bob, "items", &parent, None)
        .await
        .expect("the list");
    assert_eq!(
        page.rows
            .iter()
            .map(|row| row.comment.id)
            .collect::<Vec<_>>(),
        vec![by_device.comment.id, first.comment.id],
        "newest first"
    );
    assert!(page.rows.iter().all(|row| !row.can_edit && !row.can_delete));
    let older = list_comments(
        &comments,
        &parents,
        &bob,
        "items",
        &parent,
        Some(by_device.comment.id),
    )
    .await
    .expect("the page before the cursor");
    assert_eq!(older.rows.len(), 1);

    // The writer rule and the conflict.
    let refused = update_comment(&comments, &parents, &bob, first.comment.id, 1, "x")
        .await
        .unwrap_err();
    assert!(matches!(refused.error, BantoError::Forbidden));
    let refused = update_comment(&comments, &parents, &device, by_device.comment.id, 1, "x")
        .await
        .unwrap_err();
    assert!(matches!(refused.error, BantoError::Forbidden));
    let edited = update_comment(&comments, &parents, &alice, first.comment.id, 1, "edited")
        .await
        .expect("the writer edits")
        .comment;
    assert_eq!(edited.comment.version, 2);
    assert!(edited.comment.updated_at.is_some());
    let stale = update_comment(&comments, &parents, &alice, first.comment.id, 1, "again")
        .await
        .unwrap_err();
    // No text until the path has authorized the session anew ...
    assert!(matches!(
        stale.error,
        BantoError::Conflict { current: None, .. }
    ));
    let conflict = stale.conflict.expect("a conflict to answer");
    // ... and then only for a caller who may still write to it.
    match answer_conflict(&comments, &parents, &alice, conflict)
        .await
        .error
    {
        BantoError::Conflict { current, .. } => {
            let current = current.expect("current");
            assert_eq!(current["body"], "edited");
            assert_eq!(current["canEdit"], true);
            assert!(!current.to_string().contains("uid"));
        }
        other => panic!("expected a conflict, got {other}"),
    }
    let stale = update_comment(&comments, &parents, &alice, first.comment.id, 1, "again")
        .await
        .unwrap_err();
    let lost_role = caller("alice", Role::Viewer, Some("uid-alice"));
    let conflict = stale.conflict.expect("a conflict to answer");
    let refused = answer_conflict(&comments, &parents, &lost_role, conflict).await;
    assert!(
        matches!(&refused.error, BantoError::NotFound { resource, .. } if resource == "comments")
    );

    // The parent in the trash: out of reach; restored: back.
    let deleted = items
        .delete_as(item.id, None, Some("alice"))
        .await
        .expect("delete the item");
    let trash_id = deleted.trash_id.expect("the item went to the trash");
    let hidden = list_comments(&comments, &parents, &alice, "items", &parent, None)
        .await
        .unwrap_err();
    assert!(matches!(hidden, BantoError::NotFound { .. }));
    let hidden = delete_comment(&comments, &parents, &admin, first.comment.id, 2)
        .await
        .unwrap_err();
    assert!(
        matches!(&hidden.error, BantoError::NotFound { resource, .. } if resource == "comments")
    );
    items.restore(&[trash_id]).await.expect("restore the item");

    delete_comment(&comments, &parents, &admin, by_device.comment.id, 1)
        .await
        .expect("an admin deletes");
    delete_comment(&comments, &parents, &alice, first.comment.id, 2)
        .await
        .expect("the writer deletes");
    let page = list_comments(&comments, &parents, &alice, "items", &parent, None)
        .await
        .expect("the list");
    assert!(page.rows.is_empty());
    // Not through the trash: nothing of this check stays behind.
    ItemsService::new(db.clone())
        .delete(item.id)
        .await
        .expect("remove the item");
}

/// Design §4.4 on PostgreSQL: the sweep of a delete that did not go to the
/// trash, what counts as a stray (`sweep_stray_comments` is ONE statement in
/// PostgreSQL's spelling), and a restore at the same time. The SQLite twins
/// are in `src/comment_wiring/cleanup_tests.rs`. Leaves no row behind.
async fn comments_of_a_parent_that_goes_on_postgres(db: &banto_storage::Db) {
    use admin_template_core::comment_wiring::{
        sweep_items_comments, sweep_stray_comments, CommentLeftovers, CommentsService,
    };
    use banto_comments::{CommentAuthor, NewComment};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let pool = db.as_postgres().unwrap();
    let comments = CommentsService::new(db.clone());
    let plain = ItemsService::new(db.clone());
    let trashing = ItemsService::new(db.clone()).with_trash();
    let item = |name: &'static str| {
        let plain = plain.clone();
        async move {
            let input = ItemInput {
                name: name.to_string(),
                price: 1,
                stock: 1,
                version: None,
            };
            plain.create(input).await.expect("an item").id
        }
    };
    // Straight into the table: the parent is not looked at.
    let comment = |resource: &'static str, resource_id: String| {
        let comments = comments.clone();
        async move {
            comments
                .create(NewComment {
                    resource: resource.to_string(),
                    resource_id,
                    body: "pg-smoke comment".to_string(),
                    author: CommentAuthor {
                        uid: None,
                        username: "pg-smoke".to_string(),
                        name: "pg-smoke".to_string(),
                    },
                })
                .await
                .expect("a comment");
        }
    };
    let count = |resource: &'static str, resource_id: String| {
        let comments = comments.clone();
        async move {
            comments
                .list_for_record(resource, &resource_id, None)
                .await
                .expect("a page")
                .rows
                .len()
        }
    };
    // Whatever an earlier check left is not this one's to count.
    sweep_stray_comments(db).await.expect("a first sweep");

    // A delete without the trash takes the comments of that item only.
    let (gone, alive) = (item("pg gone").await, item("pg alive").await);
    for id in [gone, gone, alive] {
        comment("items", id.to_string()).await;
    }
    plain.delete(gone).await.expect("delete");
    let detail = sweep_items_comments(
        CommentLeftovers::possible(&plain),
        &[gone],
        serde_json::json!({}),
    )
    .await;
    assert_eq!(detail, serde_json::json!({ "commentsRemoved": 2 }));
    assert_eq!(count("items", alive.to_string()).await, 1);

    // Strays: a parent that is in neither place - and a text that is no
    // number, which must not be an error here.
    let (trashed, marked) = (item("pg trashed").await, item("pg marked").await);
    for id in [trashed, marked] {
        comment("items", id.to_string()).await;
    }
    trashing
        .delete_as(trashed, None, None)
        .await
        .expect("to the trash");
    let marked_trash = trashing
        .delete_as(marked, None, None)
        .await
        .expect("to the trash")
        .trash_id
        .expect("a trash id");
    sqlx::query("UPDATE trash SET purging_at = '2027-01-01T00:00:00Z' WHERE id = $1")
        .bind(marked_trash)
        .execute(pool)
        .await
        .expect("mark the row");
    comment("pg_smoke_widgets", "no-such".to_string()).await;
    comment("items", gone.to_string()).await;
    comment("items", "abc".to_string()).await;
    comment("items", format!("0{alive}")).await;
    assert_eq!(sweep_stray_comments(db).await.expect("the sweep"), 3);
    for id in [alive, trashed, marked] {
        assert_eq!(count("items", id.to_string()).await, 1, "item {id}");
    }
    assert_eq!(count("pg_smoke_widgets", "no-such".to_string()).await, 1);
    assert_eq!(sweep_stray_comments(db).await.expect("again"), 0);

    // An item goes to the trash and comes back, over and over, while strays
    // are removed on another connection without a pause.
    comment("items", gone.to_string()).await;
    let stop = Arc::new(AtomicBool::new(false));
    let sweeper = tokio::spawn({
        let (stop, db) = (stop.clone(), db.clone());
        async move {
            let (mut sweeps, mut removed) = (0u32, 0);
            while !stop.load(Ordering::SeqCst) {
                removed += sweep_stray_comments(&db).await.expect("a sweep");
                sweeps += 1;
                tokio::task::yield_now().await;
            }
            (sweeps, removed)
        }
    });
    for _ in 0..100 {
        let trash_id = trashing
            .delete_as(alive, None, None)
            .await
            .expect("to the trash")
            .trash_id
            .expect("a trash id");
        trashing.restore(&[trash_id]).await.expect("restore");
    }
    stop.store(true, Ordering::SeqCst);
    let (sweeps, removed) = sweeper.await.expect("the sweeper");
    assert!(sweeps > 0, "the sweeper never ran");
    assert_eq!(removed, 1, "the one real stray");
    assert_eq!(count("items", alive.to_string()).await, 1);

    // Nothing of this check stays behind.
    sqlx::query("DELETE FROM trash WHERE resource = 'items' AND resource_id IN ($1, $2)")
        .bind(trashed.to_string())
        .bind(marked.to_string())
        .execute(pool)
        .await
        .expect("empty the trash");
    plain.delete(alive).await.expect("remove the item");
    sqlx::query("DELETE FROM record_comments WHERE resource = 'pg_smoke_widgets'")
        .execute(pool)
        .await
        .expect("remove the other resource's comment");
    assert_eq!(sweep_stray_comments(db).await.expect("the last sweep"), 3);
}
// [scaffold:comments] end
