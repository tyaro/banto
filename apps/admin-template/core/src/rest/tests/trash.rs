//! Issue #1361 (docs/design/trash-design.md section 5): `/api/trash/*` as
//! THIS app mounts it ([`trash_api_router`]) - who may call what, the `denied`
//! rows, that a machine token is refused, the input checks, the wire shapes
//! and the ONE audit row of a purge. The Tauri twins are tested in
//! `src-tauri`'s `tests/trash.rs` against the same JSON; what a purge and a
//! clean-up do to attachments is in `trash_wiring_tests.rs`.
//!
//! Its own helpers only, and rows put straight into the trash under a
//! resource of its own (`widgets`): this file must compile and pass in every
//! `pnpm scaffold` preset, with or without `items` and attachments.

use super::*;
// Named here too: a preset's import pruning of `rest/mod.rs` and of
// `rest/tests.rs` must not matter.
use crate::audit::AuditLogService;
use crate::resources::AppResources;
use crate::settings::SettingsService;
use crate::trash_wiring::{TrashParts, TrashWiring, MAX_PURGE_ROWS};
use crate::users::Role;
use axum::http::StatusCode;
use banto_admin_services::trash::{put_on_sqlite, TrashEntry};
use banto_core::ListParams;
use banto_server::routes::machine_tokens::{machine_tokens_router, MachineTokens};
use serde_json::json;
use tokio::sync::broadcast;

const RESOURCES: &str = "/api/trash/resources";
const LIST: &str = "/api/trash/list";
const PURGE: &str = "/api/trash/purge";

struct Bench {
    router: Router,
    db: banto_storage::Db,
    audit: AuditLogService,
    admin: String,
    editor: String,
    viewer: String,
    /// A machine token with the `editor` role - the highest a token can have.
    machine: String,
}

async fn bench() -> Bench {
    let pool = migrate_memory().await.expect("migrate_memory");
    let users = reserved_users(&pool);
    let audit = AuditLogService::new(pool.clone());
    let settings = SettingsService::new(pool.clone());
    for (name, role) in [
        ("manager", Role::Admin),
        ("editor", Role::Editor),
        ("viewer", Role::Viewer),
    ] {
        users
            .create_user(name, "password123", name, role)
            .await
            .expect("create user");
    }
    let auth = user_auth_state(users, audit.clone());
    let mut tokens = Vec::new();
    for name in ["manager", "editor", "viewer"] {
        tokens.push(auth.login(name, "password123").await.expect("login"));
    }
    let (events, _rx) = broadcast::channel(16);
    let trash = TrashWiring::new(TrashParts {
        // [scaffold:items] begin
        items: crate::items::ItemsService::new(pool.clone()).with_trash(),
        // [scaffold:items] end
        resources: AppResources::new(&pool, &events),
        // [scaffold:attachments] begin
        attachments: banto_attachments::AttachmentsService::new(
            pool.clone(),
            std::path::PathBuf::from("unused-in-tests").join("attachments"),
        ),
        // [scaffold:attachments] end
        // [scaffold:comments] begin
        comments: crate::comment_wiring::CommentsService::new(pool.clone()),
        // [scaffold:comments] end
        audit: audit.clone(),
        events,
        origin: "rest",
    });
    let router = trash_api_router(trash, audit.clone(), auth.clone()).merge(machine_tokens_router(
        MachineTokens::new(&settings, true),
        audit.clone(),
        auth,
    ));
    let mut bench = Bench {
        router,
        db: pool,
        audit,
        admin: tokens.remove(0),
        editor: tokens.remove(0),
        viewer: tokens.remove(0),
        machine: String::new(),
    };
    let (status, issued) = bench
        .call(request(
            "POST",
            "/api/machine-tokens",
            Some(&bench.admin),
            Some(json!({ "name": "writer", "role": "editor" })),
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{issued}");
    bench.machine = issued["token"].as_str().expect("a token").to_string();
    bench
}

fn request(
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> HttpRequest<Body> {
    let mut builder = HttpRequest::builder()
        .method(method)
        .uri(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1);
    if let Some(token) = token {
        builder = builder.header("Authorization", format!("Bearer {token}"));
    }
    match body {
        Some(body) => builder
            .header("Content-Type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

impl Bench {
    async fn call(&self, request: HttpRequest<Body>) -> (StatusCode, serde_json::Value) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
        (status, body)
    }

    async fn resources(&self, token: Option<&str>) -> (StatusCode, serde_json::Value) {
        self.call(request("GET", RESOURCES, token, None)).await
    }

    async fn list(&self, token: Option<&str>) -> (StatusCode, serde_json::Value) {
        self.call(request(
            "POST",
            LIST,
            token,
            Some(json!(ListParams::default())),
        ))
        .await
    }

    async fn purge(&self, token: Option<&str>, ids: &[i64]) -> (StatusCode, serde_json::Value) {
        self.call(request(
            "POST",
            PURGE,
            token,
            Some(json!({ "trashIds": ids })),
        ))
        .await
    }

    /// Put `widgets` rows in the trash; their trash ids.
    async fn trashed(&self, ids: &[&str]) -> Vec<i64> {
        let entries: Vec<TrashEntry> = ids
            .iter()
            .map(|id| TrashEntry {
                resource_id: (*id).to_string(),
                title: format!("Gear {id}"),
                snapshot: json!({ "note": "only-in-the-copy" }),
            })
            .collect();
        let mut tx = self.db.as_sqlite().unwrap().begin().await.unwrap();
        let trash_ids = put_on_sqlite(&mut tx, "widgets", Some("eve"), &entries)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        trash_ids
    }

    /// The audit rows of `action`, oldest first.
    async fn audit_rows(&self, action: &str) -> Vec<banto_admin_services::audit::AuditLogEntry> {
        let mut rows = self
            .audit
            .list(ListParams::default())
            .await
            .expect("audit list")
            .rows;
        rows.retain(|row| row.action == action);
        rows.sort_by_key(|row| row.id);
        rows
    }

    async fn marked(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM trash WHERE purging_at IS NOT NULL")
            .fetch_one(self.db.as_sqlite().unwrap())
            .await
            .unwrap()
    }
}

/// The answer carries the header a delete reports its trash id in, so a client
/// that cannot read it knows before the first delete.
#[tokio::test]
async fn the_resources_answer_carries_the_trash_id_header_as_a_probe() {
    let b = bench().await;
    let response = b
        .router
        .clone()
        .oneshot(request("GET", RESOURCES, Some(&b.viewer), None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[crate::trash_wiring::TRASH_ID_HEADER],
        "0"
    );
}

/// Every signed-in role may ask which resources use the trash; nobody else,
/// and not a machine token. Nothing is audited.
#[tokio::test]
async fn any_role_reads_the_resources_and_a_machine_token_does_not() {
    let b = bench().await;
    for token in [&b.admin, &b.editor, &b.viewer] {
        let (status, body) = b.resources(Some(token)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let keys: Vec<&String> = body.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["resources"]);
        assert!(body["resources"]
            .as_array()
            .unwrap()
            .iter()
            .all(|name| name.is_string()));
        // The resources written by hand, then those `pnpm banto add resource`
        // added with `"trash": true` (`AppResources::trash_users`).
        let by_hand: Vec<&str> = vec![
            // [scaffold:items] begin
            "items",
            // [scaffold:items] end
        ];
        let (events, _rx) = broadcast::channel(1);
        let expected: Vec<&str> = by_hand
            .into_iter()
            .chain(
                AppResources::new(&b.db, &events)
                    .trash_users()
                    .into_iter()
                    .filter_map(|(name, uses)| uses.then_some(name)),
            )
            .collect();
        assert_eq!(body, json!({ "resources": expected }));
    }
    assert_eq!(b.resources(None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(
        b.resources(Some(&b.machine)).await.0,
        StatusCode::UNAUTHORIZED
    );
    // Without the CSRF header: refused before anything else.
    let bare = HttpRequest::builder()
        .method("GET")
        .uri(RESOURCES)
        .header("Authorization", format!("Bearer {}", b.admin))
        .body(Body::empty())
        .unwrap();
    assert_eq!(b.call(bare).await.0, StatusCode::FORBIDDEN);
    assert!(b.audit_rows("denied").await.is_empty());
    assert!(b.audit_rows("purge").await.is_empty());
}

/// An empty trash is an empty page, not an error.
#[tokio::test]
async fn an_empty_trash_lists_nothing() {
    let b = bench().await;
    let (status, body) = b.list(Some(&b.admin)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "rows": [], "totalCount": 0 }));
}

/// The list is the admin's: an editor and a viewer get 403 and a `denied`
/// row each, a machine token 401. The rows carry no copy.
#[tokio::test]
async fn only_an_admin_lists_the_trash_and_no_copy_is_in_it() {
    let b = bench().await;
    let ids = b.trashed(&["w-1", "w-2"]).await;

    for (token, name) in [(&b.editor, "editor"), (&b.viewer, "viewer")] {
        let (status, body) = b.list(Some(token)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["kind"], "forbidden");
        let denied = b.audit_rows("denied").await;
        let last = denied.last().expect("a denied row");
        assert_eq!(last.actor_username.as_deref(), Some(name));
        assert_eq!(last.resource, "trash");
        assert_eq!(last.result, "denied");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(last.detail.as_deref().unwrap()).unwrap(),
            json!({ "method": "POST", "path": LIST })
        );
    }
    assert_eq!(b.audit_rows("denied").await.len(), 2);
    assert_eq!(b.list(Some(&b.machine)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(b.list(None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(b.audit_rows("denied").await.len(), 2);

    let (status, body) = b.list(Some(&b.admin)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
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
    assert!(row["deletedAt"].as_str().unwrap().ends_with('Z'));
    assert!(row["purgeAfter"].as_str().unwrap() > row["deletedAt"].as_str().unwrap());
    let text = body.to_string();
    assert!(!text.contains("snapshot"), "{text}");
    assert!(!text.contains("only-in-the-copy"), "{text}");

    // The name is searched; the page is counted after the search.
    let (_, found) = b
        .call(request(
            "POST",
            LIST,
            Some(&b.admin),
            Some(json!({ "search": "gear w-2" })),
        ))
        .await;
    assert_eq!(found["totalCount"], 1);
    assert_eq!(found["rows"][0]["id"], ids[1]);
}

/// Purging is the admin's and not a machine token's: an editor and a viewer
/// get 403 and a `denied` row, a token 401 - and nothing is marked.
#[tokio::test]
async fn only_an_admin_purges() {
    let b = bench().await;
    let ids = b.trashed(&["w-1"]).await;
    for (token, name) in [(&b.editor, "editor"), (&b.viewer, "viewer")] {
        let (status, body) = b.purge(Some(token), &ids).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_eq!(body["kind"], "forbidden");
        let denied = b.audit_rows("denied").await;
        let last = denied.last().expect("a denied row");
        assert_eq!(last.actor_username.as_deref(), Some(name));
        assert_eq!(last.resource, "trash");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(last.detail.as_deref().unwrap()).unwrap(),
            json!({ "method": "POST", "path": PURGE })
        );
    }
    assert_eq!(
        b.purge(Some(&b.machine), &ids).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(b.purge(None, &ids).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(b.audit_rows("denied").await.len(), 2);
    assert!(b.audit_rows("purge").await.is_empty());
    assert_eq!(b.marked().await, 0);
    let (_, listed) = b.list(Some(&b.admin)).await;
    assert_eq!(listed["totalCount"], 1);
}

/// The input checks of a restore, all or nothing, one audit row for the
/// request - with record ids and counts, never a name or a copy - and none
/// for a refusal or a repeat.
#[tokio::test]
async fn a_purge_is_all_or_nothing_and_audited_once() {
    let b = bench().await;
    let ids = b.trashed(&["w-1", "w-2", "w-3"]).await;
    let refused =
        |status: StatusCode, body: &serde_json::Value, expected: StatusCode, kind: &str| {
            assert_eq!(status, expected, "{body}");
            assert_eq!(body["kind"], kind);
            assert!(!body.to_string().contains("Gear"), "{body}");
        };

    let (status, body) = b.purge(Some(&b.admin), &[]).await;
    refused(status, &body, StatusCode::BAD_REQUEST, "bad_request");
    let (status, body) = b.purge(Some(&b.admin), &[ids[0], ids[0]]).await;
    refused(status, &body, StatusCode::BAD_REQUEST, "bad_request");
    let too_many: Vec<i64> = (1..=MAX_PURGE_ROWS as i64 + 1).collect();
    let (status, body) = b.purge(Some(&b.admin), &too_many).await;
    refused(status, &body, StatusCode::BAD_REQUEST, "bad_request");
    // One id that is there, one that is not.
    let (status, body) = b.purge(Some(&b.admin), &[ids[0], 9_999]).await;
    refused(status, &body, StatusCode::NOT_FOUND, "not_found");
    assert_eq!(b.marked().await, 0);
    assert!(b.audit_rows("purge").await.is_empty());

    let (status, body) = b.purge(Some(&b.admin), &ids[..2]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "purged": 2, "attachmentsPending": 0 }));
    assert_eq!(b.marked().await, 2);
    let (_, listed) = b.list(Some(&b.admin)).await;
    assert_eq!(listed["totalCount"], 1);
    assert_eq!(listed["rows"][0]["id"], ids[2]);

    let rows = b.audit_rows("purge").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    let row = &rows[0];
    assert_eq!(row.actor_username.as_deref(), Some("manager"));
    assert_eq!(row.origin, "rest");
    assert_eq!(row.result, "ok");
    assert_eq!(row.resource, "widgets");
    assert_eq!(row.entity_id, None);
    let detail = row.detail.as_deref().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(detail).unwrap(),
        json!({ "count": 2, "ids": ["w-1", "w-2"], "attachmentsRemoved": 0 })
    );
    assert!(!detail.contains("Gear"), "{detail}");
    assert!(!detail.contains("only-in-the-copy"), "{detail}");

    // Again: the rows are being purged, so they are not in the trash.
    let (status, body) = b.purge(Some(&b.admin), &ids[..2]).await;
    refused(status, &body, StatusCode::NOT_FOUND, "not_found");
    // Listing runs the clean-up, which finds the marked rows again.
    b.list(Some(&b.admin)).await;
    assert_eq!(b.audit_rows("purge").await.len(), 1);

    // One row: the entry carries the record's id.
    let (status, body) = b.purge(Some(&b.admin), &ids[2..]).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let rows = b.audit_rows("purge").await;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].entity_id.as_deref(), Some("w-3"));
}

/// #1357: the template asks for the folded search (`with_folded_search`), so
/// the trash screen finds a name the way the lists do. The titles are
/// `Gear {id}`.
#[tokio::test]
async fn the_trash_list_folds_width_and_kana() {
    let b = bench().await;
    b.trashed(&["アブラ", "ｱﾌﾞﾗ", "Tea"]).await;
    for (body, expected) in [
        (json!({ "search": "ｇｅａｒ あぶら" }), 2),
        (
            json!({ "filters": [{ "field": "title", "op": "contains", "value": "あぶら" }] }),
            2,
        ),
        (json!({ "search": "ｔｅａ" }), 1),
    ] {
        let (status, page) = b
            .call(request("POST", LIST, Some(&b.admin), Some(body)))
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(page["totalCount"], expected, "{page}");
    }
}
