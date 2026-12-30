//! Issue #1361 (docs/design/trash-design.md section 5): the `trash_*`
//! commands, the Tauri twins of `/api/trash/*` - the same floors, the same
//! answers and the same audit row, `origin` aside (conventions §1). The REST
//! side is tested in `admin-template-core`'s `rest/tests/trash.rs` against
//! the same JSON; what a purge and a clean-up do to attachments is in that
//! crate's `trash_wiring_tests.rs`.
//!
//! Its own helpers only, and rows put straight into the trash under a
//! resource of its own (`widgets`): this file must compile and pass in every
//! `pnpm scaffold` preset.

use super::*;
// Named here too: a preset's import pruning of `lib.rs` must not matter.
use banto_core::ListParams;
use serde_json::json;

/// An `AppState` whose session is a fresh account of `role`.
async fn state_as(role: Role) -> AppState {
    let state = app_state().await;
    let user = state
        .users
        .create_user("someone", "password123", "担当", role)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
    state
}

/// Put `widgets` rows in the trash; their trash ids.
async fn trashed(state: &AppState, ids: &[&str]) -> Vec<i64> {
    let pool = state.resources.db().as_sqlite().expect("a SQLite pool");
    let now = banto_core::datetime::iso8601_utc_from_system_time(std::time::SystemTime::now());
    let mut trash_ids = Vec::new();
    for id in ids {
        let trash_id: i64 = sqlx::query_scalar(
            "INSERT INTO trash (resource, resource_id, title, snapshot, deleted_at, deleted_by) \
             VALUES ('widgets', ?, ?, ?, ?, 'eve') RETURNING id",
        )
        .bind(id)
        .bind(format!("Gear {id}"))
        .bind(json!({ "note": "only-in-the-copy" }).to_string())
        .bind(&now)
        .fetch_one(pool)
        .await
        .expect("insert into trash");
        trash_ids.push(trash_id);
    }
    trash_ids
}

/// The audit rows of `action`, oldest first.
async fn audit_rows(
    state: &AppState,
    action: &str,
) -> Vec<admin_template_core::audit::AuditLogEntry> {
    let mut rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.retain(|row| row.action == action);
    rows.sort_by_key(|row| row.id);
    rows
}

async fn marked(state: &AppState) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM trash WHERE purging_at IS NOT NULL")
        .fetch_one(state.resources.db().as_sqlite().unwrap())
        .await
        .unwrap()
}

/// Every signed-in role may ask which resources use the trash; without a
/// session nobody. The answer is made from the state's services: this
/// state's `items` (when the preset has it) is built without the trash, so
/// only the resources `pnpm banto add resource` added with `"trash": true`
/// are named (`AppResources::trash_users`; none in the template as it is).
#[tokio::test]
async fn any_role_reads_the_resources() {
    for role in [Role::Admin, Role::Editor, Role::Viewer] {
        let state = state_as(role).await;
        let added: Vec<&str> = state
            .resources
            .trash_users()
            .into_iter()
            .filter_map(|(name, uses)| uses.then_some(name))
            .collect();
        let answer = trash_resources_body(&state).await.expect("resources");
        assert_eq!(
            serde_json::to_value(&answer).unwrap(),
            json!({ "resources": added })
        );
        assert!(audit_rows(&state, "denied").await.is_empty());
    }
    let state = app_state().await;
    assert!(matches!(
        trash_resources_body(&state).await,
        Err(BantoError::Unauthorized)
    ));
}

/// The list is the admin's: an editor and a viewer are refused with a
/// `denied` row. The rows have the shape REST answers, and no copy.
#[tokio::test]
async fn only_an_admin_lists_the_trash_and_no_copy_is_in_it() {
    for role in [Role::Editor, Role::Viewer] {
        let state = state_as(role).await;
        trashed(&state, &["w-1"]).await;
        assert!(matches!(
            trash_list_body(&state, ListParams::default()).await,
            Err(BantoError::Forbidden)
        ));
        let denied = audit_rows(&state, "denied").await;
        assert_eq!(denied.len(), 1, "{denied:?}");
        assert_eq!(denied[0].actor_username.as_deref(), Some("someone"));
        assert_eq!(denied[0].resource, "trash");
        assert_eq!(denied[0].origin, "tauri");
        assert_eq!(denied[0].result, "denied");
    }

    let state = state_as(Role::Admin).await;
    let empty = trash_list_body(&state, ListParams::default())
        .await
        .expect("an empty list");
    assert_eq!(
        serde_json::to_value(&empty).unwrap(),
        json!({ "rows": [], "totalCount": 0 })
    );
    let ids = trashed(&state, &["w-1", "w-2"]).await;
    let page = trash_list_body(&state, ListParams::default())
        .await
        .expect("list");
    let body = serde_json::to_value(&page).unwrap();
    assert_eq!(body["totalCount"], 2);
    let row = &body["rows"][0];
    assert_eq!(
        *row,
        json!({
            "id": ids[0],
            "resource": "widgets",
            "resourceId": "w-1",
            "title": "Gear w-1",
            "deletedAt": row["deletedAt"],
            "deletedBy": "eve",
            "purgeAfter": row["purgeAfter"],
        })
    );
    assert!(row["purgeAfter"].as_str().unwrap() > row["deletedAt"].as_str().unwrap());
    let text = body.to_string();
    assert!(!text.contains("snapshot"), "{text}");
    assert!(!text.contains("only-in-the-copy"), "{text}");
    assert!(audit_rows(&state, "denied").await.is_empty());
}

/// Purging is the admin's: an editor and a viewer are refused with a `denied`
/// row and nothing is marked.
#[tokio::test]
async fn only_an_admin_purges() {
    for role in [Role::Editor, Role::Viewer] {
        let state = state_as(role).await;
        let ids = trashed(&state, &["w-1"]).await;
        assert!(matches!(
            trash_purge_body(&state, ids).await,
            Err(BantoError::Forbidden)
        ));
        let denied = audit_rows(&state, "denied").await;
        assert_eq!(denied.len(), 1, "{denied:?}");
        assert_eq!(denied[0].resource, "trash");
        assert_eq!(denied[0].origin, "tauri");
        assert!(audit_rows(&state, "purge").await.is_empty());
        assert_eq!(marked(&state).await, 0);
    }
    let state = app_state().await;
    let ids = trashed(&state, &["w-1"]).await;
    assert!(matches!(
        trash_purge_body(&state, ids).await,
        Err(BantoError::Unauthorized)
    ));
    assert_eq!(marked(&state).await, 0);
}

/// The same checks, the same answer and the same audit row as REST's
/// `POST /api/trash/purge`.
#[tokio::test]
async fn a_purge_is_all_or_nothing_and_audited_once() {
    let state = state_as(Role::Admin).await;
    let ids = trashed(&state, &["w-1", "w-2", "w-3"]).await;

    for bad in [vec![], vec![ids[0], ids[0]]] {
        assert!(matches!(
            trash_purge_body(&state, bad).await,
            Err(BantoError::BadRequest(_))
        ));
    }
    let too_many: Vec<i64> =
        (1..=admin_template_core::trash_wiring::MAX_PURGE_ROWS as i64 + 1).collect();
    assert!(matches!(
        trash_purge_body(&state, too_many).await,
        Err(BantoError::BadRequest(_))
    ));
    match trash_purge_body(&state, vec![ids[0], 9_999]).await {
        Err(BantoError::NotFound { resource, id }) => {
            assert_eq!(resource, "trash");
            assert_eq!(id, "9999");
        }
        other => panic!("expected NotFound, got {other:?}"),
    }
    assert_eq!(marked(&state).await, 0);
    assert!(audit_rows(&state, "purge").await.is_empty());

    let answer = trash_purge_body(&state, ids[..2].to_vec())
        .await
        .expect("purge");
    assert_eq!(
        serde_json::to_value(answer).unwrap(),
        json!({ "purged": 2, "attachmentsPending": 0 })
    );
    assert_eq!(marked(&state).await, 2);

    let rows = audit_rows(&state, "purge").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    let row = &rows[0];
    assert_eq!(row.actor_username.as_deref(), Some("someone"));
    assert_eq!(row.origin, "tauri");
    assert_eq!(row.result, "ok");
    assert_eq!(row.resource, "widgets");
    assert_eq!(row.entity_id, None);
    let detail = row.detail.as_deref().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(detail).unwrap(),
        json!({ "count": 2, "ids": ["w-1", "w-2"], "attachmentsRemoved": 0 })
    );
    assert!(!detail.contains("Gear"), "{detail}");

    // Again: not in the trash any more. Listing runs the clean-up, which
    // finds the marked rows again and writes nothing.
    assert!(matches!(
        trash_purge_body(&state, ids[..2].to_vec()).await,
        Err(BantoError::NotFound { .. })
    ));
    let page = trash_list_body(&state, ListParams::default())
        .await
        .expect("list");
    assert_eq!(page.total_count, 1);
    assert_eq!(audit_rows(&state, "purge").await.len(), 1);

    trash_purge_body(&state, ids[2..].to_vec())
        .await
        .expect("purge one");
    let rows = audit_rows(&state, "purge").await;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].entity_id.as_deref(), Some("w-3"));
}
