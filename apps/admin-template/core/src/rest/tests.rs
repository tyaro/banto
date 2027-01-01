use super::*;
use crate::db::migrate_memory;
use axum::body::Body;
use axum::http::Request as HttpRequest;
use banto_core::{BantoError, FilterOp, FilterState, Pagination, SortDirection, SortState};
// Theme C PR-C4: `rest/mod.rs` no longer needs `Identity` itself (the helpers
// that used it moved to `banto_server::routes`), so the test module imports it
// directly rather than through `use super::*`.
use banto_admin_services::system_metrics::SystemMetrics;
use banto_server::{Identity, SessionValidation};
use serde_json::json;
use std::path::PathBuf;
use tempfile::tempdir;
use tower::ServiceExt;

// [scaffold:comments] begin
// Issue #1365: `/api/comments*` as this app mounts it.
mod comments;
// [scaffold:comments] end
// [scaffold:config-drafts] begin
// Issue #938: `/api/config/*` as this app mounts it, on the real migration.
mod config_drafts;
// [scaffold:config-drafts] end
// Issue #793: a write survives its client disconnecting (real socket).
mod detach;
// Issue #1330: `/api/health` and `/api/health/ready`.
mod health;
// Issue #1312: `/api/list-views/{resource}`.
mod list_views;
// Issue #1266: `/api/message-overrides*` as this app mounts it.
mod message_overrides;
// Issue #1363: the session list, one revocation, ending an account's sessions.
mod sessions;
// Issue #1361: `/api/trash/*` as this app mounts it.
mod trash;

const CLIENT_HEADER: (&str, &str) = ("X-Banto-Client", "banto");

/// A `BackupService` for router helpers that do not exercise
/// `/api/backups/*` at all (the overwhelming majority of this module's
/// tests) - `BackupService::new` only stores its arguments, so an
/// on-disk path that is never actually written to is harmless. Tests
/// that DO exercise backups use [`router_with_role_tokens_and_backup`]
/// instead, which points at a real, writable temp directory AND (unlike
/// every other helper here) a real on-disk pool - see that function's
/// doc comment for why the pool matters too.
fn unused_backup_service(db: banto_storage::Db) -> BackupService {
    BackupService::new(
        PathBuf::from("unused-in-tests").join("admin-template.sqlite3"),
        db,
    )
}

/// An `AttachmentsService` for router helpers that never exercise
/// `/api/attachments/*` - same "never actually written to" reasoning as
/// [`unused_backup_service`]. Tests that DO exercise attachments use
/// [`router_with_role_tokens_and_attachments`] instead, which points at
/// a real, writable temp directory.
fn unused_attachments_service(db: banto_storage::Db) -> AttachmentsService {
    AttachmentsService::new(db, PathBuf::from("unused-in-tests").join("attachments"))
}

fn demo_auth() -> AuthState {
    AuthState::new(
        |u: String, p: String| {
            Box::pin(async move {
                if u == "admin" && p == "admin" {
                    Some(Identity {
                        id: "admin".to_string(),
                        name: "管理者".to_string(),
                        role: "admin".to_string(),
                        account_id: None,
                    })
                } else {
                    None
                }
            })
        },
        SessionValidation::DisabledNoRevocation,
    )
}

/// A `UsersService` wired like the app's (ADR-0034 §4): the grants' fixed ids
/// are reserved as account names, on top of the built-in `admin`.
fn reserved_users(db: &banto_storage::Db) -> UsersService {
    UsersService::new(db.clone()).with_reserved_usernames(crate::startup::reserved_usernames(
        &SettingsService::new(db.clone()),
    ))
}

/// Router + one bearer token per role (admin/editor/viewer), for the
/// RBAC tests below (spec M10). Unlike [`demo_auth_with_roles`] (whose
/// login verifier is independent of any `UsersService`), the three
/// accounts here are REAL rows in the same `UsersService`/pool the
/// router's `/api/users/*` routes operate on - required so
/// `users_delete`'s `acting_user` lookup (by the token's username) can
/// actually resolve the admin account performing the delete in
/// `admin_can_create_list_update_reset_password_and_delete_users`
/// below.
async fn router_with_role_tokens() -> (Router, String, String, String) {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, _rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);

    users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create editor");
    users
        .create_user("viewer", "password123", "閲覧者", Role::Viewer)
        .await
        .expect("create viewer");

    let verify_users = users.clone();
    let auth = AuthState::new(
        move |u: String, p: String| {
            let users = verify_users.clone();
            Box::pin(async move {
                match users.verify(&u, &p).await {
                    Ok(Some(identity)) => Some(Identity {
                        id: identity.username,
                        name: identity.display_name,
                        role: identity.role.to_string(),
                        account_id: identity.account_uid,
                    }),
                    _ => None,
                }
            })
        },
        SessionValidation::DisabledNoRevocation,
    );

    let admin_token = auth
        .login("manager", "password123")
        .await
        .expect("admin login");
    let editor_token = auth
        .login("editor", "password123")
        .await
        .expect("editor login");
    let viewer_token = auth
        .login("viewer", "password123")
        .await
        .expect("viewer login");
    let services = Services {
        items,
        users,
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    (
        api_router(services, auth, tx),
        admin_token,
        editor_token,
        viewer_token,
    )
}

async fn router_with_token() -> (Router, String) {
    router_with_token_over(migrate_memory().await.expect("migrate_memory")).await
}

/// [`router_with_token`] over a pool the caller keeps a handle to.
async fn router_with_token_over(pool: banto_storage::Db) -> (Router, String) {
    let (tx, _rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);
    let auth = demo_auth();
    let token = auth
        .login("admin", "admin")
        .await
        .expect("login should succeed");
    let services = Services {
        items,
        users,
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    (api_router(services, auth, tx), token)
}

async fn body_json(response: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}
// [scaffold:items] begin
//
// D1-d (display-preset-plan.md, Issue #190 prep): every items-only REST
// test in this file (CRUD/list/RBAC/CSV-import), grouped into one
// contiguous region so a future `display` remover can delete it with a
// single `cutRegion` on these markers instead of many separate `drop`
// calls. Shared router helpers (`router_with_*`, `unused_*_service`,
// `demo_auth`, `body_json`, and the small HTTP-request builders) stay
// OUTSIDE this block - other resources' tests still need them. Tests
// that exercise items only incidentally to verify a cross-cutting
// concern (CSRF via `/api/auth/check`, the M14 audit-log coverage suite's
// (a)/(b)/(c) steps, the M11/Issue #189 public-viewer suite's items-read
// check) are classified by what they test, not by which route they call,
// and are intentionally left where they were.

#[tokio::test]
async fn machine_tokens_scope_audit_expiry_and_revocation() {
    use banto_server::routes::machine_tokens::{machine_tokens_router, MachineTokens};
    let db = migrate_memory().await.unwrap();
    let settings = SettingsService::new(db.clone());
    let audit = AuditLogService::new(db.clone());
    let auth = demo_auth();
    let admin = auth.login("admin", "admin").await.unwrap();
    let user = auth.issue_token(Identity {
        id: "eve".into(),
        name: "Eve".into(),
        role: "editor".into(),
        account_id: None,
    });
    let tokens = MachineTokens::new(&settings, true);
    let router =
        machine_tokens_router(tokens.clone(), audit.clone(), auth.clone()).merge(items_router(
            ItemsService::new(db.clone()),
            tokens.clone(),
            audit.clone(),
            auth,
            unused_attachments_service(db.clone()),
        ));
    let manage = "/api/machine-tokens";
    let input = json!({"name":"reader","role":"viewer"});
    for request in [
        get_auth(manage, &user),
        post_json_auth(manage, &user, input.clone()),
        delete_auth("/api/machine-tokens/test", &user),
    ] {
        assert_eq!(
            router.clone().oneshot(request).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
    }
    let response = router
        .clone()
        .oneshot(post_json_auth(manage, &admin, input.clone()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let issued = body_json(response).await;
    let read = issued["token"].as_str().unwrap();
    assert!(issued["info"]["lastUsedAt"].is_null());
    let id = issued["info"]["id"].as_str().unwrap();
    assert!(MachineTokens::new(&settings, false)
        .authenticate(read)
        .await
        .is_err());
    assert_eq!(
        ui_call(&router, post_json_auth(manage, &admin, input))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let (_, issued) = ui_call(
        &router,
        post_json_auth(manage, &admin, json!({"name":"writer","role":"editor"})),
    )
    .await;
    let write = issued["token"].as_str().unwrap();
    let item = json!({"name":"Alpha","price":10,"stock":1});
    assert_eq!(
        ui_call(&router, post_json_auth("/api/items", read, item.clone()))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (status, created) = ui_call(&router, post_json_auth("/api/items", write, item)).await;
    assert_eq!(status, StatusCode::OK);
    let path = format!("/api/items/{}", created["id"]);
    assert_eq!(
        ui_call(&router, get_auth(&path, read)).await.0,
        StatusCode::OK
    );
    for request in [
        get_auth(manage, write),
        post_json_auth("/api/items/import", write, json!([])),
        post_json_auth("/api/items/bulk-delete", write, json!({})),
        post_json_auth("/api/items/bulk-update", write, json!({})),
    ] {
        assert_eq!(
            router.clone().oneshot(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let (_, list) = ui_call(&router, get_auth(manage, &admin)).await;
    assert!(list["tokens"][0]["lastUsedAt"].is_number());
    assert!(!list.to_string().contains(read));
    assert!(!list.to_string().contains("verifier"));
    let pool = db.as_sqlite().unwrap();
    let hash: String =
        sqlx::query_scalar("SELECT verifier FROM machine_tokens WHERE name='reader'")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_ne!(hash, read);
    assert_eq!(
        router
            .clone()
            .oneshot(delete_auth(&format!("{manage}/{id}"), &admin))
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        ui_call(&router, get_auth(&path, read)).await.0,
        StatusCode::UNAUTHORIZED
    );
    sqlx::query("UPDATE machine_tokens SET expires_at=1 WHERE name='writer'")
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(
        ui_call(&router, get_auth(&path, write)).await.0,
        StatusCode::UNAUTHORIZED
    );
    let rows = audit.list(ListParams::default()).await.unwrap().rows;
    for (name, action) in [("reader", "denied"), ("writer", "create")] {
        assert!(rows
            .iter()
            .any(|e| e.actor_kind.as_deref() == Some("machine")
                && e.actor_username.as_deref() == Some(name)
                && e.action == action
                && e.resource == "items"
                && e.actor_id.is_none()
                && e.actor_uid.is_none()));
    }
    assert_eq!(
        rows.iter()
            .filter(|r| r.resource == "machine_tokens" && r.action == "denied")
            .count(),
        3
    );
    let encoded = serde_json::to_string(&rows).unwrap();
    for value in [read, write, &hash] {
        assert!(!encoded.contains(value));
    }
}

#[tokio::test]
async fn items_list_supports_sort_filter_and_pagination() {
    let (router, token) = router_with_token().await;

    // Seed a few rows through the same router (create is guarded too).
    for (name, price, stock) in [("Alpha", 90, 1), ("Beta", 200, 2), ("Gamma", 300, 3)] {
        let response = router
            .clone()
            .oneshot(
                HttpRequest::post("/api/items")
                    .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                    .header("Authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({ "name": name, "price": price, "stock": stock }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    let params = ListParams {
        sort: vec![SortState {
            field: "price".to_string(),
            direction: SortDirection::Asc,
        }],
        filters: vec![FilterState {
            field: "price".to_string(),
            op: FilterOp::Gte,
            value: json!(0),
        }],
        pagination: Some(Pagination {
            offset: 0,
            limit: 1,
        }),
        search: None,
    };
    let response = router
        .oneshot(
            HttpRequest::post("/api/items/list")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&params).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json = body_json(response).await;
    assert_eq!(json["rows"][0]["name"], "Alpha");
    assert_eq!(json["rows"][0]["price"], 90);
    assert_eq!(json["totalCount"], 3);
}

/// Issue #1324: a cap set on the service reaches the REST list as a 400.
#[tokio::test]
async fn items_list_over_the_row_cap_is_bad_request() {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, _rx) = broadcast::channel(16);
    let auth = demo_auth();
    let token = auth.login("admin", "admin").await.expect("login");
    let items = ItemsService::new(pool.clone()).with_max_rows(100);
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);
    let services = Services {
        items,
        users,
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    let router = api_router(services, auth, tx);

    for body in [
        json!({}),
        json!({"pagination": {"offset": 0, "limit": 101}}),
    ] {
        let response = router
            .clone()
            .oneshot(post_json_auth("/api/items/list", &token, body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let json = body_json(response).await;
        assert_eq!(json["kind"], "bad_request");
        let message = json["message"].as_str().expect("message");
        assert!(message.contains("limit <= 100"), "{message}");
    }
}

/// #1357: the folded search goes through the REST list.
#[tokio::test]
async fn items_list_finds_a_name_by_half_width_kana() {
    let (router, token) = router_with_token().await;
    for name in ["アブラ缶", "Tea"] {
        let response = router
            .clone()
            .oneshot(post_json_auth(
                "/api/items",
                &token,
                json!({"name": name, "price": 1, "stock": 1}),
            ))
            .await
            .unwrap();
        assert!(response.status().is_success(), "{}", response.status());
    }
    for body in [
        json!({"search": "ｱﾌﾞﾗ"}),
        json!({"filters": [{"field": "name", "op": "starts_with", "value": "あぶら"}]}),
    ] {
        let response = router
            .clone()
            .oneshot(post_json_auth("/api/items/list", &token, body))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let json = body_json(response).await;
        assert_eq!(json["totalCount"], 1, "{json}");
        assert_eq!(json["rows"][0]["name"], "アブラ缶");
    }
}

#[tokio::test]
async fn items_get_missing_id_returns_404_not_found_shape() {
    let (router, token) = router_with_token().await;
    let response = router
        .oneshot(
            HttpRequest::get("/api/items/999")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let json = body_json(response).await;
    assert_eq!(json["kind"], "not_found");
    assert_eq!(json["resource"], "items");
    assert_eq!(json["id"], "999");
}

#[tokio::test]
async fn items_create_validation_failure_is_422_with_field_errors() {
    let (router, token) = router_with_token().await;
    let response = router
        .oneshot(
            HttpRequest::post("/api/items")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "name": "", "price": 1, "stock": 1 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json = body_json(response).await;
    assert_eq!(json["kind"], "validation");
    assert_eq!(json["field_errors"][0]["field"], "name");
}

#[tokio::test]
async fn items_update_and_delete_round_trip() {
    let (router, token) = router_with_token().await;
    let create_response = router
        .clone()
        .oneshot(
            HttpRequest::post("/api/items")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "name": "Before", "price": 10, "stock": 1 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let created = body_json(create_response).await;
    let id = created["id"].as_i64().unwrap();

    let update_response = router
        .clone()
        .oneshot(
            HttpRequest::put(format!("/api/items/{id}"))
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "name": "After", "price": 20, "stock": 2 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::OK);
    let updated = body_json(update_response).await;
    assert_eq!(updated["name"], "After");

    let delete_response = router
        .oneshot(
            HttpRequest::delete(format!("/api/items/{id}"))
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(delete_response.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn items_routes_are_guarded_without_token() {
    let (router, _token) = router_with_token().await;
    let response = router
        .oneshot(
            HttpRequest::post("/api/items/list")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("content-type", "application/json")
                .body(Body::from(json!(ListParams::default()).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let json = body_json(response).await;
    assert_eq!(json["kind"], "unauthorized");
}

#[tokio::test]
async fn update_via_rest_is_observable_on_the_event_channel() {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, mut rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);
    let auth = demo_auth();
    let token = auth.login("admin", "admin").await.unwrap();
    let services = Services {
        items,
        users,
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    let router = api_router(services, auth, tx);

    let create_response = router
        .clone()
        .oneshot(
            HttpRequest::post("/api/items")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "name": "Before", "price": 10, "stock": 1 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let created = body_json(create_response).await;
    rx.try_recv().expect("create should emit an event");
    let id = created["id"].as_i64().unwrap();

    router
        .oneshot(
            HttpRequest::put(format!("/api/items/{id}"))
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "name": "After", "price": 20, "stock": 2 }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    let event = rx.try_recv().expect("update should emit an event");
    assert!(matches!(event, ServerEvent::ResourceChanged { resource } if resource == "items"));
}

#[tokio::test]
async fn viewer_can_list_and_get_items() {
    let (router, _admin, _editor, viewer) = router_with_role_tokens().await;

    let list_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items/list",
            &viewer,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    assert_eq!(list_response.status(), StatusCode::OK);

    let get_response = router
        .oneshot(get_auth("/api/items/999", &viewer))
        .await
        .unwrap();
    // Not the point of this test (no such item), but it proves the
    // request got PAST the role guard and into the handler.
    assert_eq!(get_response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn viewer_cannot_create_items_forbidden_with_forbidden_kind() {
    let (router, _admin, _editor, viewer) = router_with_role_tokens().await;

    let response = router
        .oneshot(post_json_auth(
            "/api/items",
            &viewer,
            json!({ "name": "Nope", "price": 1, "stock": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let json = body_json(response).await;
    assert_eq!(json["kind"], "forbidden");
}

#[tokio::test]
async fn viewer_cannot_update_or_delete_items() {
    let (router, admin, _editor, viewer) = router_with_role_tokens().await;

    // Seed one item as admin so there is something to try updating.
    let create_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items",
            &admin,
            json!({ "name": "Seed", "price": 10, "stock": 1 }),
        ))
        .await
        .unwrap();
    let id = body_json(create_response).await["id"].as_i64().unwrap();

    let update_response = router
        .clone()
        .oneshot(put_json(
            &format!("/api/items/{id}"),
            &viewer,
            json!({ "name": "Changed", "price": 20, "stock": 2 }),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::FORBIDDEN);

    let delete_response = router
        .oneshot(delete_auth(&format!("/api/items/{id}"), &viewer))
        .await
        .unwrap();
    assert_eq!(delete_response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn editor_can_create_update_and_delete_items() {
    let (router, _admin, editor, _viewer) = router_with_role_tokens().await;

    let create_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items",
            &editor,
            json!({ "name": "Editable", "price": 10, "stock": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(create_response.status(), StatusCode::OK);
    let id = body_json(create_response).await["id"].as_i64().unwrap();

    let update_response = router
        .clone()
        .oneshot(put_json(
            &format!("/api/items/{id}"),
            &editor,
            json!({ "name": "Edited", "price": 20, "stock": 2 }),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::OK);

    let delete_response = router
        .oneshot(delete_auth(&format!("/api/items/{id}"), &editor))
        .await
        .unwrap();
    assert_eq!(delete_response.status(), StatusCode::NO_CONTENT);
}

// --- M15: CSV import -----------------------------------------------------

/// `editor` can import: a mixed create+update batch succeeds, and
/// exactly ONE `action: "import"` audit entry is recorded (spec M15:
/// "件数サマリ付き1件記録"), with a `{created,updated}` summary detail
/// and no `entityId` (the entry represents the whole batch, not one
/// row).
#[tokio::test]
async fn editor_can_import_items_and_it_is_recorded_as_one_audit_entry() {
    let (router, _audit, admin, editor, _viewer) = router_with_role_tokens_and_audit().await;

    let create_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items",
            &admin,
            json!({ "name": "Existing", "price": 10, "stock": 1 }),
        ))
        .await
        .unwrap();
    let existing_id = body_json(create_response).await["id"].as_i64().unwrap();

    let import_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items/import",
            &editor,
            json!([
                { "id": existing_id, "name": "Updated", "price": 20, "stock": 2 },
                { "id": null, "name": "Brand New", "price": 30, "stock": 3 }
            ]),
        ))
        .await
        .unwrap();
    assert_eq!(import_response.status(), StatusCode::OK);
    let body = body_json(import_response).await;
    assert_eq!(body["created"], 1);
    assert_eq!(body["updated"], 1);
    assert_eq!(body["errors"], json!([]));

    let list_response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(list_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    let import_entries: Vec<_> = rows.iter().filter(|r| r["action"] == "import").collect();
    assert_eq!(
        import_entries.len(),
        1,
        "expected exactly one import entry, got {rows:?}"
    );
    let entry = import_entries[0];
    assert_eq!(entry["actorUsername"], "editor");
    assert_eq!(entry["resource"], "items");
    assert_eq!(entry["entityId"], serde_json::Value::Null);
    assert_eq!(entry["origin"], "rest");
    assert_eq!(entry["result"], "ok");
    let detail: serde_json::Value =
        serde_json::from_str(entry["detail"].as_str().expect("detail should be set")).unwrap();
    assert_eq!(detail, json!({ "created": 1, "updated": 1 }));
}

/// `viewer` cannot import (spec M15: editor+ only, same `RoleGuard` as
/// the other `items` write routes).
#[tokio::test]
async fn viewer_cannot_import_items_forbidden_with_forbidden_kind() {
    let (router, _audit, _admin, _editor, viewer) = router_with_role_tokens_and_audit().await;

    let response = router
        .oneshot(post_json_auth(
            "/api/items/import",
            &viewer,
            json!([{ "id": null, "name": "Nope", "price": 1, "stock": 1 }]),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let json = body_json(response).await;
    assert_eq!(json["kind"], "forbidden");
}

/// A max-import-sized payload (`MAX_IMPORT_ROWS * 3` rows, each a valid
/// 40-char name -> ~2.6MB, comfortably past axum's 2MB `DefaultBodyLimit`
/// default but under `items_write_router`'s raised 10MiB cap) must reach
/// `ItemsService::import`'s row-count check and come back as the intended
/// `422` row-count `Validation` error, NOT axum's transport-level `413`
/// (spec M-review 2026-08 M-14). Without the router's raised `DefaultBodyLimit`
/// this body is rejected before the handler runs. Transport-layer twin of the
/// attachments `413` boundary test; a genuine regression guard (413 before the
/// fix, 422 after). The row-count check is `import`'s FIRST step, so the
/// oversized-COUNT body never runs per-row validation or any DB work.
#[tokio::test]
async fn oversized_import_payload_reaches_the_row_count_check_not_413() {
    let (router, _admin, editor, _viewer) = router_with_role_tokens().await;

    let row_count = crate::items::MAX_IMPORT_ROWS * 3;
    let name = "a".repeat(40); // valid (<=40 chars); only the COUNT is over-limit
    let rows: Vec<serde_json::Value> = (0..row_count)
        .map(|_| json!({ "id": null, "name": name.as_str(), "price": 99999, "stock": 1 }))
        .collect();

    let response = router
        .oneshot(post_json_auth(
            "/api/items/import",
            &editor,
            serde_json::Value::Array(rows),
        ))
        .await
        .unwrap();

    assert_ne!(
        response.status(),
        StatusCode::PAYLOAD_TOO_LARGE,
        "import payload was rejected by the transport body cap before reaching the service"
    );
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json = body_json(response).await;
    assert_eq!(json["kind"], "validation");
    assert_eq!(json["field_errors"][0]["field"], "rows");
}

/// Issue #793 S2 (review of #843): the raised body cap belongs to
/// `/api/items/import` alone. A route that accepts a body over 2 MiB is
/// streamed that body after its guards have passed and so has to decide the
/// role again once it is in; the other write routes of this router do not,
/// which is only sound while they cannot be sent such a body. Before the fix
/// the cap was on the whole router and this body reached the handler (422).
#[tokio::test]
async fn only_the_import_route_accepts_a_body_over_the_default_limit() {
    let (router, _admin, editor, _viewer) = router_with_role_tokens().await;
    let ids: Vec<i64> = (0..400_000).collect(); // ~2.7 MB of JSON

    let response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items/bulk-delete",
            &editor,
            json!({ "ids": ids }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let response = router
        .oneshot(post_json_auth(
            "/api/items",
            &editor,
            json!({ "name": "x", "price": 1, "stock": 1, "padding": ids }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

/// Issue #793 S2 (review of #843; the import twin of
/// `a_restore_upload_is_refused_when_its_admin_is_deleted_while_the_upload_is_open`):
/// `/api/items/import` accepts a body over 2 MiB, which reaches the handler
/// as a stream after the guards have passed. An editor demoted to `viewer`
/// while its import is open does not get the rows written by finishing the
/// body - the handler decides again once the rows are in. A role change ends
/// the account's sessions (Issue #204), so the refusal is `401`. Before the
/// fix the rows were imported (200).
#[tokio::test]
async fn an_import_is_refused_when_its_editor_is_demoted_while_the_body_is_open() {
    let (router, _audit, admin, editor, _viewer) = router_with_role_tokens_and_audit().await;
    let held_import = |name: &str| {
        let head = format!(r#"[{{"id":null,"name":"{name}","price":1,"stock":1}}"#);
        let (mut request, waiting, release) = held_upload(
            "/api/items/import",
            &editor,
            head.into_bytes(),
            b"]".to_vec(),
        );
        request.headers_mut().insert(
            "content-type",
            axum::http::HeaderValue::from_static("application/json"),
        );
        (request, waiting, release)
    };

    // Control first: a held import by the (still) editor is written, and
    // audited to the editor.
    let (request, waiting, release) = held_import("first");
    let import = tokio::spawn(router.clone().oneshot(request));
    waiting.await.expect("the handler is reading the body");
    release.send(()).unwrap();
    let response = import.await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_json(response).await["created"], 1);

    // The editor opens another import: the guards pass, the handler waits.
    let (request, waiting, release) = held_import("second");
    let import = tokio::spawn(router.clone().oneshot(request));
    waiting.await.expect("the handler is reading the body");

    // Meanwhile an admin demotes the account.
    let users = body_json(
        router
            .clone()
            .oneshot(get_auth("/api/users", &admin))
            .await
            .unwrap(),
    )
    .await;
    let editor_id = users
        .as_array()
        .unwrap()
        .iter()
        .find(|user| user["username"] == "editor")
        .expect("the editor account")["id"]
        .as_i64()
        .unwrap();
    let demoted = router
        .clone()
        .oneshot(put_json(
            &format!("/api/users/{editor_id}"),
            &admin,
            json!({ "displayName": "編集者", "role": "viewer" }),
        ))
        .await
        .unwrap();
    assert_eq!(demoted.status(), StatusCode::OK);

    // The body finishes: refused, and only the first row is there.
    release.send(()).unwrap();
    let response = import.await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let listed = body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                "/api/items/list",
                &admin,
                json!(ListParams::default()),
            ))
            .await
            .unwrap(),
    )
    .await;
    let names: Vec<_> = listed["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["first"], "{listed}");
    let rows = audit_rows_via_rest(&router, &admin).await;
    let imports: Vec<_> = rows.iter().filter(|r| r["action"] == "import").collect();
    assert_eq!(
        imports.len(),
        1,
        "only the written import is audited: {rows:?}"
    );
    assert_eq!(imports[0]["actorUsername"], "editor");
    assert_eq!(imports[0]["actorRole"], "editor");
}

/// Issue #793 S2 (review of #843): the second decision of
/// `/api/items/import` also sees a session that simply ended. An editor that
/// logs out (from another tab) while its import is open gets `401` when the
/// body finishes: nothing is written, and nothing is audited as an import.
#[tokio::test]
async fn an_import_is_refused_when_its_session_is_logged_out_while_the_body_is_open() {
    let (router, _audit, admin, editor, _viewer) = router_with_role_tokens_and_audit().await;
    let (mut request, waiting, release) = held_upload(
        "/api/items/import",
        &editor,
        br#"[{"id":null,"name":"held","price":1,"stock":1}"#.to_vec(),
        b"]".to_vec(),
    );
    request.headers_mut().insert(
        "content-type",
        axum::http::HeaderValue::from_static("application/json"),
    );
    let import = tokio::spawn(router.clone().oneshot(request));
    waiting.await.expect("the handler is reading the body");

    let logout = router
        .clone()
        .oneshot(post_json_auth("/api/auth/logout", &editor, json!({})))
        .await
        .unwrap();
    assert!(logout.status().is_success(), "{}", logout.status());

    release.send(()).unwrap();
    let response = import.await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let rows = audit_rows_via_rest(&router, &admin).await;
    assert!(
        rows.iter().all(|r| r["action"] != "import"),
        "nothing was imported, so nothing is audited as an import: {rows:?}"
    );
}

/// A batch with a per-row validation error is rolled back entirely - the
/// valid row in the same batch must NOT land in the DB either - and is
/// recorded as a single `result: "failed"` audit entry summarizing the
/// error count (spec M15).
#[tokio::test]
async fn items_import_validation_error_rolls_back_and_is_recorded_as_failed() {
    let (router, _audit, admin, editor, _viewer) = router_with_role_tokens_and_audit().await;

    let import_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items/import",
            &editor,
            json!([
                { "id": null, "name": "Valid", "price": 10, "stock": 1 },
                { "id": null, "name": "", "price": 1, "stock": 1 }
            ]),
        ))
        .await
        .unwrap();
    assert_eq!(import_response.status(), StatusCode::OK);
    let body = body_json(import_response).await;
    assert_eq!(body["created"], 0);
    assert_eq!(body["updated"], 0);
    assert_eq!(body["errors"][0]["row"], 1);

    // Nothing from the batch was committed, including the otherwise
    // valid first row (spec M15: all-or-nothing).
    let list_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    assert_eq!(body_json(list_response).await["totalCount"], 0);

    let audit_response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(audit_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    let entry = rows
        .iter()
        .find(|r| r["action"] == "import")
        .unwrap_or_else(|| panic!("expected an import entry, got {rows:?}"));
    assert_eq!(entry["result"], "failed");
    assert_eq!(entry["actorUsername"], "editor");
    let detail: serde_json::Value =
        serde_json::from_str(entry["detail"].as_str().expect("detail should be set")).unwrap();
    assert_eq!(detail, json!({ "errorCount": 1 }));
}

fn put_json_auth(path: &str, token: &str, body: serde_json::Value) -> HttpRequest<Body> {
    HttpRequest::put(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

/// Issue #597: an `items` update records `detail.changes` (changed fields
/// only, no `updatedAt`), built by the same `item_update_detail` the Tauri
/// command calls (conventions section 1).
#[tokio::test]
async fn items_update_records_a_field_diff_in_the_audit_log() {
    let (router, _dir, admin, editor, _viewer) = router_with_role_tokens_and_backup().await;
    let created = body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                "/api/items",
                &editor,
                json!({ "name": "Before", "price": 10, "stock": 1 }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let id = created["id"].as_i64().unwrap();
    let response = router
        .clone()
        .oneshot(put_json_auth(
            &format!("/api/items/{id}"),
            &editor,
            json!({ "name": "Before", "price": 20, "stock": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let rows = body_json(
        router
            .oneshot(post_json_auth(
                "/api/audit-log/list",
                &admin,
                json!(ListParams::default()),
            ))
            .await
            .unwrap(),
    )
    .await["rows"]
        .clone();
    let entry = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["action"] == "update" && r["resource"] == "items")
        .expect("an update entry");
    let detail: serde_json::Value =
        serde_json::from_str(entry["detail"].as_str().unwrap()).unwrap();
    assert_eq!(detail["name"], "Before");
    assert_eq!(
        detail["changes"],
        json!([{ "field": "price", "before": 10, "after": 20 }])
    );
}

/// Issue #638: the optimistic lock over REST. A stale `version` on PUT and on
/// `DELETE ?version=` answers `409 { kind: "conflict", current }`, changes
/// nothing and leaves no audit row (a failed write is never recorded, same
/// as a validation or not-found failure); the matching version applies and
/// its audit diff leaves `version` out.
#[tokio::test]
async fn items_optimistic_lock_over_rest() {
    let (router, _dir, admin, editor, _viewer) = router_with_role_tokens_and_backup().await;
    let created = body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                "/api/items",
                &editor,
                json!({ "name": "Locked", "price": 10, "stock": 1, "version": 99 }),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(created["version"], 1);
    let id = created["id"].as_i64().unwrap();

    let ok = router
        .clone()
        .oneshot(put_json_auth(
            &format!("/api/items/{id}"),
            &editor,
            json!({ "name": "Locked", "price": 20, "stock": 1, "version": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    assert_eq!(body_json(ok).await["version"], 2);

    let stale = router
        .clone()
        .oneshot(put_json_auth(
            &format!("/api/items/{id}"),
            &editor,
            json!({ "name": "Mine", "price": 30, "stock": 1, "version": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    let body = body_json(stale).await;
    assert_eq!(body["kind"], "conflict");
    assert_eq!(body["current"]["price"], 20);
    assert_eq!(body["current"]["version"], 2);

    let stale_delete = router
        .clone()
        .oneshot(delete_auth(&format!("/api/items/{id}?version=1"), &editor))
        .await
        .unwrap();
    assert_eq!(stale_delete.status(), StatusCode::CONFLICT);
    assert_eq!(body_json(stale_delete).await["current"]["version"], 2);

    let malformed = router
        .clone()
        .oneshot(delete_auth(
            &format!("/api/items/{id}?version=abc"),
            &editor,
        ))
        .await
        .unwrap();
    assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(malformed).await["kind"], "bad_request");

    let deleted = router
        .clone()
        .oneshot(delete_auth(&format!("/api/items/{id}?version=2"), &editor))
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);

    let rows = body_json(
        router
            .oneshot(post_json_auth(
                "/api/audit-log/list",
                &admin,
                json!(ListParams::default()),
            ))
            .await
            .unwrap(),
    )
    .await["rows"]
        .as_array()
        .unwrap()
        .clone();
    let entity_id = id.to_string();
    let mine: Vec<_> = rows
        .iter()
        .filter(|r| r["resource"] == "items" && r["entityId"] == entity_id)
        .collect();
    let actions: Vec<_> = mine.iter().map(|r| r["action"].as_str().unwrap()).collect();
    assert_eq!(
        actions.len(),
        3,
        "create + update + delete only: {actions:?}"
    );
    for action in ["create", "update", "delete"] {
        assert!(actions.contains(&action), "{actions:?}");
    }
    let update = mine.iter().find(|r| r["action"] == "update").unwrap();
    let detail: serde_json::Value =
        serde_json::from_str(update["detail"].as_str().unwrap()).unwrap();
    assert_eq!(
        detail["changes"],
        json!([{ "field": "price", "before": 10, "after": 20 }])
    );
}

/// Issue #651: the optimistic lock over REST for users. A stale `version` on
/// PUT and on `DELETE ?version=` answers `409 { kind: "conflict", current }`
/// (`current` has no secret), changes nothing and leaves no audit row; a
/// malformed `?version=` is a 400; the matching version applies; no version
/// keeps the old overwrite.
#[tokio::test]
async fn users_optimistic_lock_over_rest() {
    let (router, admin, _editor, _viewer) = router_with_role_tokens().await;
    let created = body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                "/api/users",
                &admin,
                json!({
                    "username": "lockedperson",
                    "password": "password123",
                    "displayName": "Locked",
                    "role": "editor"
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let id = created["id"].as_i64().unwrap();

    let list = body_json(
        router
            .clone()
            .oneshot(get_auth("/api/users", &admin))
            .await
            .unwrap(),
    )
    .await;
    let row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["id"] == id)
        .unwrap();
    assert_eq!(row["version"], 1);

    let ok = router
        .clone()
        .oneshot(put_json(
            &format!("/api/users/{id}"),
            &admin,
            json!({ "displayName": "First", "role": "editor", "version": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    assert_eq!(body_json(ok).await["version"], 2);

    let stale = router
        .clone()
        .oneshot(put_json(
            &format!("/api/users/{id}"),
            &admin,
            json!({ "displayName": "Mine", "role": "viewer", "version": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    let body = body_json(stale).await;
    assert_eq!(body["kind"], "conflict");
    assert_eq!(body["current"]["displayName"], "First");
    assert_eq!(body["current"]["version"], 2);
    assert!(body["current"].get("authEpoch").is_none());

    let stale_delete = router
        .clone()
        .oneshot(delete_auth(&format!("/api/users/{id}?version=1"), &admin))
        .await
        .unwrap();
    assert_eq!(stale_delete.status(), StatusCode::CONFLICT);
    assert_eq!(body_json(stale_delete).await["current"]["version"], 2);

    let malformed = router
        .clone()
        .oneshot(delete_auth(&format!("/api/users/{id}?version=abc"), &admin))
        .await
        .unwrap();
    assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(malformed).await["kind"], "bad_request");

    // No version: overwrite as before.
    let forced = router
        .clone()
        .oneshot(put_json(
            &format!("/api/users/{id}"),
            &admin,
            json!({ "displayName": "Forced", "role": "editor" }),
        ))
        .await
        .unwrap();
    assert_eq!(forced.status(), StatusCode::OK);
    assert_eq!(body_json(forced).await["version"], 3);

    let deleted = router
        .clone()
        .oneshot(delete_auth(&format!("/api/users/{id}?version=3"), &admin))
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);

    let rows = body_json(
        router
            .oneshot(post_json_auth(
                "/api/audit-log/list",
                &admin,
                json!(ListParams::default()),
            ))
            .await
            .unwrap(),
    )
    .await["rows"]
        .as_array()
        .unwrap()
        .clone();
    let entity_id = id.to_string();
    let actions: Vec<_> = rows
        .iter()
        .filter(|r| r["resource"] == "users" && r["entityId"] == entity_id)
        .map(|r| r["action"].as_str().unwrap())
        .collect();
    assert_eq!(
        actions.len(),
        4,
        "create + 2 updates + delete only: {actions:?}"
    );
}

#[tokio::test]
async fn items_create_and_delete_record_values_via_rest() {
    let (router, _dir, admin, editor, _viewer) = router_with_role_tokens_and_backup().await;
    let created = body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                "/api/items",
                &editor,
                json!({ "name": "Recorded", "price": 12, "stock": 3 }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let id = created["id"].as_i64().unwrap();
    let response = router
        .clone()
        .oneshot(delete_auth(&format!("/api/items/{id}"), &editor))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let rows = body_json(
        router
            .oneshot(post_json_auth(
                "/api/audit-log/list",
                &admin,
                json!(ListParams::default()),
            ))
            .await
            .unwrap(),
    )
    .await["rows"]
        .as_array()
        .unwrap()
        .clone();
    let entity_id = id.to_string();
    for (action, before, after) in [
        ("create", json!(null), json!(12)),
        ("delete", json!(12), json!(null)),
    ] {
        let entry = rows
            .iter()
            .find(|r| {
                r["action"] == action && r["resource"] == "items" && r["entityId"] == entity_id
            })
            .unwrap();
        let detail: serde_json::Value =
            serde_json::from_str(entry["detail"].as_str().unwrap()).unwrap();
        assert_eq!(detail["name"], "Recorded");
        assert!(detail["changes"].as_array().unwrap().contains(&json!({
            "field": "price", "before": before, "after": after
        })));
    }
}

// --- Issue #713: POST /api/items/bulk-delete ---------------------------------

async fn create_item_via_rest(router: &Router, token: &str, name: &str) -> i64 {
    let created = body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                "/api/items",
                token,
                json!({ "name": name, "price": 1, "stock": 1 }),
            ))
            .await
            .unwrap(),
    )
    .await;
    created["id"].as_i64().unwrap()
}

async fn items_total_via_rest(router: &Router, token: &str) -> u64 {
    body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                "/api/items/list",
                token,
                json!(ListParams::default()),
            ))
            .await
            .unwrap(),
    )
    .await["totalCount"]
        .as_u64()
        .unwrap()
}

async fn audit_rows_via_rest(router: &Router, admin: &str) -> Vec<serde_json::Value> {
    body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                "/api/audit-log/list",
                admin,
                json!(ListParams::default()),
            ))
            .await
            .unwrap(),
    )
    .await["rows"]
        .as_array()
        .unwrap()
        .clone()
}

fn bulk_delete_entries(rows: &[serde_json::Value]) -> Vec<&serde_json::Value> {
    rows.iter()
        .filter(|r| r["action"] == "bulk_delete" && r["resource"] == "items")
        .collect()
}

/// `viewer` cannot bulk-delete (editor+, same `RoleGuard` as the other
/// `items` write routes): 403 `forbidden`, nothing deleted, one `denied` row.
#[tokio::test]
async fn viewer_cannot_bulk_delete_items_and_it_is_recorded_as_denied() {
    let (router, _audit, admin, editor, viewer) = router_with_role_tokens_and_audit().await;
    let id = create_item_via_rest(&router, &editor, "Kept").await;

    let response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items/bulk-delete",
            &viewer,
            json!({ "kind": "ids", "items": [{ "id": id, "version": 1 }] }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_json(response).await["kind"], "forbidden");
    assert_eq!(items_total_via_rest(&router, &editor).await, 1);

    let rows = audit_rows_via_rest(&router, &admin).await;
    let denied: Vec<_> = rows
        .iter()
        .filter(|r| r["action"] == "denied" && r["resource"] == "items")
        .collect();
    assert_eq!(denied.len(), 1, "{rows:?}");
    assert_eq!(denied[0]["actorUsername"], "viewer");
    assert_eq!(denied[0]["result"], "denied");
    assert!(bulk_delete_entries(&rows).is_empty());
}

/// `editor` deletes the named rows; the whole request is ONE audit entry.
#[tokio::test]
async fn editor_can_bulk_delete_items_by_ids_as_one_audit_entry() {
    let (router, _audit, admin, editor, _viewer) = router_with_role_tokens_and_audit().await;
    let a = create_item_via_rest(&router, &editor, "A").await;
    let b = create_item_via_rest(&router, &editor, "B").await;
    create_item_via_rest(&router, &editor, "Keep").await;

    let response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items/bulk-delete",
            &editor,
            json!({ "kind": "ids", "items": [
                { "id": a, "version": 1 },
                { "id": b, "version": 1 }
            ] }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_json(response).await, json!({ "deleted": 2 }));
    assert_eq!(items_total_via_rest(&router, &editor).await, 1);

    let rows = audit_rows_via_rest(&router, &admin).await;
    let entries = bulk_delete_entries(&rows);
    assert_eq!(entries.len(), 1, "{rows:?}");
    let entry = entries[0];
    assert_eq!(entry["actorUsername"], "editor");
    assert_eq!(entry["actorRole"], "editor");
    assert_eq!(entry["origin"], "rest");
    assert_eq!(entry["result"], "ok");
    assert!(entry["entityId"].is_null());
    let detail: serde_json::Value =
        serde_json::from_str(entry["detail"].as_str().unwrap()).unwrap();
    assert_eq!(detail, json!({ "mode": "ids", "count": 2, "ids": [a, b] }));
    assert!(
        !rows.iter().any(|r| r["action"] == "delete"),
        "no per-row delete entries: {rows:?}"
    );
}

/// One stale version (or one missing id) refuses the whole request: 409
/// `conflict`, nothing deleted, nothing audited - like a single delete.
#[tokio::test]
async fn bulk_delete_with_a_stale_version_deletes_nothing_and_is_not_audited() {
    let (router, _audit, admin, editor, _viewer) = router_with_role_tokens_and_audit().await;
    let a = create_item_via_rest(&router, &editor, "A").await;
    let b = create_item_via_rest(&router, &editor, "B").await;

    for items in [
        json!([{ "id": a, "version": 1 }, { "id": b, "version": 7 }]),
        json!([{ "id": a, "version": 1 }, { "id": 9_999, "version": 1 }]),
    ] {
        let response = router
            .clone()
            .oneshot(post_json_auth(
                "/api/items/bulk-delete",
                &editor,
                json!({ "kind": "ids", "items": items }),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(body_json(response).await["kind"], "conflict");
        assert_eq!(items_total_via_rest(&router, &editor).await, 2);
    }
    let rows = audit_rows_via_rest(&router, &admin).await;
    assert!(bulk_delete_entries(&rows).is_empty(), "{rows:?}");
}

/// More than `MAX_BULK_DELETE_ROWS` (or no target at all) is a 400
/// `bad_request`: nothing deleted, nothing audited.
#[tokio::test]
async fn bulk_delete_over_the_limit_or_empty_is_bad_request() {
    let (router, _audit, admin, editor, _viewer) = router_with_role_tokens_and_audit().await;
    create_item_via_rest(&router, &editor, "Kept").await;
    let over = crate::items::MAX_BULK_DELETE_ROWS as i64 + 1;
    let too_many: Vec<serde_json::Value> = (1..=over)
        .map(|id| json!({ "id": id, "version": 1 }))
        .collect();

    for target in [
        json!({ "kind": "ids", "items": too_many }),
        json!({ "kind": "ids", "items": [] }),
    ] {
        let response = router
            .clone()
            .oneshot(post_json_auth("/api/items/bulk-delete", &editor, target))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(body_json(response).await["kind"], "bad_request");
    }
    assert_eq!(items_total_via_rest(&router, &editor).await, 1);
    let rows = audit_rows_via_rest(&router, &admin).await;
    assert!(bulk_delete_entries(&rows).is_empty(), "{rows:?}");
}

// --- Issue #1362: POST /api/items/bulk-update --------------------------------

/// The `update` audit rows of items, oldest first, with the parsed detail.
async fn item_update_entries(
    router: &Router,
    admin: &str,
) -> Vec<(serde_json::Value, serde_json::Value)> {
    let mut entries: Vec<(serde_json::Value, serde_json::Value)> =
        audit_rows_via_rest(router, admin)
            .await
            .into_iter()
            .filter(|r| r["action"] == "update" && r["resource"] == "items")
            .map(|r| {
                let detail = serde_json::from_str(r["detail"].as_str().unwrap()).unwrap();
                (r, detail)
            })
            .collect();
    entries.sort_by_key(|(row, _)| row["id"].as_i64());
    entries
}

async fn item_via_rest(router: &Router, token: &str, id: i64) -> serde_json::Value {
    body_json(
        router
            .clone()
            .oneshot(get_auth(&format!("/api/items/{id}"), token))
            .await
            .unwrap(),
    )
    .await
}

/// `viewer` (403, one `denied` row) and no session (401) cannot bulk-update;
/// nothing changes and no `update` row is written. A machine token is
/// refused too (401, the route is not in `MACHINE_ROUTES`): see
/// `machine_tokens_scope_audit_expiry_and_revocation`.
#[tokio::test]
async fn bulk_update_is_refused_for_a_viewer_and_without_a_session() {
    let (router, _audit, admin, editor, viewer) = router_with_role_tokens_and_audit().await;
    let id = create_item_via_rest(&router, &editor, "Kept").await;
    let body = json!({
        "kind": "ids",
        "items": [{ "id": id, "version": 1 }],
        "changes": { "stock": 0 },
    });

    let response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items/bulk-update",
            &viewer,
            body.clone(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_json(response).await["kind"], "forbidden");

    let response = router
        .clone()
        .oneshot(post_json("/api/items/bulk-update", body))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    assert_eq!(item_via_rest(&router, &editor, id).await["stock"], 1);
    assert_eq!(item_via_rest(&router, &editor, id).await["version"], 1);
    let rows = audit_rows_via_rest(&router, &admin).await;
    let denied: Vec<_> = rows
        .iter()
        .filter(|r| r["action"] == "denied" && r["resource"] == "items")
        .collect();
    assert_eq!(denied.len(), 1, "{rows:?}");
    assert_eq!(denied[0]["actorUsername"], "viewer");
    assert!(item_update_entries(&router, &admin).await.is_empty());
}

/// `editor` sets the values; the answer counts written and untouched rows,
/// and the audit log gets one `update` row for each WRITTEN row - a single
/// update's detail plus the shared `bulk` mark - and none for the row that
/// already had the value.
#[tokio::test]
async fn editor_can_bulk_update_items_with_one_audit_row_a_written_row() {
    let (router, _audit, admin, editor, _viewer) = router_with_role_tokens_and_audit().await;
    let a = create_item_via_rest(&router, &editor, "A").await;
    let b = create_item_via_rest(&router, &editor, "B").await;
    let same = create_item_via_rest(&router, &editor, "Same").await;
    // `same` already has price 500 (one single update: version 2).
    let response = router
        .clone()
        .oneshot(put_json_auth(
            &format!("/api/items/{same}"),
            &editor,
            json!({ "name": "Same", "price": 500, "stock": 1, "version": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let single = item_update_entries(&router, &admin).await;
    assert_eq!(single.len(), 1);
    assert!(single[0].1.get("bulk").is_none());

    let response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items/bulk-update",
            &editor,
            json!({
                "kind": "ids",
                "items": [
                    { "id": b, "version": 1 },
                    { "id": same, "version": 2 },
                    { "id": a, "version": 1 }
                ],
                "changes": { "price": 500 },
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        body_json(response).await,
        json!({ "updated": 2, "unchanged": 1 })
    );
    for id in [a, b] {
        let item = item_via_rest(&router, &editor, id).await;
        assert_eq!((&item["price"], &item["stock"]), (&json!(500), &json!(1)));
        assert_eq!(item["version"], 2);
    }
    assert_eq!(item_via_rest(&router, &editor, same).await["version"], 2);

    let entries = item_update_entries(&router, &admin).await;
    assert_eq!(
        entries.len(),
        3,
        "the single update and two rows: {entries:?}"
    );
    let bulk = &entries[1..];
    let bulk_id = bulk[0].1["bulk"]["id"].as_str().expect("bulk.id");
    for ((row, detail), (id, name)) in bulk.iter().zip([(a, "A"), (b, "B")]) {
        assert_eq!(row["entityId"], id.to_string());
        assert_eq!(row["actorUsername"], "editor");
        assert_eq!(row["actorRole"], "editor");
        assert_eq!(row["origin"], "rest");
        assert_eq!(row["result"], "ok");
        assert_eq!(
            *detail,
            json!({
                "name": name,
                "changes": [{ "field": "price", "before": 1, "after": 500 }],
                "bulk": { "id": bulk_id, "count": 2 },
            })
        );
    }
}

/// A stale version, a missing row (409) or a broken rule (422, on the field
/// of `changes`, like a single update) refuses the whole request: nothing
/// changes and nothing is audited.
#[tokio::test]
async fn a_refused_bulk_update_changes_nothing_and_is_not_audited() {
    let (router, _audit, admin, editor, _viewer) = router_with_role_tokens_and_audit().await;
    let a = create_item_via_rest(&router, &editor, "A").await;
    let b = create_item_via_rest(&router, &editor, "B").await;
    let ok = json!([{ "id": a, "version": 1 }, { "id": b, "version": 1 }]);

    for (items, changes, status, kind) in [
        (
            json!([{ "id": a, "version": 1 }, { "id": b, "version": 7 }]),
            json!({ "stock": 0 }),
            StatusCode::CONFLICT,
            "conflict",
        ),
        (
            json!([{ "id": a, "version": 1 }, { "id": 9_999, "version": 1 }]),
            json!({ "stock": 0 }),
            StatusCode::CONFLICT,
            "conflict",
        ),
        (
            ok.clone(),
            json!({ "stock": -1 }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation",
        ),
    ] {
        let response = router
            .clone()
            .oneshot(post_json_auth(
                "/api/items/bulk-update",
                &editor,
                json!({ "kind": "ids", "items": items, "changes": changes }),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        let body = body_json(response).await;
        assert_eq!(body["kind"], kind);
        if kind == "validation" {
            assert_eq!(body["field_errors"][0]["field"], "stock");
            // The same answer a single update gives.
            let single = router
                .clone()
                .oneshot(put_json_auth(
                    &format!("/api/items/{a}"),
                    &editor,
                    json!({ "name": "A", "price": 1, "stock": -1 }),
                ))
                .await
                .unwrap();
            assert_eq!(single.status(), status);
            assert_eq!(body_json(single).await, body);
        }
        for id in [a, b] {
            let item = item_via_rest(&router, &editor, id).await;
            assert_eq!((&item["stock"], &item["version"]), (&json!(1), &json!(1)));
        }
    }
    assert!(item_update_entries(&router, &admin).await.is_empty());
}

/// A body that is not the request's shape - an unknown field, `null`, no
/// version - or that names no field, no row, too many rows or a row twice is
/// a 400 `bad_request` in the usual error body; nothing changes.
#[tokio::test]
async fn a_malformed_bulk_update_is_bad_request() {
    let (router, _audit, admin, editor, _viewer) = router_with_role_tokens_and_audit().await;
    let a = create_item_via_rest(&router, &editor, "A").await;
    let one = json!([{ "id": a, "version": 1 }]);
    let over = crate::items::MAX_BULK_UPDATE_ROWS as i64 + 1;
    let too_many: Vec<serde_json::Value> = (1..=over)
        .map(|id| json!({ "id": id, "version": 1 }))
        .collect();

    for body in [
        json!({ "kind": "ids", "items": one, "changes": { "name": "x" } }),
        json!({ "kind": "ids", "items": one, "changes": { "stock": 0, "extra": 1 } }),
        json!({ "kind": "ids", "items": one, "changes": { "stock": null } }),
        json!({ "kind": "ids", "items": one, "changes": { "stock": 0 }, "filters": [] }),
        json!({ "kind": "ids", "items": [{ "id": a }], "changes": { "stock": 0 } }),
        json!({ "kind": "ids", "items": one, "changes": {} }),
        json!({ "kind": "ids", "items": [], "changes": { "stock": 0 } }),
        json!({ "kind": "ids", "items": too_many, "changes": { "stock": 0 } }),
        json!({ "kind": "ids", "items": [{ "id": a, "version": 1 }, { "id": a, "version": 1 }],
                "changes": { "stock": 0 } }),
        json!({}),
    ] {
        let response = router
            .clone()
            .oneshot(post_json_auth(
                "/api/items/bulk-update",
                &editor,
                body.clone(),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body_json(response).await["kind"], "bad_request", "{body}");
    }
    let item = item_via_rest(&router, &editor, a).await;
    assert_eq!((&item["stock"], &item["version"]), (&json!(1), &json!(1)));
    assert!(item_update_entries(&router, &admin).await.is_empty());
}

// --- Issue #1361: the trash (DELETE's X-Banto-Trash-Id, bulk trashIds, restore) ---

/// The `items` routes over a service that keeps deleted rows in the trash
/// (`with_trash: true`, as `banto-serve` wires it) or deletes them for good,
/// with the machine-token routes beside them. `demo_auth` sessions: `admin`,
/// an editor (`eve`) and a viewer (`vic`).
struct ItemsTrashRouter {
    router: Router,
    db: banto_storage::Db,
    audit: AuditLogService,
    admin: String,
    editor: String,
    viewer: String,
}

async fn items_trash_router(with_trash: bool) -> ItemsTrashRouter {
    use banto_server::routes::machine_tokens::{machine_tokens_router, MachineTokens};
    let db = migrate_memory().await.unwrap();
    let settings = SettingsService::new(db.clone());
    let audit = AuditLogService::new(db.clone());
    let auth = demo_auth();
    let admin = auth.login("admin", "admin").await.unwrap();
    let session = |id: &str, role: &str| Identity {
        id: id.into(),
        name: id.into(),
        role: role.into(),
        account_id: None,
    };
    let editor = auth.issue_token(session("eve", "editor"));
    let viewer = auth.issue_token(session("vic", "viewer"));
    let tokens = MachineTokens::new(&settings, true);
    let items = ItemsService::new(db.clone());
    let items = if with_trash {
        items.with_trash()
    } else {
        items
    };
    let router =
        machine_tokens_router(tokens.clone(), audit.clone(), auth.clone()).merge(items_router(
            items,
            tokens.clone(),
            audit.clone(),
            auth,
            unused_attachments_service(db.clone()),
        ));
    ItemsTrashRouter {
        router,
        db,
        audit,
        admin,
        editor,
        viewer,
    }
}

impl ItemsTrashRouter {
    async fn call(&self, request: HttpRequest<Body>) -> (StatusCode, serde_json::Value) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
        (status, body)
    }

    /// `DELETE /api/items/{id}` as `token`: the trash id of the header.
    async fn delete_to_trash(&self, id: i64, token: &str) -> i64 {
        let response = self
            .router
            .clone()
            .oneshot(delete_auth(&format!("/api/items/{id}"), token))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let trash_id = response.headers()["x-banto-trash-id"]
            .to_str()
            .unwrap()
            .parse()
            .expect("a number");
        // The contract of the route is unchanged: still no body.
        assert!(body_bytes(response).await.is_empty());
        trash_id
    }

    async fn restore(&self, trash_ids: &[i64], token: &str) -> (StatusCode, serde_json::Value) {
        self.call(post_json_auth(
            "/api/items/restore",
            token,
            json!({ "trashIds": trash_ids }),
        ))
        .await
    }

    async fn audit_rows(&self, action: &str) -> Vec<banto_admin_services::audit::AuditLogEntry> {
        let rows = self.audit.list(ListParams::default()).await.unwrap().rows;
        rows.into_iter()
            .filter(|row| row.action == action && row.resource == "items")
            .collect()
    }

    async fn trash_count(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM trash WHERE resource = 'items'")
            .fetch_one(self.db.as_sqlite().unwrap())
            .await
            .unwrap()
    }
}

/// A single delete still answers `204` with no body; the trash id rides in
/// the header, and restoring it puts the same row back as ONE `restore` audit
/// entry that names the row and holds nothing of it.
#[tokio::test]
async fn a_deleted_item_is_restored_by_the_trash_id_of_the_delete() {
    let t = items_trash_router(true).await;
    let id = create_item_via_rest(&t.router, &t.editor, "Secret name").await;
    let path = format!("/api/items/{id}");
    let (_, before) = t.call(get_auth(&path, &t.viewer)).await;

    let trash_id = t.delete_to_trash(id, &t.editor).await;
    assert_eq!(
        t.call(get_auth(&path, &t.viewer)).await.0,
        StatusCode::NOT_FOUND
    );
    let deleted_by: Option<String> =
        sqlx::query_scalar("SELECT deleted_by FROM trash WHERE id = ?")
            .bind(trash_id)
            .fetch_one(t.db.as_sqlite().unwrap())
            .await
            .unwrap();
    assert_eq!(deleted_by.as_deref(), Some("eve"));
    // The row is in the trash, so its attachments were not swept.
    let delete = &t.audit_rows("delete").await[0];
    assert!(!delete
        .detail
        .as_deref()
        .unwrap()
        .contains("attachmentsRemoved"));

    let (status, body) = t.restore(&[trash_id], &t.editor).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "restored": 1 }));
    assert_eq!(t.call(get_auth(&path, &t.viewer)).await.1, before);
    assert_eq!(t.trash_count().await, 0);

    let entries = t.audit_rows("restore").await;
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert_eq!(entry.actor_username.as_deref(), Some("eve"));
    assert_eq!(entry.actor_role.as_deref(), Some("editor"));
    assert_eq!(entry.origin, "rest");
    assert_eq!(entry.result, "ok");
    assert_eq!(entry.entity_id, Some(id.to_string()));
    let detail = entry.detail.as_deref().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(detail).unwrap(),
        json!({ "count": 1, "ids": [id] })
    );
    assert!(!detail.contains("Secret"));

    // The same trash id again: 404 (`trash`), nothing changes, nothing audited.
    let (status, body) = t.restore(&[trash_id], &t.editor).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["kind"], "not_found");
    assert_eq!(t.audit_rows("restore").await.len(), 1);
    assert_eq!(t.call(get_auth(&path, &t.viewer)).await.1, before);
}

/// A bulk delete answers the trash ids in the order of the request, and one
/// restore of several rows is one audit entry without an `entity_id`.
#[tokio::test]
async fn a_bulk_delete_answers_trash_ids_in_request_order_and_they_restore_together() {
    let t = items_trash_router(true).await;
    let a = create_item_via_rest(&t.router, &t.editor, "A").await;
    let b = create_item_via_rest(&t.router, &t.editor, "B").await;

    let (status, body) = t
        .call(post_json_auth(
            "/api/items/bulk-delete",
            &t.editor,
            json!({ "kind": "ids", "items": [{ "id": b, "version": 1 }, { "id": a }] }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["deleted"], 2);
    let trash_ids: Vec<i64> = serde_json::from_value(body["trashIds"].clone()).unwrap();
    assert_eq!(trash_ids.len(), 2);
    let record_of = |trash_id: i64| {
        let db = t.db.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT resource_id FROM trash WHERE id = ?")
                .bind(trash_id)
                .fetch_one(db.as_sqlite().unwrap())
                .await
                .unwrap()
        }
    };
    assert_eq!(record_of(trash_ids[0]).await, b.to_string());
    assert_eq!(record_of(trash_ids[1]).await, a.to_string());
    let bulk = &t.audit_rows("bulk_delete").await[0];
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(bulk.detail.as_deref().unwrap()).unwrap(),
        json!({ "mode": "ids", "count": 2, "ids": [b, a] })
    );

    let (status, body) = t.restore(&trash_ids, &t.editor).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "restored": 2 }));
    assert_eq!(items_total_via_rest(&t.router, &t.editor).await, 2);
    let entries = t.audit_rows("restore").await;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].entity_id, None);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(entries[0].detail.as_deref().unwrap()).unwrap(),
        json!({ "count": 2, "ids": [b, a] })
    );
}

/// Restore is `editor`+ and not for machine tokens: a viewer gets 403 and a
/// `denied` row, a token 401 - and a token's single delete still works, with
/// the token's name as the one who deleted.
#[tokio::test]
async fn a_viewer_and_a_machine_token_cannot_restore() {
    let t = items_trash_router(true).await;
    let (_, issued) = t
        .call(post_json_auth(
            "/api/machine-tokens",
            &t.admin,
            json!({ "name": "writer", "role": "editor" }),
        ))
        .await;
    let machine = issued["token"].as_str().unwrap().to_string();
    let id = create_item_via_rest(&t.router, &t.editor, "Kept in the trash").await;
    let trash_id = t.delete_to_trash(id, &machine).await;
    let deleted_by: Option<String> =
        sqlx::query_scalar("SELECT deleted_by FROM trash WHERE id = ?")
            .bind(trash_id)
            .fetch_one(t.db.as_sqlite().unwrap())
            .await
            .unwrap();
    assert_eq!(deleted_by.as_deref(), Some("writer"));

    let (status, body) = t.restore(&[trash_id], &t.viewer).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["kind"], "forbidden");
    let denied = t.audit_rows("denied").await;
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0].actor_username.as_deref(), Some("vic"));
    assert_eq!(denied[0].result, "denied");

    assert_eq!(
        t.restore(&[trash_id], &machine).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(t.trash_count().await, 1);
    assert!(t.audit_rows("restore").await.is_empty());
    assert_eq!(items_total_via_rest(&t.router, &t.editor).await, 0);
}

/// The refusals of design §4.3 over REST: 404 / 409 / 422 (and a bad request)
/// restore nothing, keep the copies, say nothing of them and are not audited.
#[tokio::test]
async fn a_refused_restore_changes_nothing_and_is_not_audited() {
    let t = items_trash_router(true).await;
    let a = create_item_via_rest(&t.router, &t.editor, "Secret A").await;
    let b = create_item_via_rest(&t.router, &t.editor, "Secret B").await;
    let ta = t.delete_to_trash(a, &t.editor).await;
    let tb = t.delete_to_trash(b, &t.editor).await;
    let pool = t.db.as_sqlite().unwrap();

    let refused =
        |status: StatusCode, body: &serde_json::Value, expected: StatusCode, kind: &str| {
            assert_eq!(status, expected, "{body}");
            assert_eq!(body["kind"], kind);
            assert!(!body.to_string().contains("Secret"), "{body}");
        };

    // 404: one of the ids is not in the trash.
    let (status, body) = t.restore(&[ta, 9_999], &t.editor).await;
    refused(status, &body, StatusCode::NOT_FOUND, "not_found");

    // 409: the id of `b` is taken, so `a` is not restored either.
    sqlx::query(
        "INSERT INTO items (id, name, price, stock, updated_at) VALUES (?, 'squatter', 1, 1, '2026-12-30')",
    )
    .bind(b)
    .execute(pool)
    .await
    .unwrap();
    let (status, body) = t.restore(&[ta, tb], &t.editor).await;
    refused(status, &body, StatusCode::CONFLICT, "conflict");
    assert_eq!(body["message"], "同じ値の行があるので戻せません");
    assert!(body["current"].is_null(), "{body}");
    sqlx::query("DELETE FROM items WHERE id = ?")
        .bind(b)
        .execute(pool)
        .await
        .unwrap();

    // 422: a copy that is not today's `Item`.
    sqlx::query("UPDATE trash SET snapshot = ? WHERE id = ?")
        .bind(json!({ "id": b, "name": "Secret B" }).to_string())
        .bind(tb)
        .execute(pool)
        .await
        .unwrap();
    let (status, body) = t.restore(&[ta, tb], &t.editor).await;
    refused(
        status,
        &body,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation",
    );
    assert_eq!(body["field_errors"][0]["field"], "trashIds");

    // 400: nothing to restore.
    let (status, body) = t.restore(&[], &t.editor).await;
    refused(status, &body, StatusCode::BAD_REQUEST, "bad_request");

    assert_eq!(items_total_via_rest(&t.router, &t.editor).await, 0);
    assert_eq!(t.trash_count().await, 2);
    assert!(t.audit_rows("restore").await.is_empty());
}

/// A service built without the trash answers exactly as before #1361: `204`
/// without the header, `{ deleted }` alone, and nothing in the trash.
#[tokio::test]
async fn without_the_trash_a_delete_answers_as_before() {
    let t = items_trash_router(false).await;
    let a = create_item_via_rest(&t.router, &t.editor, "A").await;
    let b = create_item_via_rest(&t.router, &t.editor, "B").await;

    let response = t
        .router
        .clone()
        .oneshot(delete_auth(&format!("/api/items/{a}"), &t.editor))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(response.headers().get("x-banto-trash-id").is_none());
    let (status, body) = t
        .call(post_json_auth(
            "/api/items/bulk-delete",
            &t.editor,
            json!({ "kind": "ids", "items": [{ "id": b }] }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "deleted": 1 }));
    assert_eq!(t.trash_count().await, 0);
}
// [scaffold:items] end

#[tokio::test]
async fn missing_csrf_header_is_forbidden_even_with_a_token() {
    let (router, token) = router_with_token().await;
    let response = router
        .oneshot(
            HttpRequest::get("/api/auth/check")
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

/// Sanity check that `BantoError` variants used elsewhere still map the
/// way this module's tests assume (guards against silent drift if
/// `banto_core::error` changes).
#[test]
fn error_kind_used_in_tests_matches_banto_core() {
    let err = BantoError::NotFound {
        resource: "items".to_string(),
        id: "1".to_string(),
    };
    assert_eq!(
        serde_json::to_value(&err).unwrap()["kind"],
        json!("not_found")
    );
}

async fn router_with_demo_auth() -> Router {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, _rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);
    let auth = demo_auth();
    let services = Services {
        items,
        users,
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    api_router(services, auth, tx)
}

fn get(path: &str) -> HttpRequest<Body> {
    HttpRequest::get(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .body(Body::empty())
        .unwrap()
}

fn post_json(path: &str, body: serde_json::Value) -> HttpRequest<Body> {
    HttpRequest::post(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn auth_status_needs_no_bearer_token() {
    // Same assertion as above, phrased to make explicit that omitting
    // Authorization entirely (not just an invalid token) still gets a
    // 200, not a 401 - the login page calls this before any session
    // exists.
    let router = router_with_demo_auth().await;
    let request = HttpRequest::get("/api/auth/status")
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .body(Body::empty())
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn auth_change_password_requires_a_bearer_token() {
    let (router, _audit) = router_with_real_login().await;

    let response = router
        .oneshot(post_json(
            "/api/auth/change-password",
            json!({ "currentPassword": "password123", "newPassword": "newpassword1" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn auth_change_password_rejects_wrong_current_password() {
    let (router, _audit) = router_with_real_login().await;
    let token = login_as_owner(&router).await;

    let request = HttpRequest::post("/api/auth/change-password")
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "currentPassword": "not-the-password", "newPassword": "newpassword1" })
                .to_string(),
        ))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json = body_json(response).await;
    assert_eq!(json["field_errors"][0]["field"], "currentPassword");
}

/// Builds a router whose `/api/auth/login` verifier is backed by the
/// SAME `UsersService`/pool as `/api/auth/change-password` - mirrors how `banto-serve`/`src-tauri`
/// wire things in production (unlike `router_with_demo_auth` above, whose
/// `demo_auth()` login verifier is intentionally independent, matching
/// the other tests in this module that only care about items/CSRF
/// behavior). Also returns the `AuditLogService` sharing the router's
/// pool, so M14 tests can assert on what got recorded.
///
/// The database holds one administrator account, `owner` / `password123`
/// ([`login_as_owner`] logs it in).
async fn router_with_real_login() -> (Router, AuditLogService) {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, _rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);
    users
        .create_user("owner", "password123", "オーナー", Role::Admin)
        .await
        .expect("create owner");
    let auth = AuthState::new(
        audited_credential_verifier(users.clone(), audit.clone()),
        SessionValidation::lookup(banto_server::routes::user_session_lookup(users.clone())),
    );
    let services = Services {
        items,
        users,
        settings,
        audit: audit.clone(),
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    (api_router(services, auth, tx), audit)
}

/// Log the `owner` of [`router_with_real_login`] in over REST.
async fn login_as_owner(router: &Router) -> String {
    let response = router
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "username": "owner", "password": "password123" }),
        ))
        .await
        .unwrap();
    body_json(response).await["token"]
        .as_str()
        .expect("token")
        .to_string()
}

#[tokio::test]
async fn auth_change_password_success_then_relogin_with_new_password() {
    let (router, _audit) = router_with_real_login().await;
    let token = login_as_owner(&router).await;

    let change_request = HttpRequest::post("/api/auth/change-password")
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "currentPassword": "password123", "newPassword": "newpassword1" }).to_string(),
        ))
        .unwrap();
    let change_response = router.clone().oneshot(change_request).await.unwrap();
    assert_eq!(change_response.status(), StatusCode::OK);
    assert_eq!(body_json(change_response).await["success"], true);

    // The old password must no longer work.
    let old_login = router
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "username": "owner", "password": "password123" }),
        ))
        .await
        .unwrap();
    assert_eq!(body_json(old_login).await["success"], false);

    // The new password must work.
    let new_login = router
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "username": "owner", "password": "newpassword1" }),
        ))
        .await
        .unwrap();
    let json = body_json(new_login).await;
    assert_eq!(json["success"], true);
    assert!(json["token"].as_str().is_some());
}

// --- M10 RBAC ----------------------------------------------------------

fn put_json(path: &str, token: &str, body: serde_json::Value) -> HttpRequest<Body> {
    HttpRequest::put(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn post_json_auth(path: &str, token: &str, body: serde_json::Value) -> HttpRequest<Body> {
    HttpRequest::post(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn get_auth(path: &str, token: &str) -> HttpRequest<Body> {
    HttpRequest::get(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

fn delete_auth(path: &str, token: &str) -> HttpRequest<Body> {
    HttpRequest::delete(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn only_admin_can_list_users() {
    let (router, admin, editor, viewer) = router_with_role_tokens().await;

    for (token, expected) in [
        (&admin, StatusCode::OK),
        (&editor, StatusCode::FORBIDDEN),
        (&viewer, StatusCode::FORBIDDEN),
    ] {
        let response = router
            .clone()
            .oneshot(get_auth("/api/users", token))
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "token role mismatch");
    }
}

#[tokio::test]
async fn non_admin_users_write_routes_are_forbidden_with_forbidden_kind() {
    let (router, _admin, editor, _viewer) = router_with_role_tokens().await;

    let response = router
        .oneshot(post_json_auth(
            "/api/users",
            &editor,
            json!({
                "username": "newperson",
                "password": "password123",
                "displayName": "New Person",
                "role": "viewer"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let json = body_json(response).await;
    assert_eq!(json["kind"], "forbidden");
}

/// Issue #597: a `users` update records `detail.changes` (built by
/// `user_update_detail`, the same function the Tauri command calls) and keeps
/// the old `role` key.
#[tokio::test]
async fn users_update_records_a_field_diff_in_the_audit_log() {
    let (router, admin, _editor, _viewer) = router_with_role_tokens().await;
    let created = body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                "/api/users",
                &admin,
                json!({
                    "username": "diffperson",
                    "password": "password123",
                    "displayName": "Before Name",
                    "role": "editor"
                }),
            ))
            .await
            .unwrap(),
    )
    .await;
    let id = created["id"].as_i64().unwrap();
    let response = router
        .clone()
        .oneshot(put_json(
            &format!("/api/users/{id}"),
            &admin,
            json!({ "displayName": "After Name", "role": "editor" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let rows = body_json(
        router
            .oneshot(post_json_auth(
                "/api/audit-log/list",
                &admin,
                json!(ListParams::default()),
            ))
            .await
            .unwrap(),
    )
    .await["rows"]
        .clone();
    let entry = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["action"] == "update" && r["resource"] == "users")
        .expect("an update entry");
    let detail: serde_json::Value =
        serde_json::from_str(entry["detail"].as_str().unwrap()).unwrap();
    assert_eq!(detail["username"], "diffperson");
    assert_eq!(detail["role"], "editor");
    assert_eq!(
        detail["changes"],
        json!([{ "field": "displayName", "before": "Before Name", "after": "After Name" }])
    );
}

#[tokio::test]
async fn admin_can_create_list_update_reset_password_and_delete_users() {
    let (router, admin, _editor, _viewer) = router_with_role_tokens().await;

    let create_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/users",
            &admin,
            json!({
                "username": "newperson",
                "password": "password123",
                "displayName": "New Person",
                "role": "editor"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(create_response.status(), StatusCode::OK);
    let created = body_json(create_response).await;
    assert_eq!(created["role"], "editor");
    let id = created["id"].as_i64().unwrap();

    let list_response = router
        .clone()
        .oneshot(get_auth("/api/users", &admin))
        .await
        .unwrap();
    let list = body_json(list_response).await;
    assert!(list.as_array().unwrap().iter().any(|u| u["id"] == id));

    let update_response = router
        .clone()
        .oneshot(put_json(
            &format!("/api/users/{id}"),
            &admin,
            json!({ "displayName": "Updated Person", "role": "viewer" }),
        ))
        .await
        .unwrap();
    assert_eq!(update_response.status(), StatusCode::OK);
    assert_eq!(body_json(update_response).await["role"], "viewer");

    let reset_response = router
        .clone()
        .oneshot(post_json_auth(
            &format!("/api/users/{id}/reset-password"),
            &admin,
            json!({ "newPassword": "resetpassword1" }),
        ))
        .await
        .unwrap();
    assert_eq!(reset_response.status(), StatusCode::OK);
    assert_eq!(body_json(reset_response).await["success"], true);

    let delete_response = router
        .clone()
        .oneshot(delete_auth(&format!("/api/users/{id}"), &admin))
        .await
        .unwrap();
    assert_eq!(delete_response.status(), StatusCode::NO_CONTENT);

    let rows = body_json(
        router
            .oneshot(post_json_auth(
                "/api/audit-log/list",
                &admin,
                json!(ListParams::default()),
            ))
            .await
            .unwrap(),
    )
    .await["rows"]
        .as_array()
        .unwrap()
        .clone();
    let entity_id = id.to_string();
    for (action, display_name, before, after) in [
        ("create", "New Person", json!(null), json!("New Person")),
        (
            "delete",
            "Updated Person",
            json!("Updated Person"),
            json!(null),
        ),
    ] {
        let entry = rows
            .iter()
            .find(|r| {
                r["action"] == action && r["resource"] == "users" && r["entityId"] == entity_id
            })
            .unwrap();
        let detail: serde_json::Value =
            serde_json::from_str(entry["detail"].as_str().unwrap()).unwrap();
        assert_eq!(detail["username"], "newperson");
        assert!(
            detail["changes"].as_array().unwrap().contains(&json!({
                "field": "displayName", "before": before, "after": after
            })),
            "{action}: {display_name}"
        );
        assert!(!entry["detail"].as_str().unwrap().contains("password123"));
        assert!(!entry["detail"].as_str().unwrap().contains("resetpassword1"));
    }
}

#[tokio::test]
async fn users_routes_are_unauthorized_without_a_token() {
    let (router, _admin, _editor, _viewer) = router_with_role_tokens().await;
    let response = router.oneshot(get("/api/users")).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

// --- M12 per-user UI settings ------------------------------------------

#[tokio::test]
async fn login_notice_is_public_but_only_admin_can_change_it() {
    let (router, admin, editor, _viewer) = router_with_role_tokens().await;
    let initial = router
        .clone()
        .oneshot(get("/api/login-notice"))
        .await
        .unwrap();
    assert_eq!(initial.status(), StatusCode::OK);
    assert_eq!(body_json(initial).await["notice"], "");

    let denied = router
        .clone()
        .oneshot(put_json(
            "/api/login-notice",
            &editor,
            json!({ "notice": "denied" }),
        ))
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let unauthenticated = router
        .clone()
        .oneshot(
            HttpRequest::put("/api/login-notice")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("content-type", "application/json")
                .body(Body::from(json!({ "notice": "denied" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);

    let invalid = router
        .clone()
        .oneshot(put_json(
            "/api/login-notice",
            &admin,
            json!({ "notice": "two\nlines" }),
        ))
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let saved = router
        .clone()
        .oneshot(put_json(
            "/api/login-notice",
            &admin,
            json!({ "notice": "  Service tonight  " }),
        ))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::OK);
    assert_eq!(body_json(saved).await["notice"], "Service tonight");
    let public = router
        .clone()
        .oneshot(get("/api/login-notice"))
        .await
        .unwrap();
    assert_eq!(body_json(public).await["notice"], "Service tonight");

    // (That the per-owner `/api/ui-settings/login.notice` cannot overwrite
    // this notice is `ui_settings_cannot_overwrite_the_public_login_notice`.)

    let audit = body_json(
        router
            .oneshot(post_json_auth("/api/audit-log/list", &admin, json!({})))
            .await
            .unwrap(),
    )
    .await;
    let rows = audit["rows"].as_array().unwrap();
    let saved_entry = rows
        .iter()
        .find(|row| {
            row["action"] == "settings_change"
                && row["result"] == "ok"
                && row["resource"] == "settings"
        })
        .unwrap();
    let detail: serde_json::Value =
        serde_json::from_str(saved_entry["detail"].as_str().unwrap()).unwrap();
    assert_eq!(detail, json!({ "key": "login.notice" }));
    assert!(rows
        .iter()
        .any(|row| row["resource"] == "settings" && row["result"] == "denied"));
}

fn put_ui_setting(key: &str, token: &str, value: &str) -> HttpRequest<Body> {
    put_json(
        &format!("/api/ui-settings/{key}"),
        token,
        json!({ "value": value }),
    )
}

/// One request, answered: status + JSON body.
async fn ui_call(router: &Router, request: HttpRequest<Body>) -> (StatusCode, serde_json::Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    (status, body_json(response).await)
}

#[tokio::test]
async fn ui_settings_round_trip_via_rest() {
    let (router, _users) = router_with_user_sessions().await;
    let editor = rest_login(&router, "bystander", REVOCATION_PASSWORD, false).await;

    // Unset key reads back as {"value": null, "revision": "0"}.
    let (status, body) = ui_call(&router, get_auth("/api/ui-settings/theme", &editor)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "value": null, "revision": "0" }));

    // PUT then GET round-trips - no role floor: writing your own UI settings
    // needs no admin (unlike `settings_set`/`/api/users`). The body of the
    // PUT is the old one (`{value}`): no `ifRevision` = last write wins.
    let (status, put) = ui_call(&router, put_ui_setting("theme", &editor, "glass")).await;
    assert_eq!(status, StatusCode::OK);
    let revision = put["revision"].as_str().expect("revision").to_string();
    assert_ne!(revision, "0");

    let (status, body) = ui_call(&router, get_auth("/api/ui-settings/theme", &editor)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "value": "glass", "revision": revision }));
}

/// Issue #786 / plan §4.4: `ifRevision` over the wire - a revision passes
/// once, a stale one is `409` with the stored `{ value, revision }` in the
/// `conflict` body's `current`, `"0"` means "nothing stored yet".
#[tokio::test]
async fn ui_settings_conditional_put_and_delete_via_rest() {
    let (router, _users) = router_with_user_sessions().await;
    let token = rest_login(&router, "bystander", REVOCATION_PASSWORD, false).await;
    let path = "/api/ui-settings/dashboard.memo";
    let put = |value: &str, if_revision: &str| {
        put_json(
            path,
            &token,
            json!({ "value": value, "ifRevision": if_revision }),
        )
    };

    // "0": creates the row once.
    let (status, created) = ui_call(&router, put("v1", "0")).await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let first = created["revision"].as_str().unwrap().to_string();
    let (status, conflict) = ui_call(&router, put("other", "0")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["kind"], "conflict");
    assert_eq!(
        conflict["current"],
        json!({ "value": "v1", "revision": first })
    );

    // A revision passes once.
    let (status, updated) = ui_call(&router, put("v2", &first)).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let second = updated["revision"].as_str().unwrap().to_string();
    assert_ne!(second, first);
    let (status, conflict) = ui_call(&router, put("v3", &first)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        conflict["current"],
        json!({ "value": "v2", "revision": second })
    );

    // DELETE: a stale revision conflicts, the current one deletes.
    let (status, conflict) = ui_call(
        &router,
        delete_auth(&format!("{path}?ifRevision={first}"), &token),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["current"]["value"], "v2");
    let (status, deleted) = ui_call(
        &router,
        delete_auth(&format!("{path}?ifRevision={second}"), &token),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    assert_eq!(deleted, json!({ "revision": "0" }));
    let (_, body) = ui_call(&router, get_auth(path, &token)).await;
    assert_eq!(body, json!({ "value": null, "revision": "0" }));

    // Written again: a revision from before the delete does not pass.
    let (status, _) = ui_call(&router, put("v4", "0")).await;
    assert_eq!(status, StatusCode::OK);
    let (status, conflict) = ui_call(&router, put("stale", &second)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["current"]["value"], "v4");
    // An unconditional DELETE removes whatever is there, twice over.
    for _ in 0..2 {
        let (status, deleted) = ui_call(&router, delete_auth(path, &token)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(deleted, json!({ "revision": "0" }));
    }
}

/// The only generic REST settings route is per-owner UI state, kept in its
/// own table. Even with the same key it cannot overwrite the global, public
/// login notice (`settings`' `login.notice`).
#[tokio::test]
async fn ui_settings_cannot_overwrite_the_public_login_notice() {
    let (router, _users) = router_with_user_sessions().await;
    let operator = rest_login(&router, "operator", REVOCATION_PASSWORD, false).await;
    let editor = rest_login(&router, "bystander", REVOCATION_PASSWORD, false).await;
    let (status, saved) = ui_call(
        &router,
        put_json(
            "/api/login-notice",
            &operator,
            json!({ "notice": "Service tonight" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");

    let (status, _) = ui_call(
        &router,
        put_json(
            "/api/ui-settings/login.notice",
            &editor,
            json!({ "value": "unvalidated\ntext" }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, still_public) = ui_call(&router, get("/api/login-notice")).await;
    assert_eq!(still_public["notice"], "Service tonight");
}

#[tokio::test]
async fn ui_settings_are_isolated_per_user() {
    let (router, _users) = router_with_user_sessions().await;
    let operator = rest_login(&router, "operator", REVOCATION_PASSWORD, false).await;
    let bystander = rest_login(&router, "bystander", REVOCATION_PASSWORD, false).await;

    let (status, _) = ui_call(&router, put_ui_setting("theme", &operator, "glass")).await;
    assert_eq!(status, StatusCode::OK);

    // The operator's value must NOT be visible to the other session - each
    // account reads its own rows (`acct:<users.id>`), and cannot delete the
    // other's either.
    let (status, body) = ui_call(&router, get_auth("/api/ui-settings/theme", &bystander)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["value"].is_null());
    let (status, _) = ui_call(&router, delete_auth("/api/ui-settings/theme", &bystander)).await;
    assert_eq!(status, StatusCode::OK);

    // And the operator still sees their own value.
    let (_, body) = ui_call(&router, get_auth("/api/ui-settings/theme", &operator)).await;
    assert_eq!(body["value"], "glass");
}

/// Handed over from #790 C3 (PR #869): the server used to keep UI settings
/// under `ui.{username}.{key}`, so an account created again under the SAME
/// username read the deleted account's values back from the API. The owner
/// is now the account's `users.id`, and the foreign key removes the rows with
/// the account.
#[tokio::test]
async fn ui_settings_of_a_deleted_account_are_not_read_by_a_same_named_new_account() {
    let (router, users) = router_with_user_sessions().await;
    let operator = rest_login(&router, "operator", REVOCATION_PASSWORD, false).await;
    let old_token = rest_login(&router, "target", REVOCATION_PASSWORD, false).await;
    let (status, _) = ui_call(
        &router,
        put_ui_setting("dock.dashboard", &old_token, "old layout"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Delete `target`, then create a new account with the same username.
    let old_id = users.get_by_username("target").await.unwrap().unwrap().id;
    let deleted = status_of(
        &router,
        delete_auth(&format!("/api/users/{old_id}"), &operator),
    )
    .await;
    assert!(deleted.is_success(), "{deleted}");
    let (status, created) = ui_call(
        &router,
        post_json_auth(
            "/api/users",
            &operator,
            json!({
                "username": "target",
                "password": REVOCATION_PASSWORD,
                "displayName": "new target",
                "role": "editor"
            }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let new_id = users.get_by_username("target").await.unwrap().unwrap().id;
    assert_ne!(new_id, old_id);

    // The new account reads nothing of the old one...
    let new_token = rest_login(&router, "target", REVOCATION_PASSWORD, false).await;
    let (status, body) = ui_call(
        &router,
        get_auth("/api/ui-settings/dock.dashboard", &new_token),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "value": null, "revision": "0" }));
    // ...and the deleted account's token writes nothing either.
    let (status, _) = ui_call(
        &router,
        put_ui_setting("dock.dashboard", &old_token, "late write"),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, body) = ui_call(
        &router,
        get_auth("/api/ui-settings/dock.dashboard", &new_token),
    )
    .await;
    assert!(body["value"].is_null(), "{body}");
}

/// An account session that is not bound to a `users` row (an `AuthState`
/// built with `SessionValidation::DisabledNoRevocation`) has no row to own a
/// value: refused like a request without a session, not keyed by its name.
#[tokio::test]
async fn ui_settings_refuse_an_account_session_without_an_account_row() {
    let (router, _admin, _editor, viewer) = router_with_role_tokens().await;
    for request in [
        get_auth("/api/ui-settings/theme", &viewer),
        put_ui_setting("theme", &viewer, "glass"),
        delete_auth("/api/ui-settings/theme", &viewer),
    ] {
        assert_eq!(status_of(&router, request).await, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn ui_settings_reject_an_invalid_key_with_422_validation() {
    let (router, _users) = router_with_user_sessions().await;
    let token = rest_login(&router, "bystander", REVOCATION_PASSWORD, false).await;

    // `%20` decodes to a space in the path param - an invalid key char.
    let (status, json) = ui_call(&router, put_ui_setting("bad%20key!", &token, "x")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["kind"], "validation");
    assert_eq!(json["field_errors"][0]["field"], "key");

    for request in [
        get_auth("/api/ui-settings/bad%20key!", &token),
        delete_auth("/api/ui-settings/bad%20key!", &token),
    ] {
        assert_eq!(
            status_of(&router, request).await,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
}

#[tokio::test]
async fn ui_settings_routes_are_unauthorized_without_a_token() {
    let (router, _admin, _editor, _viewer) = router_with_role_tokens().await;

    let response = router
        .clone()
        .oneshot(get("/api/ui-settings/theme"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = router
        .oneshot(post_json(
            "/api/ui-settings/theme",
            json!({ "value": "glass" }),
        ))
        .await
        .unwrap();
    // POST is not a registered method on this route, but the request
    // must still die at `require_auth` (401), not reach any handler.
    assert!(
        response.status() == StatusCode::UNAUTHORIZED
            || response.status() == StatusCode::METHOD_NOT_ALLOWED
    );
}

// --- M14 Audit -----------------------------------------------------------

/// Like `router_with_role_tokens`, but also returns the `AuditLogService`
/// sharing the router's pool (so these tests can query
/// `/api/audit-log/list` as the admin token and assert on what got
/// recorded), and wires the login verifier through
/// [`audited_credential_verifier`] so login events are actually recorded
/// - `router_with_role_tokens`'s own verifier predates M14 and stays a
///   plain credential check since none of ITS callers care about audit
///   events.
async fn router_with_role_tokens_and_audit() -> (Router, AuditLogService, String, String, String) {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, _rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);

    users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create editor");
    users
        .create_user("viewer", "password123", "閲覧者", Role::Viewer)
        .await
        .expect("create viewer");

    let auth = AuthState::new(
        audited_credential_verifier(users.clone(), audit.clone()),
        SessionValidation::lookup(banto_server::routes::user_session_lookup(users.clone())),
    );
    let admin_token = auth
        .login("manager", "password123")
        .await
        .expect("admin login");
    let editor_token = auth
        .login("editor", "password123")
        .await
        .expect("editor login");
    let viewer_token = auth
        .login("viewer", "password123")
        .await
        .expect("viewer login");

    let services = Services {
        items,
        users,
        settings,
        audit: audit.clone(),
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    let router = api_router(services, auth, tx);
    (router, audit, admin_token, editor_token, viewer_token)
}

#[tokio::test]
async fn postgres_backups_guard_precedes_availability() {
    let (router, audit, admin, editor, viewer) = router_with_role_tokens_and_audit().await;
    let path = "/api/postgres-backups";
    for (token, status) in [
        (&editor[..], StatusCode::FORBIDDEN),
        (&viewer[..], StatusCode::FORBIDDEN),
        ("invalid", StatusCode::UNAUTHORIZED),
    ] {
        for req in [get_auth(path, token), post_bytes_auth(path, token, vec![])] {
            assert_eq!(router.clone().oneshot(req).await.unwrap().status(), status);
        }
    }
    let response = router
        .clone()
        .oneshot(get_auth(path, &admin))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_json(response).await["available"], false);
    assert_eq!(
        router
            .oneshot(post_bytes_auth(path, &admin, vec![]))
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    let rows = audit.list(ListParams::default()).await.unwrap().rows;
    let rows: Vec<_> = rows.iter().filter(|r| r.resource == "backups").collect();
    assert_eq!(rows.len(), 4);
    assert!(rows
        .iter()
        .all(|r| r.action == "denied" && r.origin == "rest"));
}

/// Like `router_with_role_tokens_and_audit`, but for the M17
/// `/api/backups/*` (and, since both need a real writable temp
/// directory, M20 `/api/attachments/*`) tests, which need services that
/// ACTUALLY WORK end to end (create/list/read/stage a real file), not
/// [`unused_backup_service`]/[`unused_attachments_service`]'s
/// placeholders. Two things every other helper in this module gets to
/// skip:
/// - The router's own pool must be a real ON-DISK sqlite file, not
///   `:memory:` (`migrate_memory()`) - `VACUUM INTO` (which
///   `BackupService::create` uses) silently writes nothing when its
///   SOURCE connection is `:memory:` (see `crate::backup`'s test module
///   doc comment for the empirically-verified reason).
/// - The returned `tempfile::TempDir` guard must be kept alive by the
///   caller for as long as the router is in use - dropping it deletes
///   the directory `backups/`/`restore-pending.sqlite3`/`attachments/`
///   live in.
async fn router_with_role_tokens_and_backup() -> (Router, tempfile::TempDir, String, String, String)
{
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("admin-template.sqlite3");
    let pool = banto_storage::connect_sqlite(&db_path)
        .await
        .expect("connect_sqlite");
    sqlx::migrate!("./migrations-sqlite")
        .run(&pool)
        .await
        .expect("migrate");
    // The template accepts attachments only for existing items. These IDs
    // are used by the attachment routes below; other tests use returned IDs.
    for id in [1_i64, 7, 42] {
        sqlx::query("INSERT INTO items (id, name, price, stock, updated_at) VALUES (?, ?, 1, 1, '2026-11-15')")
            .bind(id)
            .bind(format!("fixture item {id}"))
            .execute(&pool)
            .await
            .expect("seed attachment parent");
    }
    // V2 PR2: services take a backend-agnostic `Db`; wrap the on-disk SQLite
    // pool (a real file is required here so `VACUUM INTO` actually writes).
    let db = banto_storage::Db::Sqlite(pool);

    let (tx, _rx) = broadcast::channel(16);
    let items = ItemsService::new(db.clone()).with_events(tx.clone());
    let users = reserved_users(&db);
    let settings = SettingsService::new(db.clone());
    // Issue #1162: wired like the entry points - the backup carries the
    // attachment files when the app has the feature.
    let backup = BackupService::new(db_path.clone(), db.clone())
        .with_migrations(crate::db::sqlite_migration_manifest())
        .with_attachments_dir(crate::startup::sqlite_attachments_dir(&db_path));
    let attachments = AttachmentsService::new(db.clone(), dir.path().join("attachments"));
    let system_info = SystemInfoService::new(db.clone());
    let resources = AppResources::new(&db, &tx);
    let audit = AuditLogService::new(db);

    users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create editor");
    users
        .create_user("viewer", "password123", "閲覧者", Role::Viewer)
        .await
        .expect("create viewer");

    let auth = AuthState::new(
        audited_credential_verifier(users.clone(), audit.clone()),
        SessionValidation::lookup(banto_server::routes::user_session_lookup(users.clone())),
    );
    let admin_token = auth
        .login("manager", "password123")
        .await
        .expect("admin login");
    let editor_token = auth
        .login("editor", "password123")
        .await
        .expect("editor login");
    let viewer_token = auth
        .login("viewer", "password123")
        .await
        .expect("viewer login");

    let services = Services {
        items,
        users,
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    let router = api_router(services, auth, tx);
    (router, dir, admin_token, editor_token, viewer_token)
}

#[tokio::test]
async fn audit_log_export_is_admin_only_and_records_one_release() {
    let (router, audit, admin, editor, viewer) = router_with_role_tokens_and_audit().await;
    let path = "/api/audit-log/export";
    let anonymous = router
        .clone()
        .oneshot(post_json(path, json!({})))
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    for token in [&editor, &viewer] {
        let denied = router
            .clone()
            .oneshot(post_json_auth(path, token, json!({})))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    }
    let params = json!({
        "pagination": {"offset": 100, "limit": 1},
        "filters": [
            {"field":"actorUsername", "op":"eq", "value":"manager"},
            {"field":"action", "op":"eq", "value":"login"},
            {"field":"ts", "op":"between", "value":["2000-01-01","2999-01-01"]}
        ]
    });
    let response = router
        .oneshot(post_json_auth(path, &admin, params))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let data = body_json(response).await;
    assert_eq!(data["totalCount"], 1);
    assert_eq!(data["limit"], 5000);
    assert_eq!(data["rows"][0]["actorUsername"], "manager");
    assert_eq!(data["rows"][0]["action"], "login");

    let log = audit.list(ListParams::default()).await.unwrap();
    let entries = log.rows.iter().filter(|r| r.resource == "audit_log");
    assert_eq!(entries.clone().filter(|r| r.action == "denied").count(), 2);
    let releases: Vec<_> = entries.filter(|r| r.action == "export").collect();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].actor_username.as_deref(), Some("manager"));
    assert_eq!(releases[0].origin, "rest");
    assert_eq!(releases[0].detail.as_deref(), Some(r#"{"rowCount":1}"#));
}

#[tokio::test]
async fn audit_log_export_never_releases_a_partial_or_unconfirmed_result() {
    use banto_server::routes::{export_audit_log, AuditActor};
    let db = migrate_memory().await.unwrap();
    let pool = db.as_sqlite().unwrap();
    let settings = SettingsService::new(db.clone());
    let audit = AuditLogService::new(db.clone());
    let actor = AuditActor::account("manager", 1, None, "admin");
    // Issue #1324: the export bounds its own read, so a smaller list cap does
    // not stop it.
    let audit = audit.with_max_rows(10);
    let export = || export_audit_log(&audit, &settings, &actor, "rest", ListParams::default());
    sqlx::query(
        "WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n < 5000)
         INSERT INTO audit_log(action, resource, origin) SELECT 'login', 'auth', 'rest' FROM seq",
    )
    .execute(pool)
    .await
    .unwrap();
    let first = export().await.unwrap();
    assert_eq!(first.rows.len(), 5000);
    assert!(first.rows.iter().all(|row| row.action == "login"));
    // The release record itself takes the next snapshot over the limit.
    let next = export().await.unwrap();
    assert_eq!(next.total_count, 5001);
    assert!(next.rows.is_empty());
    assert_eq!(
        audit
            .clone()
            .without_max_rows()
            .list(ListParams::default())
            .await
            .unwrap()
            .total_count,
        5001
    );

    sqlx::query("DELETE FROM audit_log")
        .execute(pool)
        .await
        .unwrap();
    let empty = export().await.unwrap();
    assert_eq!(empty.total_count, 0);
    assert!(empty.rows.is_empty());
    assert_eq!(
        audit
            .clone()
            .without_max_rows()
            .list(ListParams::default())
            .await
            .unwrap()
            .total_count,
        1
    );

    sqlx::query("CREATE TRIGGER fail_export BEFORE INSERT ON audit_log BEGIN SELECT RAISE(ABORT, 'blocked'); END")
        .execute(pool).await.unwrap();
    assert!(matches!(export().await, Err(BantoError::Storage(_))));
}

/// (a) `/api/audit-log/list` is admin-only: 200 for admin, 403 for
/// editor/viewer.
#[tokio::test]
async fn audit_log_list_is_admin_only() {
    let (router, _audit, admin, editor, viewer) = router_with_role_tokens_and_audit().await;

    let admin_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    assert_eq!(admin_response.status(), StatusCode::OK);

    for token in [&editor, &viewer] {
        let response = router
            .clone()
            .oneshot(post_json_auth(
                "/api/audit-log/list",
                token,
                json!(ListParams::default()),
            ))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "token role mismatch"
        );
    }

    // The list denial keeps `resource: "audit_log"` - it reads the audit log
    // body itself, unlike the config routes whose denial is "settings" (the
    // two-guard split in `audit_log_router`, maintenance-review-2026-08 §5.3
    // H-4). Pinning both sides here guards against the split regressing into a
    // single shared resource tag again.
    let list_rows = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(list_rows).await["rows"].clone();
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .any(|r| r["action"] == "denied" && r["resource"] == "audit_log"),
        "expected a denied/audit_log entry, got {rows:?}"
    );
}

#[tokio::test]
async fn audit_log_list_requires_a_token() {
    let (router, _audit, _admin, _editor, _viewer) = router_with_role_tokens_and_audit().await;
    let response = router
        .oneshot(post_json(
            "/api/audit-log/list",
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// `?asOfId=` (Issue #248): an omitted boundary answers with every row and
/// the newest `id` in `asOfId` (the old result plus one field); a given one
/// is echoed back and pins the set - rows recorded after it are neither
/// listed nor counted.
#[tokio::test]
async fn audit_log_list_as_of_id_pins_the_snapshot() {
    let (router, audit, admin, _editor, _viewer) = router_with_role_tokens_and_audit().await;
    let newest_first = json!({
        "sort": [{ "field": "ts", "direction": "desc" }],
        "filters": [],
        "pagination": { "offset": 0, "limit": 2 }
    });

    let first = body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                "/api/audit-log/list",
                &admin,
                newest_first.clone(),
            ))
            .await
            .unwrap(),
    )
    .await;
    let everything = audit.list(ListParams::default()).await.unwrap();
    let max_id = everything.rows.iter().map(|r| r.id).max().unwrap();
    let as_of_id = first["asOfId"].as_i64().expect("asOfId is returned");
    assert_eq!(
        as_of_id, max_id,
        "an omitted boundary is the newest id: {first}"
    );
    assert_eq!(first["totalCount"], everything.total_count);
    assert_eq!(first["rows"][0]["id"], max_id);

    for action in ["create", "update"] {
        audit
            .try_record(crate::audit::AuditEntry {
                actor_username: Some("admin"),
                actor_id: None,
                actor_role: Some("admin"),
                actor_kind: None,
                actor_uid: None,
                action,
                resource: "items",
                entity_id: None,
                detail: None,
                origin: "rest",
                result: "ok",
            })
            .await
            .unwrap();
    }

    let pinned = body_json(
        router
            .clone()
            .oneshot(post_json_auth(
                &format!("/api/audit-log/list?asOfId={as_of_id}"),
                &admin,
                newest_first.clone(),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(pinned["asOfId"], as_of_id);
    assert_eq!(pinned["totalCount"], first["totalCount"]);
    assert_eq!(pinned["rows"], first["rows"], "the new rows stay out");

    let fresh = body_json(
        router
            .oneshot(post_json_auth("/api/audit-log/list", &admin, newest_first))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(fresh["asOfId"], max_id + 2);
    assert_eq!(fresh["totalCount"], everything.total_count + 2);
}

/// A bounded read does not run the retention prune (Issue #248, same as
/// banto-industrial #448/#464): with the row cap reached, pruning on every
/// read would delete rows inside the viewer's boundary and expire each
/// generation at its second block. The unbounded read still prunes.
#[tokio::test]
async fn audit_log_list_with_as_of_id_does_not_prune() {
    let (router, audit, admin, _editor, _viewer) = router_with_role_tokens_and_audit().await;
    let response = router
        .clone()
        .oneshot(put_json(
            "/api/audit-log/config",
            &admin,
            json!({ "retentionDays": null, "retentionRows": 3 }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    for _ in 0..5 {
        audit
            .try_record(crate::audit::AuditEntry {
                actor_username: Some("admin"),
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
            .unwrap();
    }
    let before = audit.list(ListParams::default()).await.unwrap().total_count;
    assert!(before > 3, "more rows than the cap: {before}");

    let bounded = router
        .clone()
        .oneshot(post_json_auth(
            "/api/audit-log/list?asOfId=1000000",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    assert_eq!(bounded.status(), StatusCode::OK);
    let bounded = body_json(bounded).await;
    assert_eq!(bounded["totalCount"], before);
    assert_eq!(bounded["deletionEpoch"], 0, "nothing pruned yet: {bounded}");
    assert_eq!(
        audit.list(ListParams::default()).await.unwrap().total_count,
        before,
        "a bounded read deletes nothing"
    );

    let unbounded = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let unbounded = body_json(unbounded).await;
    assert_eq!(unbounded["totalCount"], 3);
    assert_eq!(
        unbounded["deletionEpoch"], 1,
        "the prune advanced the deletion epoch in the same answer: {unbounded}"
    );
    assert_eq!(
        audit.list(ListParams::default()).await.unwrap().total_count,
        3,
        "the unbounded read still prunes"
    );
}

/// The admin floor is unchanged for a bounded read: `editor`/`viewer` get
/// 403 with or without `asOfId`, and a malformed `asOfId` is a 400
/// `bad_request` (the `ErrorBody` shape, not axum's plain-text rejection).
#[tokio::test]
async fn audit_log_list_with_as_of_id_is_admin_only_and_validated() {
    let (router, _audit, admin, editor, viewer) = router_with_role_tokens_and_audit().await;
    for token in [&editor, &viewer] {
        let response = router
            .clone()
            .oneshot(post_json_auth(
                "/api/audit-log/list?asOfId=1",
                token,
                json!(ListParams::default()),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    let response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list?asOfId=abc",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(response).await["kind"], "bad_request");
}

/// `GET /api/audit-log/config` is admin-only: 200 (with the default
/// retention policy) for admin, 403 for editor/viewer.
#[tokio::test]
async fn audit_config_get_is_admin_only() {
    let (router, _audit, admin, editor, viewer) = router_with_role_tokens_and_audit().await;

    let admin_response = router
        .clone()
        .oneshot(get_auth("/api/audit-log/config", &admin))
        .await
        .unwrap();
    assert_eq!(admin_response.status(), StatusCode::OK);
    let body = body_json(admin_response).await;
    assert_eq!(body["retentionDays"], 90);
    assert_eq!(body["retentionRows"], 100_000);

    for token in [&editor, &viewer] {
        let response = router
            .clone()
            .oneshot(get_auth("/api/audit-log/config", token))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "token role mismatch"
        );
    }
}

/// `GET /api/system/info` (M-review 2026-08 §2.4) is admin-only and needs a
/// token: 200 with the diagnostics payload for admin, 403 for editor/viewer,
/// 401 for no token. Read-only, so nothing is audited.
#[tokio::test]
async fn system_info_is_admin_only() {
    let (router, admin, editor, viewer) = router_with_role_tokens().await;

    let admin_response = router
        .clone()
        .oneshot(get_auth("/api/system/info", &admin))
        .await
        .unwrap();
    assert_eq!(admin_response.status(), StatusCode::OK);
    let body = body_json(admin_response).await;
    // The migrated in-memory DB reports the sqlite dialect and a version.
    assert_eq!(body["dbDialect"], "sqlite");
    assert!(body["appVersion"].is_string());
    assert!(body["migrationVersion"].is_number());
    assert!(body["activeSessions"].as_u64().unwrap() >= 3); // admin+editor+viewer logged in
                                                            // ADR-0013 (Issue #185): `router_with_role_tokens` wires `metrics: None`
                                                            // (no probe) - the field must still be present on the wire, as `null`,
                                                            // not simply absent (see `system_info_reports_metrics_when_probe_is_present`
                                                            // below for the `Some` case).
    assert!(body["metrics"].is_null());

    for token in [&editor, &viewer] {
        let response = router
            .clone()
            .oneshot(get_auth("/api/system/info", token))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "system info is admin-only"
        );
    }
}

#[tokio::test]
async fn system_info_requires_a_token() {
    let (router, _admin, _editor, _viewer) = router_with_role_tokens().await;
    let response = router
        .oneshot(get_auth("/api/system/info", "not-a-real-token"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// ADR-0013 (Issue #185): when the app layer wires a `metrics` probe (the
/// `Some` case - `banto-serve`/`src-tauri` do this via
/// `SystemMetricsSampler::sample` under `#[cfg(feature = "system-metrics")]`),
/// `GET /api/system/info` folds its snapshot into the wire response verbatim.
/// This test stands in for that feature with a fixed stub closure - it does
/// not need the `system-metrics` feature (or a real `sysinfo` sample) to
/// prove the plumbing between `MetricsProbe` and the JSON body round-trips.
#[tokio::test]
async fn system_info_reports_metrics_when_probe_is_present() {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, _rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);
    let auth = demo_auth();
    let token = auth.login("admin", "admin").await.unwrap();

    let stub = SystemMetrics {
        host_cpu_percent: 12.5,
        host_memory_total_bytes: 16_000_000_000,
        host_memory_used_bytes: 8_000_000_000,
        host_swap_total_bytes: 2_000_000_000,
        host_swap_used_bytes: 0,
        process_cpu_percent: 1.25,
        process_memory_bytes: 42_000_000,
        cpu_count: 8,
    };
    let metrics: MetricsProbe = std::sync::Arc::new({
        let stub = stub.clone();
        move || Some(stub.clone())
    });

    let services = Services {
        items,
        users,
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics: Some(metrics),
        resources,
    };
    let router = api_router(services, auth, tx);

    let response = router
        .oneshot(get_auth("/api/system/info", &token))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_json(response).await;
    let metrics_json = &body["metrics"];
    assert!(!metrics_json.is_null());
    assert_eq!(metrics_json["hostCpuPercent"], 12.5);
    assert_eq!(metrics_json["hostMemoryTotalBytes"], 16_000_000_000_u64);
    assert_eq!(metrics_json["hostMemoryUsedBytes"], 8_000_000_000_u64);
    assert_eq!(metrics_json["hostSwapTotalBytes"], 2_000_000_000_u64);
    assert_eq!(metrics_json["hostSwapUsedBytes"], 0);
    assert_eq!(metrics_json["processCpuPercent"], 1.25);
    assert_eq!(metrics_json["processMemoryBytes"], 42_000_000_u64);
    assert_eq!(metrics_json["cpuCount"], 8);
}

/// `PUT /api/audit-log/config` (admin) persists the new policy - a
/// following `GET` reflects it - and records a `settings_change` audit
/// entry (spec M14: settings mutations are audited, unlike the read-only
/// `GET`). `editor`/`viewer` are rejected with 403 and the policy is left
/// untouched.
#[tokio::test]
async fn audit_config_apply_persists_and_is_admin_only() {
    let (router, _audit, admin, editor, viewer) = router_with_role_tokens_and_audit().await;

    for token in [&editor, &viewer] {
        let response = router
            .clone()
            .oneshot(put_json(
                "/api/audit-log/config",
                token,
                json!({ "retentionDays": 30, "retentionRows": 5000 }),
            ))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "token role mismatch"
        );
    }

    let apply_response = router
        .clone()
        .oneshot(put_json(
            "/api/audit-log/config",
            &admin,
            json!({ "retentionDays": 30, "retentionRows": 5000 }),
        ))
        .await
        .unwrap();
    assert_eq!(apply_response.status(), StatusCode::OK);
    let applied = body_json(apply_response).await;
    assert_eq!(applied["retentionDays"], 30);
    assert_eq!(applied["retentionRows"], 5000);

    let get_response = router
        .clone()
        .oneshot(get_auth("/api/audit-log/config", &admin))
        .await
        .unwrap();
    let refetched = body_json(get_response).await;
    assert_eq!(refetched["retentionDays"], 30);
    assert_eq!(refetched["retentionRows"], 5000);

    let list_response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(list_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    let entry = rows
        .iter()
        .find(|r| r["action"] == "settings_change" && r["resource"] == "settings")
        .unwrap_or_else(|| panic!("expected a settings_change/settings entry, got {rows:?}"));
    assert_eq!(entry["actorUsername"], "manager");
    assert_eq!(entry["origin"], "rest");
    assert_eq!(entry["result"], "ok");

    // The editor/viewer denials above are tagged `resource: "settings"` (NOT
    // "audit_log"): the config routes read/write the audit *settings*, so
    // their denial matches the `settings_change` success entry and the Tauri
    // twin (`audit_config_apply` calls `require_role(.., "settings")`), keeping
    // denied/success filterable under one resource. `audit-log/list` denials
    // keep "audit_log" - see `audit_log_list_is_admin_only`
    // (maintenance-review-2026-08 §5.3 H-4).
    let denial = rows
        .iter()
        .find(|r| r["action"] == "denied" && r["resource"] == "settings")
        .unwrap_or_else(|| panic!("expected a denied/settings entry, got {rows:?}"));
    assert_eq!(denial["origin"], "rest");
    assert_eq!(denial["result"], "denied");
}

// [scaffold:items] begin (M14 coverage steps (b)/(c) use `items` as their
// vehicle - an app without `items` keeps the (a) settings_change step and the
// users/backups entries below, which cover the same recording contract)

/// (b) A successful item creation is recorded.
#[tokio::test]
async fn item_create_is_recorded_in_the_audit_log() {
    let (router, _audit, admin, _editor, _viewer) = router_with_role_tokens_and_audit().await;

    let create_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items",
            &admin,
            json!({ "name": "Widget", "price": 10, "stock": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(create_response.status(), StatusCode::OK);
    let id = body_json(create_response).await["id"].as_i64().unwrap();

    let list_response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(list_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    let entry = rows
        .iter()
        .find(|r| r["action"] == "create" && r["resource"] == "items")
        .unwrap_or_else(|| panic!("expected a create/items entry, got {rows:?}"));
    assert_eq!(entry["actorUsername"], "manager");
    assert_eq!(entry["actorRole"], "admin");
    assert_eq!(entry["entityId"], id.to_string().as_str());
    assert_eq!(entry["origin"], "rest");
    assert_eq!(entry["result"], "ok");
}

/// A successful item delete is recorded too (not just create) - a quick
/// sanity check that every mutation, not just the first one wired up, is
/// covered.
#[tokio::test]
async fn item_delete_is_recorded_in_the_audit_log() {
    let (router, _audit, admin, _editor, _viewer) = router_with_role_tokens_and_audit().await;

    let create_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items",
            &admin,
            json!({ "name": "Doomed", "price": 1, "stock": 1 }),
        ))
        .await
        .unwrap();
    let id = body_json(create_response).await["id"].as_i64().unwrap();

    router
        .clone()
        .oneshot(delete_auth(&format!("/api/items/{id}"), &admin))
        .await
        .unwrap();

    let list_response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(list_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    assert!(
        rows.iter().any(|r| r["action"] == "delete"
            && r["resource"] == "items"
            && r["entityId"] == id.to_string().as_str()),
        "expected a delete/items entry, got {rows:?}"
    );
}

/// (c) A viewer's rejected write is recorded as `denied`.
#[tokio::test]
async fn viewer_write_denial_is_recorded_as_denied() {
    let (router, _audit, admin, _editor, viewer) = router_with_role_tokens_and_audit().await;

    let response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items",
            &viewer,
            json!({ "name": "Nope", "price": 1, "stock": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let list_response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(list_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    let entry = rows
        .iter()
        .find(|r| r["action"] == "denied" && r["resource"] == "items")
        .unwrap_or_else(|| panic!("expected a denied/items entry, got {rows:?}"));
    assert_eq!(entry["actorUsername"], "viewer");
    assert_eq!(entry["actorRole"], "viewer");
    assert_eq!(entry["result"], "denied");
}
// [scaffold:items] end

/// `users` create/reset-password entries must never leak the plaintext
/// password into `detail` (spec M14's hard rule - see
/// `crate::audit`'s module doc comment).
#[tokio::test]
async fn users_create_audit_entry_never_contains_the_password() {
    let (router, _audit, admin, _editor, _viewer) = router_with_role_tokens_and_audit().await;

    router
        .clone()
        .oneshot(post_json_auth(
            "/api/users",
            &admin,
            json!({
                "username": "newperson",
                "password": "supersecret1",
                "displayName": "New Person",
                "role": "viewer"
            }),
        ))
        .await
        .unwrap();

    let list_response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(list_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    let entry = rows
        .iter()
        .find(|r| r["action"] == "create" && r["resource"] == "users")
        .expect("expected a create/users entry");
    assert_eq!(entry["actorUsername"], "manager");
    let detail = entry["detail"].as_str().expect("detail should be set");
    assert!(
        !detail.contains("supersecret1"),
        "audit detail must never contain the password: {detail}"
    );
    assert!(detail.contains("newperson"));
}

/// (d) A failed login attempt is recorded as `login_failed`. Uses
/// `router_with_real_login` (not `router_with_role_tokens_and_audit`)
/// since it wires `/api/auth/login` through the same
/// `audited_credential_verifier` production code path.
#[tokio::test]
async fn login_failure_is_recorded_as_login_failed() {
    let (router, audit) = router_with_real_login().await;

    let response = router
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "username": "owner", "password": "wrong-password" }),
        ))
        .await
        .unwrap();
    assert_eq!(body_json(response).await["success"], false);

    let result = audit.list(ListParams::default()).await.unwrap();
    let entry = result
        .rows
        .iter()
        .find(|r| r.action == "login_failed")
        .unwrap_or_else(|| panic!("expected a login_failed entry, got {:?}", result.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("owner"));
    assert_eq!(entry.actor_role, None);
    // ADR-0042 §8: a failed login has no actor, so no `actor_uid` either -
    // even when the name that was tried is a real account's.
    assert_eq!(entry.actor_uid, None);
    assert_eq!(entry.result, "failed");
}

#[tokio::test]
async fn login_success_is_recorded_as_login() {
    let (router, audit) = router_with_real_login().await;

    router
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "username": "owner", "password": "password123" }),
        ))
        .await
        .unwrap();

    let result = audit.list(ListParams::default()).await.unwrap();
    assert!(
        result
            .rows
            .iter()
            .any(|r| r.action == "login" && r.actor_username.as_deref() == Some("owner")),
        "expected a login entry, got {:?}",
        result.rows
    );
}

/// ADR-0042 §8 (Issue #1195 stage B4): an own account's rows carry
/// `actor_uid` = its `users.account_uid` - the value the session's wire
/// `accountId` shows - on the login row (`audited_credential_verifier`), on a
/// guarded request's row (`require_auth`'s snapshot) and on the logout row
/// (`audit_logout_middleware`).
#[tokio::test]
async fn an_account_s_login_denial_and_logout_carry_its_account_uid() {
    let (router, audit) = router_with_real_login().await;
    let token = login_as_owner(&router).await;
    let bearer = format!("Bearer {token}");
    let identity = router
        .clone()
        .oneshot(
            HttpRequest::get("/api/auth/identity")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", &bearer)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let account_uid = body_json(identity).await["accountId"]
        .as_str()
        .expect("an account session has an accountId")
        .to_string();
    router
        .oneshot(
            HttpRequest::post("/api/auth/logout")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", &bearer)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let mut rows = audit.list(ListParams::default()).await.unwrap().rows;
    rows.sort_by_key(|row| row.id);
    let uids: Vec<_> = rows
        .iter()
        .map(|row| (row.action.as_str(), row.actor_uid.as_deref()))
        .collect();
    assert_eq!(
        uids,
        [
            ("login", Some(account_uid.as_str())),
            ("logout", Some(account_uid.as_str()))
        ]
    );
}

#[tokio::test]
async fn logout_is_recorded() {
    let (router, audit) = router_with_real_login().await;
    let token = login_as_owner(&router).await;

    router
        .oneshot(
            HttpRequest::post("/api/auth/logout")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let result = audit.list(ListParams::default()).await.unwrap();
    assert!(
        result
            .rows
            .iter()
            .any(|r| r.action == "logout" && r.actor_username.as_deref() == Some("owner")),
        "expected a logout entry, got {:?}",
        result.rows
    );
}

/// Issue #278: logout needs no credentials, so a request without a live
/// session must leave no audit row (otherwise it grows the table for free).
/// A real logout still records exactly one entry, with the right actor.
#[tokio::test]
async fn logout_without_a_live_session_is_not_audited() {
    let (router, audit) = router_with_real_login().await;
    let token = login_as_owner(&router).await;

    let logout = |auth: Option<String>| {
        let mut req =
            HttpRequest::post("/api/auth/logout").header(CLIENT_HEADER.0, CLIENT_HEADER.1);
        if let Some(value) = auth {
            req = req.header("Authorization", value);
        }
        req.body(Body::empty()).unwrap()
    };
    let logout_rows = || async {
        audit
            .list(ListParams::default())
            .await
            .unwrap()
            .rows
            .into_iter()
            .filter(|r| r.action == "logout")
            .collect::<Vec<_>>()
    };

    // No header, a malformed one, and an unknown token - repeatedly.
    for _ in 0..8 {
        router.clone().oneshot(logout(None)).await.unwrap();
        router
            .clone()
            .oneshot(logout(Some("Bearer not-a-real-token".to_string())))
            .await
            .unwrap();
        router
            .clone()
            .oneshot(logout(Some("garbage".to_string())))
            .await
            .unwrap();
    }
    assert!(
        logout_rows().await.is_empty(),
        "unauthenticated logout audited"
    );

    // A valid logout records one entry for the right actor...
    router
        .clone()
        .oneshot(logout(Some(format!("Bearer {token}"))))
        .await
        .unwrap();
    let rows = logout_rows().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].actor_username.as_deref(), Some("owner"));

    // ...and replaying the now-revoked token adds nothing.
    for _ in 0..8 {
        router
            .clone()
            .oneshot(logout(Some(format!("Bearer {token}"))))
            .await
            .unwrap();
    }
    assert_eq!(logout_rows().await.len(), 1, "revoked-token logout audited");
}

/// Issue #278: the username of a failed login is caller-supplied (no account
/// need exist), so what lands in the audit row is bounded and visibly cut.
#[tokio::test]
async fn failed_login_with_oversized_username_is_bounded_in_the_audit_log() {
    let (router, audit) = router_with_real_login().await;

    let huge = "あ".repeat(64 * 1024 / 3);
    let response = router
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "username": huge, "password": "wrong-password" }),
        ))
        .await
        .unwrap();
    // Same answer as for any unknown user (no enumeration signal).
    assert_eq!(body_json(response).await["success"], false);

    let result = audit.list(ListParams::default()).await.unwrap();
    let entry = result
        .rows
        .iter()
        .find(|r| r.action == "login_failed")
        .expect("login_failed entry");
    let stored = entry.actor_username.as_deref().expect("actor_username");
    assert!(
        stored.chars().count() <= 32,
        "stored {} chars",
        stored.chars().count()
    );
    assert!(stored.len() <= 32 * 4);
    assert!(
        stored.ends_with('…'),
        "truncation must be visible: {stored}"
    );
}

/// Spec M14 (coordinator review): a self-service password change is a
/// security event and must be recorded as `password_change` (actor =
/// entity = the caller) - and the entry must never carry the password.
#[tokio::test]
async fn change_password_is_recorded_as_password_change() {
    let (router, audit) = router_with_real_login().await;
    let token = login_as_owner(&router).await;

    let change_request = HttpRequest::post("/api/auth/change-password")
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "currentPassword": "password123", "newPassword": "newpassword1" }).to_string(),
        ))
        .unwrap();
    let response = router.oneshot(change_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let result = audit.list(ListParams::default()).await.unwrap();
    let entry = result
        .rows
        .iter()
        .find(|r| r.action == "password_change")
        .unwrap_or_else(|| panic!("expected a password_change entry, got {:?}", result.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("owner"));
    assert_eq!(entry.actor_role.as_deref(), Some("admin"));
    assert_eq!(entry.resource, "users");
    // The built-in `admin` row is id 1 (migration 0014); the first account
    // created after it is id 2.
    assert_eq!(entry.entity_id.as_deref(), Some("2"));
    assert_eq!(entry.origin, "rest");
    assert_eq!(entry.result, "ok");
    assert_eq!(entry.detail, None, "detail must never carry the password");
}

// --- M17: SQLite backup/restore -------------------------------------------

fn post_bytes_auth(path: &str, token: &str, bytes: Vec<u8>) -> HttpRequest<Body> {
    HttpRequest::post(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/octet-stream")
        .body(Body::from(bytes))
        .unwrap()
}

async fn body_bytes(response: axum::response::Response) -> Vec<u8> {
    axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec()
}

/// admin can create a backup, see it in the list, and download the exact
/// same bytes back (spec M17: "バックアップファイルが作成・ダウンロード
/// でき"). `POST /api/backups` is recorded as `action: "backup"`.
#[tokio::test]
async fn admin_can_create_list_and_download_backups() {
    let (router, _dir, admin, _editor, _viewer) = router_with_role_tokens_and_backup().await;

    let create_response = router
        .clone()
        .oneshot(post_bytes_auth("/api/backups", &admin, Vec::new()))
        .await
        .unwrap();
    assert_eq!(create_response.status(), StatusCode::OK);
    let created = body_json(create_response).await;
    let file_name = created["fileName"].as_str().expect("fileName").to_string();
    assert!(created["sizeBytes"].as_u64().unwrap() > 0);

    let list_response = router
        .clone()
        .oneshot(get_auth("/api/backups", &admin))
        .await
        .unwrap();
    assert_eq!(list_response.status(), StatusCode::OK);
    let listed = body_json(list_response).await;
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["fileName"], file_name);

    let download_response = router
        .oneshot(get_auth(&format!("/api/backups/{file_name}"), &admin))
        .await
        .unwrap();
    assert_eq!(download_response.status(), StatusCode::OK);
    let disposition = download_response
        .headers()
        .get(axum::http::header::CONTENT_DISPOSITION)
        .expect("Content-Disposition header")
        .to_str()
        .unwrap()
        .to_string();
    assert!(disposition.contains("attachment"));
    assert!(disposition.contains(&file_name));
    let bytes = body_bytes(download_response).await;
    assert_eq!(&bytes[0..16], b"SQLite format 3\0");
}

/// Issue #1162: a backup that cannot be completed leaves no file behind, so
/// the audit log keeps the attempt - the same `backup` action, `result`
/// `"failed"`, the reason in `detail`. (Here the backup directory cannot be
/// created; an attachment file that does not match its row ends the same way.)
#[tokio::test]
async fn a_failed_backup_is_recorded_in_the_audit_log_and_not_listed() {
    let (router, dir, admin, _editor, _viewer) = router_with_role_tokens_and_backup().await;
    std::fs::write(
        dir.path().join("backups"),
        b"a file where the directory goes",
    )
    .unwrap();

    let create_response = router
        .clone()
        .oneshot(post_bytes_auth("/api/backups", &admin, Vec::new()))
        .await
        .unwrap();
    assert_eq!(create_response.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let audit_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(audit_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    let failed: Vec<_> = rows.iter().filter(|r| r["action"] == "backup").collect();
    assert_eq!(failed.len(), 1, "{rows:?}");
    assert_eq!(failed[0]["result"], "failed");
    assert_eq!(failed[0]["resource"], "backups");
    assert_eq!(failed[0]["actorUsername"], "manager");
    assert_eq!(failed[0]["entityId"], serde_json::Value::Null);

    // With the directory usable again, nothing of the failed run is listed.
    std::fs::remove_file(dir.path().join("backups")).unwrap();
    let list_response = router
        .oneshot(get_auth("/api/backups", &admin))
        .await
        .unwrap();
    assert_eq!(body_json(list_response).await, json!([]));
}

/// `editor`/`viewer` cannot reach ANY `/api/backups/*` route (spec M17:
/// "admin以外は全API 403") - checked against both a read route (`GET
/// /api/backups`) and a write route (`POST /api/backups`).
#[tokio::test]
async fn editor_and_viewer_cannot_access_backups_routes() {
    let (router, _dir, _admin, editor, viewer) = router_with_role_tokens_and_backup().await;

    for token in [&editor, &viewer] {
        let list_response = router
            .clone()
            .oneshot(get_auth("/api/backups", token))
            .await
            .unwrap();
        assert_eq!(list_response.status(), StatusCode::FORBIDDEN);
        let json = body_json(list_response).await;
        assert_eq!(json["kind"], "forbidden");

        let create_response = router
            .clone()
            .oneshot(post_bytes_auth("/api/backups", token, Vec::new()))
            .await
            .unwrap();
        assert_eq!(create_response.status(), StatusCode::FORBIDDEN);
    }
}

/// Issue #1356: the age of the last backup is read by an admin only, and is
/// not audited.
#[tokio::test]
async fn backup_status_is_for_admins_and_not_audited() {
    let (router, _dir, admin, editor, viewer) = router_with_role_tokens_and_backup().await;
    let get = |token: &str| {
        let request = get_auth("/api/backups/status", token);
        let router = router.clone();
        async move {
            let response = router.oneshot(request).await.unwrap();
            let status = response.status();
            (status, body_json(response).await)
        }
    };

    // No backup yet, on a database that was just set up.
    assert_eq!(
        get(&admin).await,
        (
            StatusCode::OK,
            json!({
                "available": true,
                "historyUnavailable": false,
                "lastBackupAt": null,
                "elapsedDays": null,
                "reminderDays": 7,
                "due": false,
            })
        )
    );
    let created = router
        .clone()
        .oneshot(post_bytes_auth("/api/backups", &admin, Vec::new()))
        .await
        .unwrap();
    let created = body_json(created).await;
    let status = get(&admin).await.1;
    assert_eq!(status["lastBackupAt"], created["createdAt"]);
    assert_eq!(status["elapsedDays"], json!(0));

    for token in [&editor, &viewer] {
        assert_eq!(get(token).await.0, StatusCode::FORBIDDEN);
    }
    let unauthenticated = router
        .clone()
        .oneshot(
            HttpRequest::get("/api/backups/status")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);

    let rows = audit_rows_as(&router, &admin).await;
    let denied = rows
        .iter()
        .filter(|r| r["action"] == "denied" && r["resource"] == "backups")
        .count();
    assert_eq!(denied, 2, "{rows:?}");
}

/// Uploading garbage bytes to `/api/backups/restore` must be rejected
/// (spec M17: "壊れたファイルのリストアが検証で拒否される") - `Validation`
/// maps to `422` (`banto_server::response::status_for`), and no pending
/// restore is left staged.
#[tokio::test]
async fn restore_upload_of_garbage_bytes_is_rejected_as_validation() {
    let (router, _dir, admin, _editor, _viewer) = router_with_role_tokens_and_backup().await;

    let response = router
        .clone()
        .oneshot(post_bytes_auth(
            "/api/backups/restore",
            &admin,
            b"not a sqlite file".to_vec(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json = body_json(response).await;
    assert_eq!(json["kind"], "validation");

    let pending_response = router
        .oneshot(get_auth("/api/backups/pending-restore", &admin))
        .await
        .unwrap();
    assert_eq!(body_json(pending_response).await, serde_json::Value::Null);
}

/// Full stage-from-existing-backup -> cancel round trip (spec M17),
/// asserting both the `pending-restore` status endpoint AND the
/// `restore_staged`/`restore_cancelled` audit entries it records.
#[tokio::test]
async fn stage_restore_from_existing_backup_then_cancel_is_recorded_in_the_audit_log() {
    let (router, _dir, admin, _editor, _viewer) = router_with_role_tokens_and_backup().await;

    let create_response = router
        .clone()
        .oneshot(post_bytes_auth("/api/backups", &admin, Vec::new()))
        .await
        .unwrap();
    let file_name = body_json(create_response).await["fileName"]
        .as_str()
        .unwrap()
        .to_string();

    let stage_response = router
        .clone()
        .oneshot(post_bytes_auth(
            &format!("/api/backups/{file_name}/restore"),
            &admin,
            Vec::new(),
        ))
        .await
        .unwrap();
    assert_eq!(stage_response.status(), StatusCode::NO_CONTENT);

    let pending_response = router
        .clone()
        .oneshot(get_auth("/api/backups/pending-restore", &admin))
        .await
        .unwrap();
    let pending = body_json(pending_response).await;
    assert!(pending["sizeBytes"].as_u64().unwrap() > 0);

    let cancel_response = router
        .clone()
        .oneshot(delete_auth("/api/backups/pending-restore", &admin))
        .await
        .unwrap();
    assert_eq!(cancel_response.status(), StatusCode::NO_CONTENT);

    let pending_after_cancel = router
        .clone()
        .oneshot(get_auth("/api/backups/pending-restore", &admin))
        .await
        .unwrap();
    assert_eq!(
        body_json(pending_after_cancel).await,
        serde_json::Value::Null
    );

    let audit_response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(audit_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    assert!(
        rows.iter()
            .any(|r| r["action"] == "backup" && r["resource"] == "backups"),
        "expected a backup entry, got {rows:?}"
    );
    assert!(
        rows.iter()
            .any(|r| r["action"] == "restore_staged" && r["resource"] == "backups"),
        "expected a restore_staged entry, got {rows:?}"
    );
    assert!(
        rows.iter()
            .any(|r| r["action"] == "restore_cancelled" && r["resource"] == "backups"),
        "expected a restore_cancelled entry, got {rows:?}"
    );
}

// --- Issue #793 S2: an upload is decided again once its body is in -----------

/// An upload whose body arrives in two parts: `head` at once, `tail` only
/// when the returned sender fires. The returned receiver resolves when the
/// handler has started waiting for `tail` - the body is read by the handler's
/// own extractor, so by then `require_auth` and the role guard have passed.
/// This is the shape of a body over 2 MiB behind the layer that detaches
/// writes (it streams those to the handler; smaller ones it hands over whole,
/// before the guards run). Whatever the test does between the two happens
/// "while the upload is open".
fn held_upload(
    path: &str,
    token: &str,
    head: Vec<u8>,
    tail: Vec<u8>,
) -> (
    HttpRequest<Body>,
    tokio::sync::oneshot::Receiver<()>,
    tokio::sync::oneshot::Sender<()>,
) {
    use futures_util::StreamExt;
    let (waiting_tx, waiting_rx) = tokio::sync::oneshot::channel::<()>();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();
    let first = futures_util::stream::once(async move {
        Ok::<_, std::convert::Infallible>(axum::body::Bytes::from(head))
    });
    let second = futures_util::stream::once(async move {
        let _ = waiting_tx.send(());
        let _ = release_rx.await;
        Ok::<_, std::convert::Infallible>(axum::body::Bytes::from(tail))
    });
    let request = HttpRequest::post(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/octet-stream")
        .body(Body::from_stream(first.chain(second)))
        .unwrap();
    (request, waiting_rx, release_tx)
}

/// Log `username` in over REST and return its bearer token.
async fn login_via_rest(router: &Router, username: &str) -> String {
    let response = router
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "username": username, "password": "password123" }),
        ))
        .await
        .unwrap();
    let body = body_json(response).await;
    assert_eq!(body["success"], true, "{body}");
    body["token"].as_str().unwrap().to_string()
}

/// Every audit row, read as `admin` (not `audit_rows_via_rest`: that one
/// lives in the items block, which a scaffold preset cuts).
async fn audit_rows_as(router: &Router, admin: &str) -> Vec<serde_json::Value> {
    let response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    body_json(response).await["rows"]
        .as_array()
        .unwrap()
        .clone()
}

/// Issue #793 S2: the guards of `POST /api/backups/restore` decide when the
/// head of the request arrives; the upload may then stay open for any length
/// of time. An admin whose account is deleted meanwhile must not get a
/// restore staged by finishing the upload: the handler decides again once
/// the body is in. Before the fix this staged the restore (204).
#[tokio::test]
async fn a_restore_upload_is_refused_when_its_admin_is_deleted_while_the_upload_is_open() {
    let (router, _dir, manager, _editor, _viewer) = router_with_role_tokens_and_backup().await;

    // A second admin, and a real backup's bytes to upload.
    let created = router
        .clone()
        .oneshot(post_json_auth(
            "/api/users",
            &manager,
            json!({
                "username": "second",
                "password": "password123",
                "displayName": "二人目",
                "role": "admin"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let second_id = body_json(created).await["id"].as_i64().unwrap();
    let second = login_via_rest(&router, "second").await;

    let backup = router
        .clone()
        .oneshot(post_bytes_auth("/api/backups", &manager, Vec::new()))
        .await
        .unwrap();
    let file_name = body_json(backup).await["fileName"]
        .as_str()
        .unwrap()
        .to_string();
    let download = router
        .clone()
        .oneshot(get_auth(&format!("/api/backups/{file_name}"), &manager))
        .await
        .unwrap();
    assert_eq!(download.status(), StatusCode::OK);
    let bytes = body_bytes(download).await;
    let (head, tail) = bytes.split_at(bytes.len() / 2);

    // `second` opens the upload: the guards pass, the handler waits.
    let (request, waiting, release) = held_upload(
        "/api/backups/restore?fileName=theirs.sqlite3",
        &second,
        head.to_vec(),
        tail.to_vec(),
    );
    let upload = tokio::spawn(router.clone().oneshot(request));
    waiting.await.expect("the handler is reading the body");

    // Meanwhile the other admin deletes the account.
    let deleted = router
        .clone()
        .oneshot(delete_auth(&format!("/api/users/{second_id}"), &manager))
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);

    // The upload finishes: refused, nothing staged, nothing audited as staged.
    release.send(()).unwrap();
    let response = upload.await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(body_json(response).await["kind"], "unauthorized");
    let pending = router
        .clone()
        .oneshot(get_auth("/api/backups/pending-restore", &manager))
        .await
        .unwrap();
    assert_eq!(body_json(pending).await, serde_json::Value::Null);
    let rows = audit_rows_as(&router, &manager).await;
    assert!(
        !rows.iter().any(|r| r["action"] == "restore_staged"),
        "nothing was staged, so nothing is recorded as staged: {rows:?}"
    );

    // Control: the same held upload by an admin nothing happened to is
    // staged, and audited to that admin (the actor is the session the
    // handler decided on).
    let (request, waiting, release) = held_upload(
        "/api/backups/restore?fileName=mine.sqlite3",
        &manager,
        head.to_vec(),
        tail.to_vec(),
    );
    let upload = tokio::spawn(router.clone().oneshot(request));
    waiting.await.expect("the handler is reading the body");
    release.send(()).unwrap();
    let response = upload.await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let pending = router
        .clone()
        .oneshot(get_auth("/api/backups/pending-restore", &manager))
        .await
        .unwrap();
    assert!(body_json(pending).await["sizeBytes"].as_u64().unwrap() > 0);
    let rows = audit_rows_as(&router, &manager).await;
    let staged = rows
        .iter()
        .find(|r| r["action"] == "restore_staged")
        .unwrap_or_else(|| panic!("expected a restore_staged entry, got {rows:?}"));
    assert_eq!(staged["actorUsername"], "manager");
    assert_eq!(staged["actorRole"], "admin");
    assert_eq!(staged["entityId"], serde_json::Value::Null);
    assert_eq!(staged["origin"], "rest");
    assert_eq!(staged["result"], "ok");
}

/// ADR-0034 section 3 (found by Issue #793 S2): a write whose session ends
/// while it runs is still done - it was authorized when it started - and its
/// audit row carries the actor that was AUTHORIZED. The handler records with
/// the snapshot `require_auth` made, not with a second look at the bearer
/// token (which is gone by then: `record_write` used to do that and left the
/// row without an actor). Here an admin logs out while its own
/// `POST /api/users` is in flight.
#[tokio::test]
async fn a_write_is_audited_to_its_actor_when_the_session_ends_while_it_runs() {
    let (router, _dir, manager, _editor, _viewer) = router_with_role_tokens_and_backup().await;
    let created = router
        .clone()
        .oneshot(post_json_auth(
            "/api/users",
            &manager,
            json!({
                "username": "second",
                "password": "password123",
                "displayName": "二人目",
                "role": "admin"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let second = login_via_rest(&router, "second").await;

    // `second` starts creating an account: the guards pass, the handler
    // waits for the rest of the JSON body.
    let body = json!({
        "username": "third",
        "password": "password123",
        "displayName": "三人目",
        "role": "viewer"
    })
    .to_string()
    .into_bytes();
    let (head, tail) = body.split_at(5);
    let (mut request, waiting, release) =
        held_upload("/api/users", &second, head.to_vec(), tail.to_vec());
    request
        .headers_mut()
        .insert("content-type", "application/json".parse().unwrap());
    let write = tokio::spawn(router.clone().oneshot(request));
    waiting.await.expect("the handler is reading the body");

    // Meanwhile `second` logs out.
    let logout = router
        .clone()
        .oneshot(
            HttpRequest::post("/api/auth/logout")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {second}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);

    // The write was authorized when it started: it is done ...
    release.send(()).unwrap();
    let response = write.await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    // ... and it must be audited to the admin who made it.
    let rows = audit_rows_as(&router, &manager).await;
    let create = rows
        .iter()
        .find(|r| {
            r["action"] == "create"
                && r["resource"] == "users"
                && r["detail"].as_str().is_some_and(|d| d.contains("third"))
        })
        .unwrap_or_else(|| panic!("expected the create row of `third`, got {rows:?}"));
    assert_eq!(create["actorUsername"], "second");
    assert_eq!(create["actorRole"], "admin");
    assert_eq!(create["actorKind"], "account");
    assert!(create["actorId"].as_i64().is_some(), "{create}");
}

// --- M20: attachments -------------------------------------------------------

/// Full upload -> list -> download -> thumbnail(404, non-image) -> delete
/// round trip (spec `docs/design/attachments-plan.md` §3.5/§5): `editor` writes,
/// `viewer` reads. Also checks the `Content-Disposition` header carries
/// both the ASCII `filename=` and RFC 5987 `filename*=` forms.
#[tokio::test]
async fn editor_can_upload_list_download_and_delete_an_attachment() {
    let (router, _dir, _admin, editor, viewer) = router_with_role_tokens_and_backup().await;
    let bytes = b"hello attachment".to_vec();

    let upload_response = router
        .clone()
        .oneshot(post_bytes_auth(
            "/api/attachments?resource=items&resourceId=42&fileName=notes.txt",
            &editor,
            bytes.clone(),
        ))
        .await
        .unwrap();
    assert_eq!(upload_response.status(), StatusCode::OK);
    let created = body_json(upload_response).await;
    assert_eq!(created["resource"], "items");
    assert_eq!(created["resourceId"], "42");
    assert_eq!(created["fileName"], "notes.txt");
    assert_eq!(created["mime"], "application/octet-stream");
    assert_eq!(created["sizeBytes"].as_u64().unwrap() as usize, bytes.len());
    assert_eq!(created["hasThumbnail"], false);
    assert_eq!(created["createdBy"], "editor");
    let id = created["id"].as_i64().unwrap();

    let list_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/attachments/list",
            &viewer,
            json!({ "resource": "items", "resourceId": "42" }),
        ))
        .await
        .unwrap();
    assert_eq!(list_response.status(), StatusCode::OK);
    let listed = body_json(list_response).await;
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["id"], id);

    let download_response = router
        .clone()
        .oneshot(get_auth(
            &format!("/api/attachments/{id}/download"),
            &viewer,
        ))
        .await
        .unwrap();
    assert_eq!(download_response.status(), StatusCode::OK);
    let disposition = download_response
        .headers()
        .get(axum::http::header::CONTENT_DISPOSITION)
        .expect("Content-Disposition header")
        .to_str()
        .unwrap()
        .to_string();
    assert!(disposition.contains("attachment"));
    assert!(disposition.contains("filename=\"notes.txt\""));
    assert!(disposition.contains("filename*=UTF-8''notes.txt"));
    let downloaded = body_bytes(download_response).await;
    assert_eq!(downloaded, bytes);

    // Non-image upload: no thumbnail generated, so this 404s (attachments-plan §3.5).
    let thumbnail_response = router
        .clone()
        .oneshot(get_auth(
            &format!("/api/attachments/{id}/thumbnail"),
            &viewer,
        ))
        .await
        .unwrap();
    assert_eq!(thumbnail_response.status(), StatusCode::NOT_FOUND);

    let delete_response = router
        .clone()
        .oneshot(delete_auth(&format!("/api/attachments/{id}"), &editor))
        .await
        .unwrap();
    assert_eq!(delete_response.status(), StatusCode::NO_CONTENT);

    let list_after_delete = router
        .oneshot(post_json_auth(
            "/api/attachments/list",
            &viewer,
            json!({ "resource": "items", "resourceId": "42" }),
        ))
        .await
        .unwrap();
    let listed_after = body_json(list_after_delete).await;
    assert_eq!(listed_after.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn attachment_upload_rejects_untrusted_or_missing_parent_without_audit_scope() {
    let (router, dir, admin, editor, _viewer) = router_with_role_tokens_and_backup().await;
    for (url, expected) in [
        (
            "/api/attachments?resource=users&resourceId=1&fileName=note.txt",
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/attachments?resource=items&resourceId=999999&fileName=note.txt",
            StatusCode::NOT_FOUND,
        ),
        (
            "/api/attachments?resource=items&resourceId=bad&fileName=note.txt",
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/attachments?resource=items&resourceId=01&fileName=note.txt",
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let response = router
            .clone()
            .oneshot(post_bytes_auth(url, &editor, b"hello".to_vec()))
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{url}");
    }
    let audit = body_json(
        router
            .oneshot(post_json_auth(
                "/api/audit-log/list",
                &admin,
                json!(ListParams::default()),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert!(audit["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|row| { !(row["resource"] == "attachments" && row["action"] == "create") }));
    let attachment_dir = dir.path().join("attachments");
    assert!(
        !attachment_dir.exists() || std::fs::read_dir(attachment_dir).unwrap().next().is_none(),
        "rejected uploads must not write an attachment body"
    );
}

/// `viewer` cannot upload or delete attachments (attachments-plan §3.5: `editor`+
/// write floor) - both are rejected `403` with `{"kind":"forbidden"}`,
/// same shape as every other RBAC-guarded write route in this module.
#[tokio::test]
async fn viewer_cannot_upload_or_delete_attachments_forbidden_with_forbidden_kind() {
    let (router, _dir, _admin, _editor, viewer) = router_with_role_tokens_and_backup().await;

    let upload_response = router
        .clone()
        .oneshot(post_bytes_auth(
            "/api/attachments?resource=items&resourceId=1&fileName=a.txt",
            &viewer,
            b"x".to_vec(),
        ))
        .await
        .unwrap();
    assert_eq!(upload_response.status(), StatusCode::FORBIDDEN);
    let json = body_json(upload_response).await;
    assert_eq!(json["kind"], "forbidden");

    let delete_response = router
        .oneshot(delete_auth("/api/attachments/1", &viewer))
        .await
        .unwrap();
    assert_eq!(delete_response.status(), StatusCode::FORBIDDEN);
}

/// `POST /api/attachments/list` needs a bearer token, same as every
/// other `require_auth`-guarded route (attachments-plan §3.5: `viewer`+, but
/// AUTHENTICATED viewer+, not anonymous).
#[tokio::test]
async fn attachments_list_route_requires_a_token() {
    let (router, _dir, _admin, _editor, _viewer) = router_with_role_tokens_and_backup().await;
    let response = router
        .oneshot(post_json(
            "/api/attachments/list",
            json!({ "resource": "items", "resourceId": "1" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

/// Downloading/thumbnailing an id that does not exist is a plain `404`
/// (attachments-plan §3.5), same `NotFound` -> `404` mapping every other resource
/// uses (`banto_server::response::status_for`).
#[tokio::test]
async fn nonexistent_attachment_download_and_thumbnail_are_404() {
    let (router, _dir, _admin, _editor, viewer) = router_with_role_tokens_and_backup().await;

    let download_response = router
        .clone()
        .oneshot(get_auth("/api/attachments/999/download", &viewer))
        .await
        .unwrap();
    assert_eq!(download_response.status(), StatusCode::NOT_FOUND);

    let thumbnail_response = router
        .oneshot(get_auth("/api/attachments/999/thumbnail", &viewer))
        .await
        .unwrap();
    assert_eq!(thumbnail_response.status(), StatusCode::NOT_FOUND);
}

/// A body over `MAX_ATTACHMENT_BYTES` but still under the router's
/// `DefaultBodyLimit` (spec §7: 25MB cap, one constant) reaches
/// `AttachmentsService::upload`'s own size check and is rejected as a
/// `422` `Validation` error - the same "service-layer limit, not just a
/// transport-layer one" shape `banto_attachments`'s own crate tests
/// exercise directly (`upload_rejects_bytes_over_the_max_size`).
#[tokio::test]
async fn oversized_attachment_upload_is_rejected_as_validation() {
    let (router, _dir, _admin, editor, _viewer) = router_with_role_tokens_and_backup().await;
    let bytes = vec![0u8; MAX_ATTACHMENT_BYTES + 1];

    let response = router
        .oneshot(post_bytes_auth(
            "/api/attachments?resource=items&resourceId=1&fileName=huge.bin",
            &editor,
            bytes,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let json = body_json(response).await;
    assert_eq!(json["kind"], "validation");
}

/// A body beyond even the router's `DefaultBodyLimit` (attachments-plan §3.5: cap +
/// [`ATTACHMENT_BODY_LIMIT_SLACK_BYTES`] slack) never reaches the
/// handler at all - axum itself rejects it with `413 Payload Too Large`,
/// the transport-layer counterpart to the service-layer `422` above.
#[tokio::test]
async fn attachment_upload_beyond_the_body_limit_is_rejected_with_413() {
    let (router, _dir, _admin, editor, _viewer) = router_with_role_tokens_and_backup().await;
    let bytes = vec![0u8; MAX_ATTACHMENT_BYTES + ATTACHMENT_BODY_LIMIT_SLACK_BYTES + 1];

    let response = router
        .oneshot(post_bytes_auth(
            "/api/attachments?resource=items&resourceId=1&fileName=huge.bin",
            &editor,
            bytes,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

/// Upload/delete each record exactly one audit entry (attachments-plan §3.5:
/// `action: "create"`/`"delete"`, `resource: "attachments"`, detail
/// `{fileName,sizeBytes,parentResource,parentId}`) - same "once the
/// service call has already succeeded" convention as `items`/`backups`.
#[tokio::test]
async fn attachment_upload_and_delete_are_recorded_in_the_audit_log() {
    let (router, _dir, admin, editor, _viewer) = router_with_role_tokens_and_backup().await;

    let upload_response = router
        .clone()
        .oneshot(post_bytes_auth(
            "/api/attachments?resource=items&resourceId=7&fileName=photo.bin",
            &editor,
            b"binary".to_vec(),
        ))
        .await
        .unwrap();
    let id = body_json(upload_response).await["id"].as_i64().unwrap();

    router
        .clone()
        .oneshot(delete_auth(&format!("/api/attachments/{id}"), &editor))
        .await
        .unwrap();

    let audit_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(audit_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();

    let create_entry = rows
        .iter()
        .find(|r| r["action"] == "create" && r["resource"] == "attachments")
        .unwrap_or_else(|| panic!("expected a create entry, got {rows:?}"));
    assert_eq!(create_entry["actorUsername"], "editor");
    let create_detail: serde_json::Value = serde_json::from_str(
        create_entry["detail"]
            .as_str()
            .expect("detail should be set"),
    )
    .unwrap();
    assert_eq!(create_detail["fileName"], "photo.bin");
    assert_eq!(create_detail["parentResource"], "items");
    assert_eq!(create_detail["parentId"], "7");

    let delete_entry = rows
        .iter()
        .find(|r| r["action"] == "delete" && r["resource"] == "attachments")
        .unwrap_or_else(|| panic!("expected a delete entry, got {rows:?}"));
    let delete_detail: serde_json::Value = serde_json::from_str(
        delete_entry["detail"]
            .as_str()
            .expect("detail should be set"),
    )
    .unwrap();
    assert_eq!(delete_detail["fileName"], "photo.bin");

    let history_response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!({
                "filters": [
                    { "field": "recordResource", "op": "eq", "value": "items" },
                    { "field": "recordId", "op": "eq", "value": "7" }
                ]
            }),
        ))
        .await
        .unwrap();
    let history = body_json(history_response).await;
    assert_eq!(history["totalCount"], 2);
    assert!(history["rows"]
        .as_array()
        .unwrap()
        .iter()
        .all(|row| row["resource"] == "attachments"));
}

/// Upload/delete each broadcast `ServerEvent::ResourceChanged { resource:
/// "attachments" }` (spec §3.5) - `AttachmentsService` itself has no
/// `ServerEvent` awareness (see this module's doc comment), so this
/// checks the handler-level wiring directly, mirroring `items`'s own
/// `update_via_rest_is_observable_on_the_event_channel`.
#[tokio::test]
async fn attachment_upload_and_delete_are_observable_on_the_event_channel() {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, mut rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone());
    items
        .create(ItemInput {
            name: "attachment parent".into(),
            price: 1,
            stock: 1,
            version: None,
        })
        .await
        .expect("seed item 1");
    let items = items.with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let dir = tempdir().expect("tempdir");
    let attachments = AttachmentsService::new(pool.clone(), dir.path().join("attachments"));
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);
    let auth = demo_auth();
    let token = auth.login("admin", "admin").await.unwrap();
    let services = Services {
        items,
        users,
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    let router = api_router(services, auth, tx);

    let upload_response = router
        .clone()
        .oneshot(post_bytes_auth(
            "/api/attachments?resource=items&resourceId=1&fileName=note.txt",
            &token,
            b"hello".to_vec(),
        ))
        .await
        .unwrap();
    assert_eq!(upload_response.status(), StatusCode::OK);
    rx.try_recv().expect("upload should emit an event");
    let id = body_json(upload_response).await["id"].as_i64().unwrap();

    router
        .oneshot(delete_auth(&format!("/api/attachments/{id}"), &token))
        .await
        .unwrap();
    let event = rx.try_recv().expect("delete should emit an event");
    assert!(
        matches!(event, ServerEvent::ResourceChanged { resource } if resource == "attachments")
    );
}

/// Issue #285: when only the `has_thumbnail` flag update fails (injected via a
/// SQLite trigger), the body and metadata are already stored, so the upload
/// still answers 200 with `hasThumbnail: false` AND reaches the success audit
/// entry and the change notification (the Tauri command has the mirror test).
#[tokio::test]
async fn attachment_upload_survives_a_thumbnail_flag_update_failure_with_audit_and_event() {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, mut rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone());
    items
        .create(ItemInput {
            name: "attachment parent".into(),
            price: 1,
            stock: 1,
            version: None,
        })
        .await
        .expect("seed item 1");
    let items = items.with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let dir = tempdir().expect("tempdir");
    let attachments = AttachmentsService::new(pool.clone(), dir.path().join("attachments"));
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool.clone());
    let auth = demo_auth();
    let token = auth.login("admin", "admin").await.unwrap();
    sqlx::query(
        "CREATE TRIGGER fail_thumb BEFORE UPDATE OF has_thumbnail ON attachments          BEGIN SELECT RAISE(ABORT, 'injected'); END",
    )
    .execute(pool.as_sqlite().expect("sqlite"))
    .await
    .expect("create trigger");
    let services = Services {
        items,
        users,
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    let router = api_router(services, auth, tx);

    // 1x1 PNG: decodable, so a thumbnail IS generated before the flag update
    // is attempted.
    let png: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x64,
        0x60, 0xF8, 0xCF, 0x50, 0x0F, 0x00, 0x02, 0x87, 0x01, 0x80, 0xEB, 0x47, 0xBA, 0x92, 0x00,
        0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let response = router
        .clone()
        .oneshot(post_bytes_auth(
            "/api/attachments?resource=items&resourceId=1&fileName=p.png",
            &token,
            png.clone(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let created = body_json(response).await;
    assert_eq!(created["mime"], "image/png");
    assert_eq!(created["hasThumbnail"], false);
    let id = created["id"].as_i64().unwrap();

    let event = rx.try_recv().expect("upload should emit an event");
    assert!(
        matches!(event, ServerEvent::ResourceChanged { resource } if resource == "attachments")
    );

    let download = router
        .clone()
        .oneshot(get_auth(&format!("/api/attachments/{id}/download"), &token))
        .await
        .unwrap();
    assert_eq!(body_bytes(download).await, png);

    let audit_response = router
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &token,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(audit_response).await["rows"].clone();
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .any(|r| r["action"] == "create"
                && r["resource"] == "attachments"
                && r["result"] == "ok"),
        "expected a successful create audit entry, got {rows:?}"
    );
}

/// `id` of the account `username`, read as `admin`.
async fn user_id_via_rest(router: &Router, admin: &str, username: &str) -> i64 {
    let response = router
        .clone()
        .oneshot(get_auth("/api/users", admin))
        .await
        .unwrap();
    let users = body_json(response).await;
    users
        .as_array()
        .unwrap()
        .iter()
        .find(|user| user["username"] == username)
        .unwrap_or_else(|| panic!("no account {username} in {users}"))["id"]
        .as_i64()
        .unwrap()
}

/// Issue #793 S2 (the attachments twin of
/// `a_restore_upload_is_refused_when_its_admin_is_deleted_while_the_upload_is_open`):
/// an editor demoted to `viewer` while its upload is open does not get the
/// file stored by finishing the upload. A role change ends the account's
/// sessions (Issue #204), so the refusal is `401`. Before the fix the file
/// was stored (200).
#[tokio::test]
async fn an_attachment_upload_is_refused_when_its_editor_is_demoted_while_the_upload_is_open() {
    let (router, _dir, manager, editor, _viewer) = router_with_role_tokens_and_backup().await;
    let editor_id = user_id_via_rest(&router, &manager, "editor").await;
    let path = "/api/attachments?resource=items&resourceId=42&fileName=notes.txt";

    // Control first: a held upload by the (still) editor is stored, and
    // audited to the editor.
    let (request, waiting, release) = held_upload(path, &editor, b"hello ".to_vec(), b"a".to_vec());
    let upload = tokio::spawn(router.clone().oneshot(request));
    waiting.await.expect("the handler is reading the body");
    release.send(()).unwrap();
    let response = upload.await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let stored = body_json(response).await;
    assert_eq!(stored["createdBy"], "editor");
    assert_eq!(stored["sizeBytes"], 7);

    // The editor opens another upload: the guards pass, the handler waits.
    let (request, waiting, release) = held_upload(path, &editor, b"hello ".to_vec(), b"b".to_vec());
    let upload = tokio::spawn(router.clone().oneshot(request));
    waiting.await.expect("the handler is reading the body");

    // Meanwhile an admin demotes the account.
    let demoted = router
        .clone()
        .oneshot(put_json(
            &format!("/api/users/{editor_id}"),
            &manager,
            json!({ "displayName": "編集者", "role": "viewer" }),
        ))
        .await
        .unwrap();
    assert_eq!(demoted.status(), StatusCode::OK);

    // The upload finishes: refused, and only the first file is there.
    release.send(()).unwrap();
    let response = upload.await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let list = router
        .clone()
        .oneshot(post_json_auth(
            "/api/attachments/list",
            &manager,
            json!({ "resource": "items", "resourceId": "42" }),
        ))
        .await
        .unwrap();
    let listed = body_json(list).await;
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    let rows = audit_rows_as(&router, &manager).await;
    let creates: Vec<_> = rows
        .iter()
        .filter(|r| r["action"] == "create" && r["resource"] == "attachments")
        .collect();
    assert_eq!(
        creates.len(),
        1,
        "only the stored file is audited: {rows:?}"
    );
    assert_eq!(creates[0]["actorUsername"], "editor");
    assert_eq!(creates[0]["actorRole"], "editor");
}

// --- Issue #1129: the parent rule on the read and delete routes --------------

use crate::attachment_wiring::{with_attachment_refusal_for_tests, AttachmentAccess};

fn refuse_item_42(_access: AttachmentAccess, resource: &str, resource_id: &str) -> bool {
    resource == "items" && resource_id == "42"
}

/// Uploads a 1x1 PNG (so a thumbnail exists) to `items/{resource_id}` as
/// `editor` and returns the attachment id.
async fn upload_png_for_item(router: &Router, editor: &str, resource_id: &str) -> i64 {
    let png: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x10,
        0x50, 0x30, 0xF8, 0x0F, 0x00, 0x02, 0x04, 0x01, 0x60, 0x52, 0xE2, 0xA9, 0x61, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let response = router
        .clone()
        .oneshot(post_bytes_auth(
            &format!("/api/attachments?resource=items&resourceId={resource_id}&fileName=p.png"),
            editor,
            png,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let created = body_json(response).await;
    assert_eq!(created["hasThumbnail"], true);
    created["id"].as_i64().unwrap()
}

/// When the parent rule refuses a read (`attachment_wiring::
/// authorize_attachment_read` - injected here, the template's hook allows
/// everything), all three read routes answer as if nothing were there: the
/// list is empty and download / thumbnail are the `404` of an id that does
/// not exist. Another parent's attachments are served as before.
#[tokio::test]
async fn read_routes_hide_attachments_whose_parent_the_rule_refuses() {
    let (router, _dir, _admin, editor, viewer) = router_with_role_tokens_and_backup().await;
    let hidden = upload_png_for_item(&router, &editor, "42").await;
    let visible = upload_png_for_item(&router, &editor, "7").await;

    // Template default: every route serves both.
    for id in [hidden, visible] {
        for route in ["download", "thumbnail"] {
            let response = router
                .clone()
                .oneshot(get_auth(&format!("/api/attachments/{id}/{route}"), &viewer))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{route} of {id}");
        }
    }

    with_attachment_refusal_for_tests(refuse_item_42, async {
        let list = router
            .clone()
            .oneshot(post_json_auth(
                "/api/attachments/list",
                &viewer,
                json!({ "resource": "items", "resourceId": "42" }),
            ))
            .await
            .unwrap();
        assert_eq!(list.status(), StatusCode::OK);
        assert_eq!(body_json(list).await, json!([]));

        for route in ["download", "thumbnail"] {
            let refused = router
                .clone()
                .oneshot(get_auth(
                    &format!("/api/attachments/{hidden}/{route}"),
                    &viewer,
                ))
                .await
                .unwrap();
            assert_eq!(refused.status(), StatusCode::NOT_FOUND, "{route}");
            let refused_body = body_json(refused).await.to_string();

            // Byte-for-byte the answer of an id that does not exist (ids aside).
            let missing = router
                .clone()
                .oneshot(get_auth(
                    &format!("/api/attachments/999999/{route}"),
                    &viewer,
                ))
                .await
                .unwrap();
            assert_eq!(missing.status(), StatusCode::NOT_FOUND);
            let missing_body = body_json(missing).await.to_string();
            assert_eq!(
                refused_body.replace(&hidden.to_string(), "ID"),
                missing_body.replace("999999", "ID"),
                "{route}: a refusal must not differ from a missing id"
            );

            let served = router
                .clone()
                .oneshot(get_auth(
                    &format!("/api/attachments/{visible}/{route}"),
                    &viewer,
                ))
                .await
                .unwrap();
            assert_eq!(served.status(), StatusCode::OK, "{route} of another parent");
        }

        let other_list = router
            .clone()
            .oneshot(post_json_auth(
                "/api/attachments/list",
                &viewer,
                json!({ "resource": "items", "resourceId": "7" }),
            ))
            .await
            .unwrap();
        assert_eq!(body_json(other_list).await.as_array().unwrap().len(), 1);
    })
    .await;
}

/// When the parent rule refuses a delete, `DELETE /api/attachments/{id}`
/// answers the `404` of a missing id, deletes nothing, and leaves a `denied`
/// audit row (no `delete` row).
#[tokio::test]
async fn delete_route_refuses_an_attachment_whose_parent_the_rule_refuses() {
    let (router, _dir, admin, editor, viewer) = router_with_role_tokens_and_backup().await;
    let guarded = upload_png_for_item(&router, &editor, "42").await;
    let other = upload_png_for_item(&router, &editor, "7").await;

    with_attachment_refusal_for_tests(refuse_item_42, async {
        let refused = router
            .clone()
            .oneshot(delete_auth(&format!("/api/attachments/{guarded}"), &editor))
            .await
            .unwrap();
        assert_eq!(refused.status(), StatusCode::NOT_FOUND);
        let refused_body = body_json(refused).await.to_string();
        let missing = router
            .clone()
            .oneshot(delete_auth("/api/attachments/999999", &editor))
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            refused_body.replace(&guarded.to_string(), "ID"),
            body_json(missing).await.to_string().replace("999999", "ID"),
        );

        let allowed = router
            .clone()
            .oneshot(delete_auth(&format!("/api/attachments/{other}"), &editor))
            .await
            .unwrap();
        assert_eq!(allowed.status(), StatusCode::NO_CONTENT);
    })
    .await;

    // Still there once the rule allows again.
    let still = router
        .clone()
        .oneshot(get_auth(
            &format!("/api/attachments/{guarded}/download"),
            &viewer,
        ))
        .await
        .unwrap();
    assert_eq!(still.status(), StatusCode::OK);

    let audit_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(audit_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    let denied: Vec<_> = rows
        .iter()
        .filter(|r| r["resource"] == "attachments" && r["action"] == "denied")
        .collect();
    assert_eq!(denied.len(), 1, "{rows:?}");
    assert_eq!(denied[0]["actorUsername"], "editor");
    assert_eq!(denied[0]["result"], "denied");
    let detail: serde_json::Value =
        serde_json::from_str(denied[0]["detail"].as_str().expect("detail")).unwrap();
    assert_eq!(
        detail,
        json!({ "attachmentId": guarded.to_string(), "reason": "parent" })
    );
    let deleted: Vec<_> = rows
        .iter()
        .filter(|r| r["resource"] == "attachments" && r["action"] == "delete")
        .collect();
    assert_eq!(deleted.len(), 1, "only the allowed delete is recorded");
    assert_eq!(deleted[0]["entityId"], other.to_string());
}

fn refuse_uploading_to_item_42(
    access: AttachmentAccess,
    resource: &str,
    resource_id: &str,
) -> bool {
    access == AttachmentAccess::Upload && resource == "items" && resource_id == "42"
}

/// When the parent rule refuses an upload (`attachment_wiring::
/// authorize_attachment_upload` - injected here, the template's hook allows
/// everything), `POST /api/attachments` by the same `editor` answers the `404`
/// of a parent that does not exist, stores nothing and leaves a `denied`
/// audit row (no `create` row). Another parent takes the upload as before.
#[tokio::test]
async fn upload_route_refuses_a_parent_the_rule_refuses() {
    let (router, _dir, admin, editor, viewer) = router_with_role_tokens_and_backup().await;
    let upload = |resource_id: &'static str| {
        router.clone().oneshot(post_bytes_auth(
            &format!("/api/attachments?resource=items&resourceId={resource_id}&fileName=n.txt"),
            &editor,
            b"hello attachment".to_vec(),
        ))
    };

    let allowed_id = with_attachment_refusal_for_tests(refuse_uploading_to_item_42, async {
        let refused = upload("42").await.unwrap();
        assert_eq!(refused.status(), StatusCode::NOT_FOUND);
        let refused_body = body_json(refused).await.to_string();
        // Byte-for-byte the answer of a parent that does not exist (ids aside).
        let missing = upload("999999").await.unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            refused_body.replace("42", "ID"),
            body_json(missing).await.to_string().replace("999999", "ID"),
            "a refusal must not differ from a missing parent"
        );

        let allowed = upload("7").await.unwrap();
        assert_eq!(allowed.status(), StatusCode::OK, "another parent");
        body_json(allowed).await["id"].as_i64().unwrap()
    })
    .await;

    // Nothing was stored for the refused parent.
    let list = router
        .clone()
        .oneshot(post_json_auth(
            "/api/attachments/list",
            &viewer,
            json!({ "resource": "items", "resourceId": "42" }),
        ))
        .await
        .unwrap();
    assert_eq!(body_json(list).await, json!([]));

    let audit_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/audit-log/list",
            &admin,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    let rows = body_json(audit_response).await["rows"].clone();
    let rows = rows.as_array().unwrap();
    let denied: Vec<_> = rows
        .iter()
        .filter(|r| r["resource"] == "attachments" && r["action"] == "denied")
        .collect();
    assert_eq!(denied.len(), 1, "{rows:?}");
    assert_eq!(denied[0]["actorUsername"], "editor");
    assert_eq!(denied[0]["result"], "denied");
    let detail: serde_json::Value =
        serde_json::from_str(denied[0]["detail"].as_str().expect("detail")).unwrap();
    assert_eq!(
        detail,
        json!({ "resource": "items", "resourceId": "42", "reason": "parent" })
    );
    let created: Vec<_> = rows
        .iter()
        .filter(|r| r["resource"] == "attachments" && r["action"] == "create")
        .collect();
    assert_eq!(created.len(), 1, "only the allowed upload is recorded");
    assert_eq!(created[0]["entityId"], allowed_id.to_string());

    // Template default (no injected refusal): the same editor attaches to 42.
    let by_default = upload("42").await.unwrap();
    assert_eq!(by_default.status(), StatusCode::OK);
}

/// Issue #1331: a creation that fails deletes nothing. (Here a row whose
/// file is missing fails it, so it lives with the attachment tests.)
#[tokio::test]
async fn a_failed_backup_deletes_no_older_backup() {
    let (router, dir, admin, _editor, _viewer) = router_with_role_tokens_and_backup().await;
    let create = || post_bytes_auth("/api/backups", &admin, Vec::new());
    for _ in 0..2 {
        let response = router.clone().oneshot(create()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
    let pool = banto_storage::connect_sqlite(&dir.path().join("admin-template.sqlite3"))
        .await
        .unwrap();
    for sql in [
        "INSERT INTO settings (key, value) VALUES ('backup.keep_count', '1')",
        "INSERT INTO attachments (resource, resource_id, file_name, mime, size_bytes, sha256, \
         created_at) VALUES ('items', '1', 'a', 'image/png', 1, 'missing', '')",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let response = router.clone().oneshot(create()).await.unwrap();
    assert_ne!(response.status(), StatusCode::OK);
    let list = router
        .clone()
        .oneshot(get_auth("/api/backups", &admin))
        .await
        .unwrap();
    assert_eq!(body_json(list).await.as_array().unwrap().len(), 2);
}

/// Issue #1361 (design T6): an item that goes to the trash keeps its
/// attachments - single and bulk delete alike - so a restore brings it back
/// with them; a service without the trash sweeps them as before.
#[tokio::test]
async fn attachments_stay_while_their_item_is_in_the_trash() {
    for with_trash in [true, false] {
        let t = items_trash_router(with_trash).await;
        let pool = t.db.as_sqlite().unwrap();
        let single = create_item_via_rest(&t.router, &t.editor, "Single").await;
        let bulk = create_item_via_rest(&t.router, &t.editor, "Bulk").await;
        for id in [single, bulk] {
            sqlx::query(
                "INSERT INTO attachments \
                 (resource, resource_id, file_name, mime, size_bytes, sha256, created_at) \
                 VALUES ('items', ?, 'a.txt', 'text/plain', 1, 'x', '2026-12-30T00:00:00Z')",
            )
            .bind(id.to_string())
            .execute(pool)
            .await
            .unwrap();
        }

        let response = t
            .router
            .clone()
            .oneshot(delete_auth(&format!("/api/items/{single}"), &t.editor))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let (status, _) = t
            .call(post_json_auth(
                "/api/items/bulk-delete",
                &t.editor,
                json!({ "kind": "ids", "items": [{ "id": bulk }] }),
            ))
            .await;
        assert_eq!(status, StatusCode::OK);

        let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attachments")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(
            left,
            if with_trash { 2 } else { 0 },
            "with_trash: {with_trash}"
        );
        for action in ["delete", "bulk_delete"] {
            let detail: serde_json::Value =
                serde_json::from_str(t.audit_rows(action).await[0].detail.as_deref().unwrap())
                    .unwrap();
            let removed = detail.get("attachmentsRemoved");
            if with_trash {
                assert_eq!(removed, None, "{action}: {detail}");
            } else {
                assert_eq!(removed, Some(&json!(1)), "{action}: {detail}");
            }
        }
    }
}

/// Issue #1361 (design §7): the `items` routes over a service that uses the
/// trash, next to the attachment routes on a real directory - what
/// `api_router` wires, without the rest.
struct TrashAttachments {
    router: Router,
    items: ItemsService,
    db: banto_storage::Db,
    audit: AuditLogService,
    files: PathBuf,
    _dir: tempfile::TempDir,
    editor: String,
    viewer: String,
}

async fn trash_attachments_router() -> TrashAttachments {
    use banto_server::routes::machine_tokens::MachineTokens;
    let db = migrate_memory().await.unwrap();
    let settings = SettingsService::new(db.clone());
    let audit = AuditLogService::new(db.clone());
    let auth = demo_auth();
    let session = |id: &str, role: &str| Identity {
        id: id.into(),
        name: id.into(),
        role: role.into(),
        account_id: None,
    };
    let editor = auth.issue_token(session("eve", "editor"));
    let viewer = auth.issue_token(session("vic", "viewer"));
    let (events, _rx) = broadcast::channel(16);
    let items = ItemsService::new(db.clone()).with_trash();
    let dir = tempdir().expect("tempdir");
    let files = dir.path().join("attachments");
    let attachments = AttachmentsService::new(db.clone(), files.clone());
    let parents = crate::attachment_wiring::AttachmentParents::new(
        items.clone(),
        AppResources::new(&db, &events),
    );
    let router = items_router(
        items.clone(),
        MachineTokens::new(&settings, true),
        audit.clone(),
        auth.clone(),
        attachments.clone(),
    )
    .merge(attachments_router(
        attachments,
        parents,
        audit.clone(),
        auth,
        events,
    ));
    TrashAttachments {
        router,
        items,
        db,
        audit,
        files,
        _dir: dir,
        editor,
        viewer,
    }
}

impl TrashAttachments {
    async fn call(&self, request: HttpRequest<Body>) -> (StatusCode, serde_json::Value) {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = body_bytes(response).await;
        let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
        (status, body)
    }

    async fn list(&self, item: i64) -> (StatusCode, serde_json::Value) {
        self.call(post_json_auth(
            "/api/attachments/list",
            &self.viewer,
            json!({ "resource": "items", "resourceId": item.to_string() }),
        ))
        .await
    }

    /// `DELETE /api/items/{id}`: the trash id.
    async fn trash(&self, item: i64) -> i64 {
        let response = self
            .router
            .clone()
            .oneshot(delete_auth(&format!("/api/items/{item}"), &self.editor))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        response.headers()["x-banto-trash-id"]
            .to_str()
            .unwrap()
            .parse()
            .unwrap()
    }

    /// The audit rows about attachments: `(action, result)`.
    async fn attachment_audit(&self) -> Vec<(String, String)> {
        let rows = self.audit.list(ListParams::default()).await.unwrap().rows;
        rows.into_iter()
            .filter(|row| row.resource == "attachments")
            .map(|row| (row.action, row.result))
            .collect()
    }

    /// The ids of every stored attachment row, ascending.
    async fn stored(&self) -> Vec<i64> {
        sqlx::query_scalar("SELECT id FROM attachments ORDER BY id")
            .fetch_all(self.db.as_sqlite().unwrap())
            .await
            .unwrap()
    }
}

/// Issue #1361 (design §7): while an item is in the trash, its attachments
/// are not listed, not downloadable (body, thumbnail) and not deletable - each
/// answered exactly like an attachment that does not exist, with nothing in
/// the audit log - and they are kept: restoring the item brings them back.
#[tokio::test]
async fn rest_attachments_of_an_item_in_the_trash_answer_like_missing_ones_until_restored() {
    let t = trash_attachments_router().await;
    let gone = create_item_via_rest(&t.router, &t.editor, "Gone").await;
    let stays = create_item_via_rest(&t.router, &t.editor, "Stays").await;
    let picture = upload_png_for_item(&t.router, &t.editor, &gone.to_string()).await;
    let other = upload_png_for_item(&t.router, &t.editor, &stays.to_string()).await;
    let audit_before = t.attachment_audit().await;
    assert_eq!(audit_before.len(), 2, "{audit_before:?}");

    let trash_id = t.trash(gone).await;

    let (status, listed) = t.list(gone).await;
    assert_eq!((status, listed), (StatusCode::OK, json!([])));
    // An id no attachment ever had: the answer to compare with.
    let unused = 987_654_i64;
    let as_missing = |mut body: serde_json::Value| {
        assert_eq!(body["id"], unused.to_string());
        body["id"] = json!(picture.to_string());
        body
    };
    for (name, request) in [
        ("download", get_auth as fn(&str, &str) -> HttpRequest<Body>),
        ("thumbnail", get_auth),
    ] {
        let (status, body) = t
            .call(request(
                &format!("/api/attachments/{picture}/{name}"),
                &t.viewer,
            ))
            .await;
        let (missing_status, missing) = t
            .call(request(
                &format!("/api/attachments/{unused}/{name}"),
                &t.viewer,
            ))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{name}");
        assert_eq!(missing_status, StatusCode::NOT_FOUND, "{name}");
        assert_eq!(body, as_missing(missing), "{name}");
    }
    let (status, body) = t
        .call(delete_auth(
            &format!("/api/attachments/{picture}"),
            &t.editor,
        ))
        .await;
    let (_, missing) = t
        .call(delete_auth(
            &format!("/api/attachments/{unused}"),
            &t.editor,
        ))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, as_missing(missing));
    // Kept, and nothing recorded: neither a `delete` nor a `denied`.
    assert_eq!(t.stored().await, [picture, other]);
    assert!(t.files.join(picture.to_string()).exists());
    assert_eq!(t.attachment_audit().await, audit_before);

    // The other item's attachment is not affected.
    let (_, listed) = t.list(stays).await;
    assert_eq!(listed.as_array().unwrap().len(), 1);
    let (status, _) = t
        .call(get_auth(
            &format!("/api/attachments/{other}/download"),
            &t.viewer,
        ))
        .await;
    assert_eq!(status, StatusCode::OK);

    // Restored: listed, readable and deletable again.
    let (status, _) = t
        .call(post_json_auth(
            "/api/items/restore",
            &t.editor,
            json!({ "trashIds": [trash_id] }),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, listed) = t.list(gone).await;
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["id"], picture);
    for name in ["download", "thumbnail"] {
        let (status, _) = t
            .call(get_auth(
                &format!("/api/attachments/{picture}/{name}"),
                &t.viewer,
            ))
            .await;
        assert_eq!(status, StatusCode::OK, "{name}");
    }

    // Being purged counts as in the trash.
    let trash_id = t.trash(gone).await;
    banto_admin_services::trash::TrashService::new(t.db.clone())
        .begin_purge(&[trash_id], std::time::SystemTime::now())
        .await
        .unwrap();
    let (status, listed) = t.list(gone).await;
    assert_eq!((status, listed), (StatusCode::OK, json!([])));
    for request in [
        get_auth(&format!("/api/attachments/{picture}/download"), &t.viewer),
        get_auth(&format!("/api/attachments/{picture}/thumbnail"), &t.viewer),
        delete_auth(&format!("/api/attachments/{picture}"), &t.editor),
    ] {
        let (status, _) = t.call(request).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    assert_eq!(t.stored().await, [picture, other]);
    assert_eq!(t.attachment_audit().await, audit_before);
}

/// Issue #1361 (design §7): an upload whose item goes to the trash after the
/// first check and before the second look answers the `404` of a parent that
/// does not exist, leaves no row and no file, and records neither a `create`
/// nor a `denied`.
#[tokio::test]
async fn rest_an_upload_is_taken_back_when_its_item_goes_to_the_trash_meanwhile() {
    use crate::attachment_wiring::{with_before_upload_recheck_for_tests, BeforeUploadRecheck};
    let t = trash_attachments_router().await;
    let item = create_item_via_rest(&t.router, &t.editor, "Racing").await;
    let upload = |item: i64| {
        post_bytes_auth(
            &format!("/api/attachments?resource=items&resourceId={item}&fileName=a.txt"),
            &t.editor,
            b"racing".to_vec(),
        )
    };
    let items = t.items.clone();
    let interrupt: BeforeUploadRecheck = std::sync::Arc::new(move |meta| {
        let items = items.clone();
        Box::pin(async move {
            items
                .delete_as(meta.resource_id.parse().unwrap(), None, Some("someone"))
                .await
                .unwrap();
        })
    });
    let (status, body) =
        with_before_upload_recheck_for_tests(interrupt, t.call(upload(item))).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(t.items.get(item).await.is_err(), "the interruption ran");

    // The same answer as an upload to an item that never existed.
    let unused = 987_654_i64;
    let (missing_status, mut missing) = t.call(upload(unused)).await;
    assert_eq!(missing_status, StatusCode::NOT_FOUND);
    assert_eq!(missing["id"], unused.to_string());
    missing["id"] = json!(item.to_string());
    assert_eq!(body, missing);

    assert!(t.stored().await.is_empty());
    let left: Vec<_> = match std::fs::read_dir(&t.files) {
        Ok(entries) => entries.map(|entry| entry.unwrap().file_name()).collect(),
        Err(_) => Vec::new(),
    };
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(t.attachment_audit().await, []);
}

// --- end M20 attachments -----------------------------------------------------
//
// `scripts/scaffold.mjs`'s attachments remover cuts the block above BETWEEN
// these two markers (it used to cut "to EOF", which silently took every
// section appended after it - the 閲覧公開 suite below was the first casualty).
// Keep any new section strictly outside the pair.

// --- Grant sessions (credential-less issuance, ADR-0017) -------------------
//
// Viewer-public (`docs/design/viewer-public-plan.md` §5 / ADR-0012) is the first
// grant kind; a derived app's commissioning mode is the second. The security
// property under test is that `POST /api/auth/grant/{kind}` is the ONLY thing
// a kind's condition unlocks: the token it hands out is an ordinary session
// of the spec's fixed identity, so every existing guard (`require_auth`,
// `RoleGuard`, the audit trail) applies to it unchanged, and there is no path
// from a viewer grant to a write.

/// Router + the service handles the 閲覧公開 tests need to set up and assert:
/// `SettingsService` to flip `server.viewer_public` (the grant condition
/// re-reads it live, so this works after the router is already built),
/// `AuditLogService` to assert on `denied` entries without needing an admin
/// token, and `UsersService` to prove no `public` account row is ever created.
///
/// `server.enabled` stays `false` - this router is driven through
/// `tower::oneshot`, never an actual socket, and `set_server_config`'s
/// exclusivity guard only looks at `enabled` (see that method's
/// `viewer_public_can_be_enabled_while_lan_access_is_off` test).
async fn router_with_viewer_public(
    viewer_public: bool,
) -> (Router, SettingsService, AuditLogService, UsersService) {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, _rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    // Not `reserved_users`: `real_public_accounts_keep_identity_and_password_ownership`
    // needs an ACCOUNT named `public` next to the grant - what only a
    // database that predates the reservation holds (ADR-0034 §4; the real
    // wiring refuses to create it and stops the startup on finding it).
    let users = UsersService::new(pool.clone());
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);

    settings
        .set_server_config(&crate::settings::ServerSettings {
            viewer_public,
            ..crate::settings::ServerSettings::default()
        })
        .await
        .expect("seed server config");

    let auth = AuthState::new(
        audited_credential_verifier(users.clone(), audit.clone()),
        SessionValidation::lookup(banto_server::routes::user_session_lookup(users.clone())),
    );
    let services = Services {
        items,
        users: users.clone(),
        settings: settings.clone(),
        audit: audit.clone(),
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    (api_router(services, auth, tx), settings, audit, users)
}

fn post_empty(path: &str) -> HttpRequest<Body> {
    HttpRequest::post(path)
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .body(Body::empty())
        .unwrap()
}

/// `post_empty` with a known peer (`ConnectInfo`, as `BoundServer::serve`
/// supplies it; `tower::oneshot` alone has none).
fn post_empty_from(path: &str, peer: std::net::SocketAddr) -> HttpRequest<Body> {
    let mut req = post_empty(path);
    req.extensions_mut()
        .insert(axum::extract::ConnectInfo(peer));
    req
}

fn get_from(path: &str, peer: std::net::SocketAddr) -> HttpRequest<Body> {
    let mut req = get(path);
    req.extensions_mut()
        .insert(axum::extract::ConnectInfo(peer));
    req
}

const LOOPBACK_PEER: std::net::SocketAddr =
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 51000);
const LAN_PEER: std::net::SocketAddr = std::net::SocketAddr::new(
    std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 10, 20)),
    51000,
);

/// Mint a viewer-public grant through the real route, asserting the wire
/// shape on the way (`{success:true, token}`).
async fn public_viewer_token(router: &Router) -> String {
    let response = router
        .clone()
        .oneshot(post_empty("/api/auth/grant/publicViewer"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json = body_json(response).await;
    assert_eq!(json["success"], true);
    json["token"].as_str().expect("token").to_string()
}

#[tokio::test]
async fn public_viewer_grant_is_forbidden_while_viewer_public_is_off() {
    let (router, _settings, _audit, _users) = router_with_viewer_public(false).await;

    let response = router
        .oneshot(post_empty("/api/auth/grant/publicViewer"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_json(response).await["kind"], "forbidden");
}

#[tokio::test]
async fn public_viewer_grant_issues_a_token_when_viewer_public_is_on() {
    let (router, _settings, _audit, _users) = router_with_viewer_public(true).await;
    let token = public_viewer_token(&router).await;
    assert!(!token.is_empty());
}

#[tokio::test]
async fn grant_route_requires_the_client_header_and_knows_only_registered_kinds() {
    let (router, _settings, _audit, _users) = router_with_viewer_public(true).await;

    // CSRF header (`banto_server::csrf`), like every `/api/*` route.
    let bare = router
        .clone()
        .oneshot(
            HttpRequest::post("/api/auth/grant/publicViewer")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bare.status(), StatusCode::FORBIDDEN);

    // Only the registered kind exists: an app kind the template does not
    // register, a reserved session kind and a malformed identifier are 404.
    for kind in ["commissioning", "account", "local", "public-viewer"] {
        let response = router
            .clone()
            .oneshot(post_empty(&format!("/api/auth/grant/{kind}")))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{kind}");
        assert_eq!(body_json(response).await["kind"], "not_found", "{kind}");
    }
    // The old viewer-public route is gone (v3.0.0): nothing is issued there.
    let old = router
        .oneshot(post_empty("/api/auth/public-viewer"))
        .await
        .unwrap();
    assert!(
        !old.status().is_success(),
        "the pre-v3 route must not issue anything: {}",
        old.status()
    );
}

#[tokio::test]
async fn public_viewer_gate_follows_the_setting_without_a_restart() {
    // The flag is read from `SettingsService` per request (the grant's
    // condition, not captured at router-build time), so flipping it in the
    // settings screen takes effect immediately on an already-running server.
    let (router, settings, _audit, _users) = router_with_viewer_public(false).await;
    assert_eq!(
        router
            .clone()
            .oneshot(post_empty("/api/auth/grant/publicViewer"))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    settings
        .set_server_config(&crate::settings::ServerSettings {
            viewer_public: true,
            ..crate::settings::ServerSettings::default()
        })
        .await
        .unwrap();

    public_viewer_token(&router).await;
}

/// ADR-0034 §1 / Issue #790: the app's REST wiring (`user_auth_state`) puts
/// the account's `users.account_uid` on `GET /api/auth/identity` as
/// `accountId`; `id` stays the username. A grant session (the public viewer)
/// has none.
#[tokio::test]
async fn identity_carries_the_account_id_of_an_account_and_none_for_a_grant() {
    let (router, _settings, audit, users) = router_with_viewer_public(true).await;
    let created = users
        .create_user("op790", "password123", "Op", Role::Editor)
        .await
        .unwrap();
    let stored = created.account_uid.clone().expect("an account has one");
    let auth = banto_server::routes::user_auth_state(users.clone(), audit.clone());
    let token = match auth
        .login_rate_limited(None, "op790", "password123", false)
        .await
    {
        banto_server::LoginOutcome::Success(token) => token,
        other => panic!("login failed: {other:?}"),
    };
    let identity = body_json(
        banto_server::auth_routes(auth)
            .oneshot(get_auth("/api/auth/identity", &token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(identity["id"], "op790");
    assert_eq!(identity["kind"], "account");
    assert_eq!(identity["accountId"], stored.as_str());

    let viewer = public_viewer_token(&router).await;
    let identity = body_json(
        router
            .clone()
            .oneshot(get_auth("/api/auth/identity", &viewer))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(identity["kind"], "publicViewer");
    assert!(identity.get("accountId").is_none(), "{identity}");
}

#[tokio::test]
async fn public_viewer_token_identifies_as_the_public_viewer_kind_and_passes_check() {
    let (router, _settings, _audit, _users) = router_with_viewer_public(true).await;
    let token = public_viewer_token(&router).await;

    let identity_response = router
        .clone()
        .oneshot(get_auth("/api/auth/identity", &token))
        .await
        .unwrap();
    assert_eq!(identity_response.status(), StatusCode::OK);
    let identity = body_json(identity_response).await;
    assert_eq!(identity["id"], "public");
    assert_eq!(identity["role"], "viewer");
    assert_eq!(identity["kind"], "publicViewer");
    assert!(identity.get("publicViewer").is_none(), "removed in v3.0.0");

    let check_response = router
        .oneshot(get_auth("/api/auth/check", &token))
        .await
        .unwrap();
    assert_eq!(check_response.status(), StatusCode::OK);
    assert_eq!(body_json(check_response).await, json!(true));
}

// [scaffold:items] begin (this scenario reads/writes `/api/items`; the other
// 閲覧公開 scenarios around it are resource-independent and stay)
#[tokio::test]
async fn public_viewer_token_can_read_items_but_not_write_them() {
    let (router, _settings, audit, _users) = router_with_viewer_public(true).await;
    let token = public_viewer_token(&router).await;

    // Reading is the whole point of 閲覧公開.
    let list_response = router
        .clone()
        .oneshot(post_json_auth(
            "/api/items/list",
            &token,
            json!(ListParams::default()),
        ))
        .await
        .unwrap();
    assert_eq!(list_response.status(), StatusCode::OK);

    // Writing goes through the SAME `RoleGuard` as any other viewer session.
    let create_response = router
        .oneshot(post_json_auth(
            "/api/items",
            &token,
            json!({ "name": "Widget", "price": 10, "stock": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(create_response.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_json(create_response).await["kind"], "forbidden");

    // ...and the denial is audited with actor `public` (spec M14 / ADR-0012:
    // issuance is not audited, but what a grant session TRIES to do is).
    let rows = audit.list(ListParams::default()).await.unwrap().rows;
    let denial = rows
        .iter()
        .find(|row| row.action == "denied" && row.resource == "items")
        .unwrap_or_else(|| panic!("expected a denied/items entry, got {rows:?}"));
    assert_eq!(denial.actor_username.as_deref(), Some("public"));
    assert_eq!(denial.actor_role.as_deref(), Some("viewer"));
    assert_eq!(denial.origin, "rest");
    assert_eq!(denial.result, "denied");

    // Issuance itself left no `login` entry behind.
    assert!(
        !rows.iter().any(|row| row.action == "login"),
        "minting a grant session must not be audited, got {rows:?}"
    );
}
// [scaffold:items] end

#[tokio::test]
async fn public_viewer_token_cannot_change_a_password_or_create_an_account() {
    let (router, _settings, _audit, users) = router_with_viewer_public(true).await;
    let token = public_viewer_token(&router).await;

    let response = router
        .oneshot(post_json_auth(
            "/api/auth/change-password",
            &token,
            json!({ "currentPassword": "whatever", "newPassword": "newpassword1" }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // And the failed attempt must not have conjured an account into existence.
    assert!(users.get_by_username("public").await.unwrap().is_none());
    assert!(
        !users.has_admin().await.unwrap(),
        "a grant session must never count as an administrator account"
    );
}

// #209 / conventions §10: provenance comes from issuance, never from the
// name. (v8.0.0 reserves the name - ADR-0034 §4 - but a session is still not
// judged by it: the account here stands for one that predates the reservation.)
#[tokio::test]
async fn real_public_accounts_keep_identity_and_password_ownership() {
    for role in [Role::Admin, Role::Viewer] {
        let (router, _settings, audit, users) = router_with_viewer_public(true).await;
        users
            .create_user("owner", "password123", "Owner", Role::Admin)
            .await
            .unwrap();
        users
            .create_user("public", "password123", "public", role)
            .await
            .unwrap();
        let login = router
            .clone()
            .oneshot(post_json(
                "/api/auth/login",
                json!({ "username": "public", "password": "password123", "remember": true }),
            ))
            .await
            .unwrap();
        let login = body_json(login).await;
        assert_eq!(login["success"], true);
        let real = login["token"].as_str().unwrap();
        let synthetic = public_viewer_token(&router).await;

        for _ in 0..2 {
            for (token, expected_kind) in [(real, "account"), (synthetic.as_str(), "publicViewer")]
            {
                let response = router
                    .clone()
                    .oneshot(get_auth("/api/auth/identity", token))
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                let identity = body_json(response).await;
                assert_eq!(identity["id"], "public");
                assert_eq!(identity["name"], "public");
                assert_eq!(identity["kind"], expected_kind);
                let expected_role = if expected_kind == "publicViewer" {
                    Role::Viewer
                } else {
                    role
                };
                assert_eq!(identity["role"], expected_role.as_str());
            }
        }

        // Even knowing the real account password cannot make a grant
        // session its owner. Denied audit must carry no secrets or row id.
        let denied = router
            .clone()
            .oneshot(post_json_auth(
                "/api/auth/change-password",
                &synthetic,
                json!({ "currentPassword": "password123", "newPassword": "newpassword1" }),
            ))
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        assert!(users
            .verify("public", "password123")
            .await
            .unwrap()
            .is_some());
        let entries = audit.list(ListParams::default()).await.unwrap();
        let denied = entries
            .rows
            .iter()
            .find(|entry| entry.action == "password_change" && entry.result == "denied")
            .expect("denied password change audit");
        assert_eq!(denied.actor_username.as_deref(), Some("public"));
        assert_eq!(denied.actor_role.as_deref(), Some("viewer"));
        assert_eq!(denied.entity_id, None);
        assert_eq!(denied.detail, None);
        assert_eq!(denied.origin, "rest");

        let changed = router
            .clone()
            .oneshot(post_json_auth(
                "/api/auth/change-password",
                real,
                json!({ "currentPassword": "password123", "newPassword": "newpassword1" }),
            ))
            .await
            .unwrap();
        assert_eq!(changed.status(), StatusCode::OK);
        assert!(users
            .verify("public", "newpassword1")
            .await
            .unwrap()
            .is_some());
    }
}

/// ADR-0034 §2 over REST (the desktop twin is
/// `the_builtin_row_and_reserved_names_are_protected_on_the_desktop`): the
/// built-in row is listed read-only, and an admin can neither update it, set
/// a password on it nor delete it. It cannot log in, and the attempt is
/// recorded like one for an account that does not exist (`login_failed`, no
/// actor id or kind). None of the refusals leaves a success row.
#[tokio::test]
async fn the_builtin_row_and_reserved_names_are_protected_over_rest() {
    let (router, _dir, manager, _editor, _viewer) = router_with_role_tokens_and_backup().await;
    let listed = body_json(
        router
            .clone()
            .oneshot(get_auth("/api/users", &manager))
            .await
            .unwrap(),
    )
    .await;
    let builtin = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["kind"] == "builtin")
        .unwrap_or_else(|| panic!("the built-in row is listed: {listed}"))
        .clone();
    assert_eq!(builtin["username"], "admin");
    let id = builtin["id"].as_i64().unwrap();

    let refused = [
        // Built here, not with `put_json_auth`: that helper lives in the
        // items block, which a scaffold preset cuts.
        HttpRequest::put(format!("/api/users/{id}"))
            .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
            .header("Authorization", format!("Bearer {manager}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({ "displayName": "renamed", "role": "viewer" }).to_string(),
            ))
            .unwrap(),
        post_json_auth(
            &format!("/api/users/{id}/reset-password"),
            &manager,
            json!({ "newPassword": "password123" }),
        ),
        delete_auth(&format!("/api/users/{id}"), &manager),
    ];
    for request in refused {
        let label = format!("{} {}", request.method(), request.uri());
        let response = router.clone().oneshot(request).await.unwrap();
        // An explicit refusal (403), not a server failure.
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{label}");
    }

    let login = router
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "username": "admin", "password": "password123" }),
        ))
        .await
        .unwrap();
    assert_eq!(body_json(login).await["success"], false);

    let after = body_json(
        router
            .clone()
            .oneshot(get_auth("/api/users", &manager))
            .await
            .unwrap(),
    )
    .await;
    let still = after
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["kind"] == "builtin")
        .expect("the built-in row is still there");
    assert_eq!(still, &builtin, "the row is unchanged");

    let rows = audit_rows_as(&router, &manager).await;
    assert!(
        !rows
            .iter()
            .any(|r| r["resource"] == "users" && r["result"] == "ok"),
        "no refused write is recorded as done: {rows:?}"
    );
    let failed = rows
        .iter()
        .find(|r| r["action"] == "login_failed")
        .unwrap_or_else(|| panic!("expected a login_failed row, got {rows:?}"));
    assert_eq!(failed["actorUsername"], "admin");
    assert_eq!(failed["actorId"], serde_json::Value::Null);
    assert_eq!(failed["actorRole"], serde_json::Value::Null);
    assert_eq!(failed["actorKind"], serde_json::Value::Null);
}

/// ADR-0034 §4: the built-in `admin` and a grant's fixed id (`public`) are
/// reserved as account names, ignoring case, at `POST /api/users`. The
/// refusal is a field error on `username`.
#[tokio::test]
async fn reserved_usernames_are_refused_at_create() {
    let (router, _dir, manager, _editor, _viewer) = router_with_role_tokens_and_backup().await;
    for name in ["public", "PUBLIC", "Admin"] {
        let created = router
            .clone()
            .oneshot(post_json_auth(
                "/api/users",
                &manager,
                json!({
                    "username": name,
                    "password": "password123",
                    "displayName": "x",
                    "role": "viewer"
                }),
            ))
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::UNPROCESSABLE_ENTITY, "{name}");
    }
    let rows = audit_rows_as(&router, &manager).await;
    assert!(
        !rows
            .iter()
            .any(|r| r["action"] == "create" && r["resource"] == "users"),
        "a refused create leaves no create row: {rows:?}"
    );
}

#[tokio::test]
async fn auth_status_reports_grants_both_ways_and_agrees_with_issuance() {
    let (off_router, _s, _a, _u) = router_with_viewer_public(false).await;
    let off = body_json(
        off_router
            .clone()
            .oneshot(get("/api/auth/status"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(off["grants"]["publicViewer"], false);
    assert!(off.get("viewerPublic").is_none(), "removed in v3.0.0");
    assert_eq!(
        off_router
            .oneshot(post_empty("/api/auth/grant/publicViewer"))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    let (on_router, _s, _a, _u) = router_with_viewer_public(true).await;
    let on = body_json(
        on_router
            .clone()
            .oneshot(get("/api/auth/status"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(on["grants"]["publicViewer"], true);
    assert_eq!(
        on["grants"].as_object().unwrap().len(),
        1,
        "only the registered kind"
    );
    assert!(on.get("initialized").is_none(), "no first-run state: {on}");
    public_viewer_token(&on_router).await;
}

#[tokio::test]
async fn auth_status_flattens_app_supplied_extras() {
    // `AuthStatusExtras` (viewer-public-plan §3.1-2) is the hook an adopter
    // uses to add app-specific fields to `status` without wrapping this router
    // in a response-rewriting layer. The template passes `None`; this test
    // stands in for an adopter passing `Some`.
    let pool = migrate_memory().await.expect("migrate_memory");
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let audit = AuditLogService::new(pool);
    let auth = demo_auth();

    let extras: banto_server::AuthStatusExtras = std::sync::Arc::new(|| {
        let mut map = serde_json::Map::new();
        map.insert("tenant".to_string(), json!("factory-a"));
        map
    });
    let mut grants = GrantRegistry::new();
    grants.register(GrantSpec::public_viewer(settings)).unwrap();
    let router = extra_auth_router(users, auth, audit, Arc::new(grants), Some(extras))
        .layer(middleware::from_fn(require_banto_client_header));

    let response = router.oneshot(get("/api/auth/status")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json = body_json(response).await;
    // The extra field sits alongside the built-in ones, not nested under a
    // wrapper key.
    assert_eq!(json["tenant"], "factory-a");
    assert_eq!(json["grants"]["publicViewer"], false);
}

// --- An app-defined grant (the shape banto-hub's commissioning mode takes) --

/// Flips the app kind's condition (a lock-down flag the app persists).
type GrantSwitch = std::sync::Arc<std::sync::atomic::AtomicBool>;

/// The template's auth routes plus `/api/users/*`, with the viewer-public
/// kind AND an admin-equivalent app kind `commissioning`
/// (`require_loopback_peer: true`, a small cap) registered - the composition
/// a derived app builds. Real `UsersService` accounts behind a lookup-enabled
/// `AuthState`, so grant sessions and account sessions coexist.
async fn router_with_app_grant() -> (
    Router,
    GrantSwitch,
    UsersService,
    AuditLogService,
    AuthState,
) {
    let pool = migrate_memory().await.expect("migrate_memory");
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let audit = AuditLogService::new(pool);
    let auth = AuthState::new(
        audited_credential_verifier(users.clone(), audit.clone()),
        SessionValidation::lookup(banto_server::routes::user_session_lookup(users.clone())),
    );
    let open = GrantSwitch::new(std::sync::atomic::AtomicBool::new(true));
    let condition = open.clone();
    let mut commissioning = GrantSpec::new(
        banto_server::GrantKind::new("commissioning").unwrap(),
        Identity {
            id: "commissioning".to_string(),
            name: "試運転".to_string(),
            role: "admin".to_string(),
            account_id: None,
        },
        std::sync::Arc::new(move || {
            let condition = condition.clone();
            Box::pin(async move { Ok(condition.load(std::sync::atomic::Ordering::SeqCst)) })
        }),
    );
    commissioning.require_loopback_peer = true;
    commissioning.max_sessions = 4;
    let mut grants = GrantRegistry::new();
    grants.register(GrantSpec::public_viewer(settings)).unwrap();
    grants.register(commissioning).unwrap();

    let router = extra_auth_router(
        users.clone(),
        auth.clone(),
        audit.clone(),
        Arc::new(grants),
        None,
    )
    .merge(banto_server::routes::users_router(
        users.clone(),
        audit.clone(),
        auth.clone(),
    ))
    .merge(banto_server::auth_routes(auth.clone()))
    .layer(middleware::from_fn(require_banto_client_header));
    (router, open, users, audit, auth)
}

#[tokio::test]
async fn app_grant_requires_a_loopback_peer_and_its_condition_and_status_agrees() {
    let (router, open, _users, _audit, _auth) = router_with_app_grant().await;
    let status = |peer: Option<std::net::SocketAddr>| {
        let router = router.clone();
        async move {
            let req = match peer {
                Some(peer) => get_from("/api/auth/status", peer),
                None => get("/api/auth/status"),
            };
            body_json(router.oneshot(req).await.unwrap()).await["grants"].clone()
        }
    };
    let issue = |peer: Option<std::net::SocketAddr>| {
        let router = router.clone();
        async move {
            let req = match peer {
                Some(peer) => post_empty_from("/api/auth/grant/commissioning", peer),
                None => post_empty("/api/auth/grant/commissioning"),
            };
            router.oneshot(req).await.unwrap()
        }
    };

    // Peer unknown (a router served without ConnectInfo): refused, fail closed.
    assert_eq!(status(None).await["commissioning"], false);
    assert_eq!(
        status(None).await["publicViewer"],
        false,
        "viewer_public is OFF"
    );
    assert_eq!(issue(None).await.status(), StatusCode::FORBIDDEN);
    // A LAN peer: refused.
    assert_eq!(status(Some(LAN_PEER)).await["commissioning"], false);
    assert_eq!(issue(Some(LAN_PEER)).await.status(), StatusCode::FORBIDDEN);
    // Loopback: issued, and the session is the spec's admin identity.
    assert_eq!(status(Some(LOOPBACK_PEER)).await["commissioning"], true);
    let issued = issue(Some(LOOPBACK_PEER)).await;
    assert_eq!(issued.status(), StatusCode::OK);
    let token = body_json(issued).await["token"]
        .as_str()
        .unwrap()
        .to_string();
    let identity = body_json(
        router
            .clone()
            .oneshot(get_auth("/api/auth/identity", &token))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(identity["kind"], "commissioning");
    assert_eq!(identity["id"], "commissioning");
    assert_eq!(identity["role"], "admin");
    // Condition closed (the app persisted its lock-down flag): refused, and
    // status says so from the same judgment.
    open.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(status(Some(LOOPBACK_PEER)).await["commissioning"], false);
    assert_eq!(
        issue(Some(LOOPBACK_PEER)).await.status(),
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn a_grant_session_can_delete_users_but_never_the_last_admin() {
    // ADR-0017 §3: the self-deletion guard needs no row for a grant; the
    // admin floor and the last-admin guard are unchanged.
    let (router, _open, users, audit, _auth) = router_with_app_grant().await;
    let owner = users
        .create_user("owner", "password123", "Owner", Role::Admin)
        .await
        .unwrap();
    let editor = users
        .create_user("editor1", "password123", "Editor", Role::Editor)
        .await
        .unwrap();
    let issued = router
        .clone()
        .oneshot(post_empty_from(
            "/api/auth/grant/commissioning",
            LOOPBACK_PEER,
        ))
        .await
        .unwrap();
    let grant = body_json(issued).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    // The last admin stays (the guard is a service error, not a 2xx).
    let refused = router
        .clone()
        .oneshot(delete_auth(&format!("/api/users/{}", owner.id), &grant))
        .await
        .unwrap();
    assert_ne!(refused.status(), StatusCode::NO_CONTENT);
    assert!(users.get_by_username("owner").await.unwrap().is_some());

    // An ordinary account is deleted, and the audit actor is the grant's identity.
    let deleted = router
        .clone()
        .oneshot(delete_auth(&format!("/api/users/{}", editor.id), &grant))
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    assert!(users.get_by_username("editor1").await.unwrap().is_none());
    let rows = audit.list(ListParams::default()).await.unwrap().rows;
    let entry = rows
        .iter()
        .find(|row| row.action == "delete" && row.resource == "users")
        .expect("delete audit");
    assert_eq!(entry.actor_username.as_deref(), Some("commissioning"));
    assert_eq!(entry.actor_role.as_deref(), Some("admin"));

    // A viewer grant is not an admin: the role floor still applies.
    let (viewer_router, _s, _a, _u) = router_with_viewer_public(true).await;
    let viewer = public_viewer_token(&viewer_router).await;
    let forbidden = viewer_router
        .oneshot(delete_auth("/api/users/1", &viewer))
        .await
        .unwrap();
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn revoking_an_app_grant_ends_its_sessions_and_refuses_an_issuance_judged_before() {
    // The lock-down sequence of ADR-0017 §2/§5: persist the closed condition,
    // then `revoke_grant_tokens`. Open sessions are 401 on the next request;
    // an issuance that read the generation before the revocation is refused.
    let (router, open, _users, _audit, auth) = router_with_app_grant().await;
    let kind = banto_server::GrantKind::new("commissioning").unwrap();
    let issued = router
        .clone()
        .oneshot(post_empty_from(
            "/api/auth/grant/commissioning",
            LOOPBACK_PEER,
        ))
        .await
        .unwrap();
    let token = body_json(issued).await["token"]
        .as_str()
        .unwrap()
        .to_string();
    let observed = auth.grant_generation(&kind);

    open.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(auth.revoke_grant_tokens(&kind), 1);

    let identity = router
        .clone()
        .oneshot(get_auth("/api/auth/identity", &token))
        .await
        .unwrap();
    assert!(body_json(identity).await.is_null(), "revoked: no session");
    let spec_like = GrantSpec::new(
        kind.clone(),
        Identity {
            id: "commissioning".to_string(),
            name: "試運転".to_string(),
            role: "admin".to_string(),
            account_id: None,
        },
        std::sync::Arc::new(|| Box::pin(async { Ok(true) })),
    );
    assert!(auth.issue_grant_token(&spec_like, observed).is_none());
    assert_eq!(auth.session_count(), 0);
}

#[test]
fn grant_registry_rejects_reserved_and_duplicate_kinds() {
    let pool_free = |kind: &str| {
        GrantSpec::new(
            banto_server::GrantKind::new(kind).unwrap(),
            Identity {
                id: kind.to_string(),
                name: kind.to_string(),
                role: "viewer".to_string(),
                account_id: None,
            },
            std::sync::Arc::new(|| Box::pin(async { Ok(true) })),
        )
    };
    let mut grants = GrantRegistry::new();
    assert!(grants.register(pool_free("account")).is_err());
    assert!(grants.register(pool_free("local")).is_err());
    grants.register(pool_free("publicViewer")).unwrap();
    assert!(grants.register(pool_free("publicViewer")).is_err());
    assert!(banto_server::GrantKind::new("public viewer").is_err());
}

// --- Session revocation (Issue #204) -----------------------------------------

const REVOCATION_PASSWORD: &str = "password123";

/// Router over REAL `UsersService` accounts with the production
/// `user_auth_state` (verifier + per-request account re-check): `operator`
/// (admin, performs the changes), `target` (admin, the account changed) and
/// `bystander` (editor, must never be affected).
async fn router_with_user_sessions() -> (Router, UsersService) {
    let bench = user_sessions_bench().await;
    (bench.router, bench.users)
}

/// What [`router_with_user_sessions`] is built from, for a test that mounts
/// more routers on the same state (Issue #1351).
struct UserSessionsBench {
    /// `api_router`.
    router: Router,
    users: UsersService,
    pool: banto_storage::Db,
    auth: AuthState,
    audit: AuditLogService,
    events: broadcast::Sender<ServerEvent>,
}

async fn user_sessions_bench() -> UserSessionsBench {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, _rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool.clone());

    users
        .create_user("operator", REVOCATION_PASSWORD, "操作者", Role::Admin)
        .await
        .expect("create admin");
    users
        .create_user("target", REVOCATION_PASSWORD, "対象", Role::Admin)
        .await
        .expect("create target");
    users
        .create_user("bystander", REVOCATION_PASSWORD, "無関係", Role::Editor)
        .await
        .expect("create bystander");

    let auth = user_auth_state(users.clone(), audit.clone());
    let services = Services {
        items,
        users: users.clone(),
        settings,
        audit: audit.clone(),
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    UserSessionsBench {
        router: api_router(services, auth.clone(), tx.clone()),
        users,
        pool,
        auth,
        audit,
        events: tx,
    }
}

/// `POST /api/auth/login` - one call per "device". `remember` selects the
/// 30-day "Remember me" token (spec M11).
async fn rest_login(router: &Router, username: &str, password: &str, remember: bool) -> String {
    let response = router
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "username": username, "password": password, "remember": remember }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json = body_json(response).await;
    json["token"]
        .as_str()
        .unwrap_or_else(|| panic!("login of {username} failed: {json}"))
        .to_string()
}

async fn status_of(router: &Router, request: HttpRequest<Body>) -> StatusCode {
    router.clone().oneshot(request).await.unwrap().status()
}

async fn rest_check(router: &Router, token: &str) -> bool {
    let response = router
        .clone()
        .oneshot(get_auth("/api/auth/check", token))
        .await
        .unwrap();
    body_json(response).await == json!(true)
}

#[derive(Clone, Copy, Debug)]
enum AccountChange {
    Delete,
    Demote,
    /// Issue #1351.
    Disable,
    PasswordChange,
    PasswordReset,
}

/// One account change made over REST, then every session the target held
/// on OTHER devices - a regular and a "Remember me" token - must be refused
/// by protected routes, while other accounts' sessions keep working.
/// Returns nothing; panics with the change's name on failure.
async fn rest_change_ends_the_other_sessions(change: AccountChange) {
    let (router, users) = router_with_user_sessions().await;
    let operator = rest_login(&router, "operator", REVOCATION_PASSWORD, false).await;
    let bystander = rest_login(&router, "bystander", REVOCATION_PASSWORD, true).await;
    let target_normal = rest_login(&router, "target", REVOCATION_PASSWORD, false).await;
    let target_remembered = rest_login(&router, "target", REVOCATION_PASSWORD, true).await;
    let target_id = users
        .get_by_username("target")
        .await
        .unwrap()
        .expect("target exists")
        .id;
    for token in [&target_normal, &target_remembered] {
        assert_eq!(
            status_of(&router, get_auth("/api/users", token)).await,
            StatusCode::OK,
            "{change:?}: precondition - the target is an admin"
        );
    }

    let survivor = match change {
        AccountChange::Delete => {
            let path = format!("/api/users/{target_id}");
            assert_eq!(
                status_of(&router, delete_auth(&path, &operator)).await,
                StatusCode::NO_CONTENT
            );
            None
        }
        AccountChange::Demote => {
            let path = format!("/api/users/{target_id}");
            let body = json!({ "displayName": "対象", "role": "viewer" });
            assert_eq!(
                status_of(&router, put_json(&path, &operator, body)).await,
                StatusCode::OK
            );
            None
        }
        AccountChange::Disable => {
            let path = format!("/api/users/{target_id}/disabled");
            let body = json!({ "disabled": true });
            assert_eq!(
                status_of(&router, put_json(&path, &operator, body)).await,
                StatusCode::OK
            );
            None
        }
        AccountChange::PasswordReset => {
            let path = format!("/api/users/{target_id}/reset-password");
            let body = json!({ "newPassword": "resetpassword1" });
            assert_eq!(
                status_of(&router, post_json_auth(&path, &operator, body)).await,
                StatusCode::OK
            );
            None
        }
        AccountChange::PasswordChange => {
            // The target changes it themselves, from a third device.
            let device = rest_login(&router, "target", REVOCATION_PASSWORD, false).await;
            let body = json!({
                "currentPassword": REVOCATION_PASSWORD,
                "newPassword": "newpassword1",
            });
            assert_eq!(
                status_of(
                    &router,
                    post_json_auth("/api/auth/change-password", &device, body)
                )
                .await,
                StatusCode::OK
            );
            Some(device)
        }
    };

    for (label, token) in [
        ("regular", &target_normal),
        ("remember-me", &target_remembered),
    ] {
        // The issue's reproduction: create an admin with the old token.
        let intruder = json!({
            "username": format!("intruder-{label}"),
            "password": "password123",
            "displayName": "侵入者",
            "role": "admin",
        });
        assert_eq!(
            status_of(&router, post_json_auth("/api/users", token, intruder)).await,
            StatusCode::UNAUTHORIZED,
            "{change:?}: the {label} session must be refused"
        );
        assert_eq!(
            status_of(&router, get_auth("/api/ui-settings/theme", token)).await,
            StatusCode::UNAUTHORIZED,
            "{change:?}: the {label} session must be refused on require_auth-only routes too"
        );
        assert!(
            !rest_check(&router, token).await,
            "{change:?}: the {label} session must report logged out"
        );
    }
    for label in ["regular", "remember-me"] {
        assert!(
            users
                .get_by_username(&format!("intruder-{label}"))
                .await
                .unwrap()
                .is_none(),
            "{change:?}: no account may have been created"
        );
    }

    // Other accounts' sessions are untouched.
    assert_eq!(
        status_of(&router, get_auth("/api/users", &operator)).await,
        StatusCode::OK,
        "{change:?}: the operator's session must survive"
    );
    assert!(
        rest_check(&router, &bystander).await,
        "{change:?}: bystander"
    );
    assert_eq!(
        status_of(&router, get_auth("/api/ui-settings/theme", &bystander)).await,
        StatusCode::OK,
        "{change:?}: bystander"
    );
    // A self-service password change keeps the session that made it.
    if let Some(device) = survivor {
        assert_eq!(
            status_of(&router, get_auth("/api/users", &device)).await,
            StatusCode::OK,
            "{change:?}: the changing session keeps working"
        );
    }
}

#[tokio::test]
async fn rest_delete_ends_the_accounts_regular_and_remembered_sessions() {
    rest_change_ends_the_other_sessions(AccountChange::Delete).await;
}

#[tokio::test]
async fn rest_disabling_ends_the_accounts_regular_and_remembered_sessions() {
    rest_change_ends_the_other_sessions(AccountChange::Disable).await;
}

/// Issue #1351, the second guard: an account disabled WITHOUT its epoch
/// advancing (a restore, a direct edit) is still nobody to the per-request
/// session re-check.
#[tokio::test]
async fn a_session_of_an_account_disabled_without_an_epoch_change_is_refused() {
    let pool = migrate_memory().await.expect("migrate_memory");
    let users = reserved_users(&pool);
    let audit = AuditLogService::new(pool.clone());
    users
        .create_user("target", REVOCATION_PASSWORD, "対象", Role::Admin)
        .await
        .unwrap();
    let auth = user_auth_state(users.clone(), audit);
    let token = auth
        .login("target", REVOCATION_PASSWORD)
        .await
        .expect("login");
    assert!(auth.authenticate(&token).await.unwrap().is_some());
    sqlx::query("UPDATE users SET disabled_at = datetime('now') WHERE username = 'target'")
        .execute(pool.as_sqlite().unwrap())
        .await
        .unwrap();
    assert!(auth.authenticate(&token).await.unwrap().is_none());
    assert!(auth.login("target", REVOCATION_PASSWORD).await.is_none());
}

/// `last_login_at` of every account, by username, straight from the table.
async fn last_logins(
    pool: &banto_storage::Db,
) -> std::collections::BTreeMap<String, Option<String>> {
    sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT username, last_login_at FROM users WHERE kind = 'account'",
    )
    .fetch_all(pool.as_sqlite().unwrap())
    .await
    .unwrap()
    .into_iter()
    .collect()
}

/// Issue #1351: a LAN login that succeeds records the account's last login
/// (`lastLoginAt` of `GET /api/users`), moving no version; a wrong password
/// and a disabled account record nothing.
#[tokio::test]
async fn a_rest_login_records_the_last_login_and_a_refused_one_does_not() {
    let pool = migrate_memory().await.expect("migrate_memory");
    let users = reserved_users(&pool);
    let audit = AuditLogService::new(pool.clone());
    for (name, role) in [
        ("operator", Role::Admin),
        ("target", Role::Editor),
        ("disabled", Role::Editor),
    ] {
        users
            .create_user(name, REVOCATION_PASSWORD, name, role)
            .await
            .unwrap();
    }
    sqlx::query("UPDATE users SET disabled_at = datetime('now') WHERE username = 'disabled'")
        .execute(pool.as_sqlite().unwrap())
        .await
        .unwrap();
    let auth = user_auth_state(users.clone(), audit.clone());

    // Refused: a wrong password, a disabled account, an unknown name.
    assert!(auth.login("target", "wrong-password").await.is_none());
    assert!(auth.login("disabled", REVOCATION_PASSWORD).await.is_none());
    assert!(auth.login("nobody", REVOCATION_PASSWORD).await.is_none());
    assert!(last_logins(&pool).await.values().all(Option::is_none));

    let stamps_sql = "SELECT auth_epoch, version, updated_at FROM users WHERE username = 'target'";
    let stamps: (i64, i64, String) = sqlx::query_as(stamps_sql)
        .fetch_one(pool.as_sqlite().unwrap())
        .await
        .unwrap();
    let token = auth
        .login("target", REVOCATION_PASSWORD)
        .await
        .expect("login");
    let recorded = last_logins(&pool).await;
    let stamp = recorded["target"].clone().expect("last_login_at");
    assert_eq!(recorded["operator"], None);
    assert_eq!(recorded["disabled"], None);
    let after: (i64, i64, String) = sqlx::query_as(stamps_sql)
        .fetch_one(pool.as_sqlite().unwrap())
        .await
        .unwrap();
    assert_eq!(after, stamps);
    // The session the login made is live (its epoch did not move).
    assert!(auth.authenticate(&token).await.unwrap().is_some());

    // On the wire: `lastLoginAt`, `null` for an account with no login.
    let operator = auth
        .login("operator", REVOCATION_PASSWORD)
        .await
        .expect("login");
    let router = banto_server::routes::users_router(users.clone(), audit, auth.clone());
    let response = router
        .oneshot(get_auth("/api/users", &operator))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let listed = body_json(response).await;
    let row = |name: &str| {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|user| user["username"] == name)
            .unwrap_or_else(|| panic!("{name} in {listed}"))
            .clone()
    };
    assert_eq!(row("target")["lastLoginAt"], json!(stamp));
    assert!(row("operator")["lastLoginAt"].is_string());
    assert!(row("disabled")
        .as_object()
        .unwrap()
        .contains_key("lastLoginAt"));
    assert_eq!(row("disabled")["lastLoginAt"], serde_json::Value::Null);
}

/// Issue #1351: a login whose `last_login_at` write fails is still a login -
/// the session is made and the `login` audit row is there.
#[tokio::test]
async fn a_rest_login_succeeds_when_the_last_login_cannot_be_written() {
    let pool = migrate_memory().await.expect("migrate_memory");
    let users = reserved_users(&pool);
    let audit = AuditLogService::new(pool.clone());
    users
        .create_user("target", REVOCATION_PASSWORD, "対象", Role::Admin)
        .await
        .unwrap();
    sqlx::query(
        "CREATE TRIGGER refuse_last_login BEFORE UPDATE OF last_login_at ON users \
         BEGIN SELECT RAISE(ABORT, 'last_login_at is read-only here'); END",
    )
    .execute(pool.as_sqlite().unwrap())
    .await
    .unwrap();
    // The trigger does refuse the write.
    let target_id = users.get_by_username("target").await.unwrap().unwrap().id;
    users.record_login(target_id).await.unwrap_err();

    let auth = user_auth_state(users.clone(), audit);
    let token = auth
        .login("target", REVOCATION_PASSWORD)
        .await
        .expect("the login goes through");
    assert!(auth.authenticate(&token).await.unwrap().is_some());
    assert_eq!(last_logins(&pool).await["target"], None);
    let logins: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_log WHERE action = 'login' AND result = 'ok'",
    )
    .fetch_one(pool.as_sqlite().unwrap())
    .await
    .unwrap();
    assert_eq!(logins, 1);
}

/// Issue #1351: `PUT /api/users/{id}/disabled` over REST - the admin floor
/// (403 + `denied`), the refusals, the response and the 409 of
/// `PUT /api/users/{id}`, the login answer of a disabled account (the one of
/// a wrong password) and the audit rows.
#[tokio::test]
async fn users_can_be_disabled_and_enabled_over_rest() {
    let (router, users) = router_with_user_sessions().await;
    let operator = rest_login(&router, "operator", REVOCATION_PASSWORD, false).await;
    let bystander = rest_login(&router, "bystander", REVOCATION_PASSWORD, false).await;
    let old_session = rest_login(&router, "target", REVOCATION_PASSWORD, true).await;
    let operator_id = users.get_by_username("operator").await.unwrap().unwrap().id;
    let target_id = users.get_by_username("target").await.unwrap().unwrap().id;
    let path = format!("/api/users/{target_id}/disabled");
    let call = |token: &str, path: &str, body: serde_json::Value| {
        let request = put_json(path, token, body);
        let router = router.clone();
        async move {
            let response = router.oneshot(request).await.unwrap();
            (response.status(), body_json(response).await)
        }
    };

    // The admin floor: an editor is 403 `forbidden`, nothing changes.
    let (status, body) = call(&bystander, &path, json!({ "disabled": true })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["kind"], "forbidden");
    // Oneself, and a missing id.
    let (status, _) = call(
        &operator,
        &format!("/api/users/{operator_id}/disabled"),
        json!({ "disabled": true }),
    )
    .await;
    assert!(!status.is_success(), "{status}");
    let (status, body) = call(
        &operator,
        "/api/users/9999/disabled",
        json!({ "disabled": true }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    // A stale version: the 409 of `PUT /api/users/{id}`, with the current row.
    let (status, body) = call(&operator, &path, json!({ "disabled": true, "version": 99 })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["kind"], "conflict");
    assert_eq!(body["current"]["id"], target_id);
    assert_eq!(body["current"]["disabledAt"], serde_json::Value::Null);
    assert!(
        rest_check(&router, &old_session).await,
        "nothing changed yet"
    );

    // Disable: the row of `PUT /api/users/{id}` (permissions included).
    let (status, body) = call(&operator, &path, json!({ "disabled": true, "version": 1 })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let disabled_at = body["disabledAt"].as_str().expect("disabledAt").to_string();
    assert_eq!(body["id"], target_id);
    assert_eq!(body["username"], "target");
    assert_eq!(body["version"], 2);
    assert_eq!(body["permissions"], json!([]));
    assert!(!rest_check(&router, &old_session).await);
    // The list shows it; enabled rows carry `null`.
    let list = body_json(
        router
            .clone()
            .oneshot(get_auth("/api/users", &operator))
            .await
            .unwrap(),
    )
    .await;
    for row in list.as_array().unwrap() {
        let expected = if row["id"] == target_id {
            json!(disabled_at)
        } else {
            serde_json::Value::Null
        };
        assert_eq!(row["disabledAt"], expected, "{row}");
    }

    // Logging in: the same status and body as a wrong password.
    let login = |password: &'static str| {
        let router = router.clone();
        async move {
            let response = router
                .oneshot(post_json(
                    "/api/auth/login",
                    json!({ "username": "target", "password": password }),
                ))
                .await
                .unwrap();
            (response.status(), body_json(response).await)
        }
    };
    let right_password = login(REVOCATION_PASSWORD).await;
    let wrong_password = login("wrong-password").await;
    assert_eq!(right_password, wrong_password);
    assert_eq!(right_password.1["success"], false);

    // Disabling again changes nothing and records nothing.
    let (status, body) = call(&operator, &path, json!({ "disabled": true })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["version"], 2);
    assert_eq!(body["disabledAt"], json!(disabled_at));

    // Enable: a new login works, the old session stays ended.
    let (status, body) = call(&operator, &path, json!({ "disabled": false, "version": 2 })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["disabledAt"], serde_json::Value::Null);
    assert_eq!(body["version"], 3);
    assert!(!rest_check(&router, &old_session).await);
    let fresh = rest_login(&router, "target", REVOCATION_PASSWORD, false).await;
    assert!(rest_check(&router, &fresh).await);

    // The audit rows.
    let rows = audit_rows_as(&router, &operator).await;
    let of = |action: &str| -> Vec<&serde_json::Value> {
        rows.iter().filter(|r| r["action"] == action).collect()
    };
    let denied = of("denied");
    assert_eq!(denied.len(), 1, "{rows:?}");
    assert_eq!(
        (
            &denied[0]["actorUsername"],
            &denied[0]["resource"],
            &denied[0]["result"]
        ),
        (&json!("bystander"), &json!("users"), &json!("denied"))
    );
    let (disable, enable) = (of("disable"), of("enable"));
    assert_eq!((disable.len(), enable.len()), (1, 1), "{rows:?}");
    for (row, before, after) in [
        (disable[0], serde_json::Value::Null, json!(disabled_at)),
        (enable[0], json!(disabled_at), serde_json::Value::Null),
    ] {
        assert_eq!(row["resource"], "users");
        assert_eq!(row["actorUsername"], "operator");
        assert_eq!(row["entityId"], target_id.to_string());
        assert_eq!(row["result"], "ok");
        // `detail` is a JSON string on the wire.
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(row["detail"].as_str().unwrap()).unwrap(),
            json!({
                "username": "target",
                "role": "admin",
                "changes": [{ "field": "disabledAt", "before": before, "after": after }],
            })
        );
    }
    // Only the refused login with the RIGHT password says why.
    let failed: Vec<_> = of("login_failed")
        .into_iter()
        .map(|r| (r["actorUsername"].clone(), r["detail"].clone()))
        .collect();
    assert_eq!(failed.len(), 2, "{rows:?}");
    assert!(failed.contains(&(
        json!("target"),
        json!(json!({ "reason": "account_disabled" }).to_string())
    )));
    assert!(failed.contains(&(json!("target"), serde_json::Value::Null)));
}

/// Issue #1351: a grant session has no row of its own, so no self check -
/// the last administrator that can log in still cannot be disabled.
#[tokio::test]
async fn a_grant_session_can_disable_users_but_never_the_last_admin() {
    let (router, _open, users, audit, _auth) = router_with_app_grant().await;
    let owner = users
        .create_user("owner", "password123", "Owner", Role::Admin)
        .await
        .unwrap();
    let editor = users
        .create_user("editor1", "password123", "Editor", Role::Editor)
        .await
        .unwrap();
    let issued = router
        .clone()
        .oneshot(post_empty_from(
            "/api/auth/grant/commissioning",
            LOOPBACK_PEER,
        ))
        .await
        .unwrap();
    let grant = body_json(issued).await["token"]
        .as_str()
        .unwrap()
        .to_string();
    let disable = |id: i64| {
        put_json(
            &format!("/api/users/{id}/disabled"),
            &grant,
            json!({ "disabled": true }),
        )
    };

    let refused = router.clone().oneshot(disable(owner.id)).await.unwrap();
    assert!(!refused.status().is_success());
    assert!(users.has_admin().await.unwrap());
    assert!(users.get_by_username("owner").await.unwrap().is_some());

    let done = router.clone().oneshot(disable(editor.id)).await.unwrap();
    assert_eq!(done.status(), StatusCode::OK);
    assert!(users.get_by_username("editor1").await.unwrap().is_none());
    let rows = audit.list(ListParams::default()).await.unwrap().rows;
    let entry = rows
        .iter()
        .find(|row| row.action == "disable" && row.resource == "users")
        .expect("disable audit");
    assert_eq!(entry.actor_username.as_deref(), Some("commissioning"));
}

#[tokio::test]
async fn rest_demotion_ends_the_accounts_regular_and_remembered_sessions() {
    rest_change_ends_the_other_sessions(AccountChange::Demote).await;
}

#[tokio::test]
async fn rest_password_change_ends_the_accounts_other_sessions() {
    rest_change_ends_the_other_sessions(AccountChange::PasswordChange).await;
}

#[tokio::test]
async fn rest_password_reset_ends_the_accounts_regular_and_remembered_sessions() {
    rest_change_ends_the_other_sessions(AccountChange::PasswordReset).await;
}

#[tokio::test]
async fn a_demoted_account_logs_back_in_with_its_new_role() {
    let (router, users) = router_with_user_sessions().await;
    let operator = rest_login(&router, "operator", REVOCATION_PASSWORD, false).await;
    let target_id = users.get_by_username("target").await.unwrap().unwrap().id;
    let body = json!({ "displayName": "対象", "role": "viewer" });
    assert_eq!(
        status_of(
            &router,
            put_json(&format!("/api/users/{target_id}"), &operator, body)
        )
        .await,
        StatusCode::OK
    );

    let fresh = rest_login(&router, "target", REVOCATION_PASSWORD, true).await;
    assert_eq!(
        status_of(&router, get_auth("/api/users", &fresh)).await,
        StatusCode::FORBIDDEN
    );
    let identity = router
        .clone()
        .oneshot(get_auth("/api/auth/identity", &fresh))
        .await
        .unwrap();
    assert_eq!(body_json(identity).await["role"], "viewer");
}

#[tokio::test]
async fn a_display_name_edit_keeps_the_accounts_sessions() {
    let (router, users) = router_with_user_sessions().await;
    let operator = rest_login(&router, "operator", REVOCATION_PASSWORD, false).await;
    let target = rest_login(&router, "target", REVOCATION_PASSWORD, true).await;
    let target_id = users.get_by_username("target").await.unwrap().unwrap().id;
    let body = json!({ "displayName": "対象（改名）", "role": "admin" });
    assert_eq!(
        status_of(
            &router,
            put_json(&format!("/api/users/{target_id}"), &operator, body)
        )
        .await,
        StatusCode::OK
    );

    assert_eq!(
        status_of(&router, get_auth("/api/users", &target)).await,
        StatusCode::OK
    );
    let identity = router
        .clone()
        .oneshot(get_auth("/api/auth/identity", &target))
        .await
        .unwrap();
    assert_eq!(body_json(identity).await["name"], "対象（改名）");
}

#[tokio::test]
async fn role_guard_revalidates_when_require_auth_is_missing() {
    // A misconfigured router (RoleGuard without require_auth in front) must
    // not fall back to the identity cached on the token at login.
    let (router, users) = router_with_user_sessions().await;
    let operator = rest_login(&router, "operator", REVOCATION_PASSWORD, false).await;
    let target = rest_login(&router, "target", REVOCATION_PASSWORD, false).await;
    let pool_users = users.clone();
    let audit = AuditLogService::new(migrate_memory().await.expect("migrate_memory"));
    let auth = user_auth_state(pool_users, audit.clone());
    // Log the target in on THIS state too (the guard below uses it).
    let token = auth
        .login("target", REVOCATION_PASSWORD)
        .await
        .expect("target login");
    let guarded = Router::new()
        .route("/guarded", axum::routing::get(|| async { "ok" }))
        // Fully qualified: the display preset's scaffold narrows
        // `rest/mod.rs`'s imports (which this module borrows via
        // `use super::*`) and drops these two.
        .layer(axum::middleware::from_fn_with_state(
            banto_server::routes::RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource: "users",
                audit,
            },
            banto_server::routes::require_role_at_least,
        ));
    let request = |token: &str| {
        HttpRequest::get("/guarded")
            .header("Authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(status_of(&guarded, request(&token)).await, StatusCode::OK);

    let target_id = users.get_by_username("target").await.unwrap().unwrap().id;
    assert_eq!(
        status_of(
            &router,
            delete_auth(&format!("/api/users/{target_id}"), &operator)
        )
        .await,
        StatusCode::NO_CONTENT
    );
    assert!(!rest_check(&router, &target).await);
    assert_eq!(
        status_of(&guarded, request(&token)).await,
        StatusCode::FORBIDDEN
    );
}

// --- Issue #697: per-user permissions over REST ------------------------------

/// A router whose `UsersService` registers two test permissions (the
/// template's own catalog is empty), with the production session lookup so
/// `GET /api/auth/identity` shows the permissions re-read per request. An
/// admin `owner` and a viewer `op`.
async fn router_with_permission_catalog() -> (Router, UsersService, AuditLogService) {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, _rx) = broadcast::channel(16);
    let catalog = crate::users::PermissionCatalog::empty()
        .register("equipment.operate", "perm.operate", "perm.operate_desc")
        .unwrap()
        .register("alarm.ack", "perm.ack", "perm.ack_desc")
        .unwrap();
    let users = reserved_users(&pool).with_permission_catalog(catalog);
    users
        .create_user("owner", REVOCATION_PASSWORD, "Owner", Role::Admin)
        .await
        .unwrap();
    users
        .create_user("op", REVOCATION_PASSWORD, "Op", Role::Viewer)
        .await
        .unwrap();
    // Written like the other routers in this file (a `let` per service, field
    // shorthand) so the scaffold presets can drop `items` / `attachments`.
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);
    let auth = user_auth_state(users.clone(), audit.clone());
    let services = Services {
        items,
        users: users.clone(),
        settings,
        audit: audit.clone(),
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    (api_router(services, auth, tx), users, audit)
}

#[tokio::test]
async fn the_permission_catalog_is_admin_only_and_the_template_one_is_empty() {
    assert!(crate::permission_catalog().is_empty());
    let (router, _users, _audit) = router_with_permission_catalog().await;
    let owner = rest_login(&router, "owner", REVOCATION_PASSWORD, false).await;
    let op = rest_login(&router, "op", REVOCATION_PASSWORD, false).await;
    let response = router
        .clone()
        .oneshot(get_auth("/api/permissions", &owner))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        body_json(response).await,
        json!([
            { "key": "equipment.operate", "labelKey": "perm.operate", "descriptionKey": "perm.operate_desc" },
            { "key": "alarm.ack", "labelKey": "perm.ack", "descriptionKey": "perm.ack_desc" }
        ])
    );
    let denied = router
        .clone()
        .oneshot(get_auth("/api/permissions", &op))
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
}

/// `PUT /api/users/{id}` with `permissions`: applied with the update (one
/// version bump), shown on the target's NEXT request without ending its
/// session, audited as a `permissions` entry of the update's `changes`.
/// Malformed / unregistered keys are `422 validation`, a stale version is
/// `409`, and both write nothing. Omitting `permissions` keeps them.
#[tokio::test]
async fn users_update_grants_and_revokes_permissions_over_rest() {
    let (router, users, audit) = router_with_permission_catalog().await;
    let owner = rest_login(&router, "owner", REVOCATION_PASSWORD, false).await;
    let op_token = rest_login(&router, "op", REVOCATION_PASSWORD, false).await;
    let op = users.get_by_username("op").await.unwrap().unwrap();
    let path = format!("/api/users/{}", op.id);
    let identity = |token: String| {
        let router = router.clone();
        async move {
            body_json(
                router
                    .oneshot(get_auth("/api/auth/identity", &token))
                    .await
                    .unwrap(),
            )
            .await
        }
    };
    assert_eq!(identity(op_token.clone()).await["permissions"], json!([]));

    let granted = router
        .clone()
        .oneshot(put_json(
            &path,
            &owner,
            json!({
                "displayName": "Op",
                "role": "viewer",
                "version": 1,
                "permissions": ["equipment.operate", "equipment.operate"]
            }),
        ))
        .await
        .unwrap();
    assert_eq!(granted.status(), StatusCode::OK);
    let body = body_json(granted).await;
    assert_eq!(body["permissions"], json!(["equipment.operate"]));
    assert_eq!(body["version"], 2);
    // The same session, now holding it (no epoch bump, no re-login).
    let me = identity(op_token.clone()).await;
    assert_eq!(me["permissions"], json!(["equipment.operate"]));
    assert_eq!(me["role"], "viewer");

    for bad in [json!(["Not A Key"]), json!(["other.thing"])] {
        let rejected = router
            .clone()
            .oneshot(put_json(
                &path,
                &owner,
                json!({ "displayName": "Renamed", "role": "viewer", "version": 2, "permissions": bad }),
            ))
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let err = body_json(rejected).await;
        assert_eq!(err["kind"], "validation");
        assert_eq!(err["field_errors"][0]["field"], "permissions");
    }
    let stale = router
        .clone()
        .oneshot(put_json(
            &path,
            &owner,
            json!({ "displayName": "Op", "role": "viewer", "version": 1, "permissions": [] }),
        ))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    // The same 409 as before #697: `current` is the row as it is now.
    assert_eq!(body_json(stale).await["current"]["version"], json!(2));
    assert_eq!(
        users.permissions_of(op.id).await.unwrap(),
        vec![crate::users::PermissionKey::parse("equipment.operate").unwrap()]
    );

    // The list carries each account's permissions next to the row.
    let list = body_json(
        router
            .clone()
            .oneshot(get_auth("/api/users", &owner))
            .await
            .unwrap(),
    )
    .await;
    let row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "op")
        .unwrap()
        .clone();
    assert_eq!(row["permissions"], json!(["equipment.operate"]));
    assert_eq!(row["version"], json!(2));
    let owner_row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "owner")
        .unwrap()
        .clone();
    assert_eq!(owner_row["permissions"], json!([]));

    // Omitted: unchanged (an older client keeps working).
    let renamed = router
        .clone()
        .oneshot(put_json(
            &path,
            &owner,
            json!({ "displayName": "Op 2", "role": "viewer", "version": 2 }),
        ))
        .await
        .unwrap();
    assert_eq!(renamed.status(), StatusCode::OK);
    let body = body_json(renamed).await;
    assert_eq!(
        (body["permissions"].clone(), body["version"].clone()),
        (json!(["equipment.operate"]), json!(3))
    );

    // Revoke: gone on the target's next request.
    let revoked = router
        .clone()
        .oneshot(put_json(
            &path,
            &owner,
            json!({ "displayName": "Op 2", "role": "viewer", "version": 3, "permissions": ["alarm.ack"] }),
        ))
        .await
        .unwrap();
    assert_eq!(revoked.status(), StatusCode::OK);
    assert_eq!(
        identity(op_token).await["permissions"],
        json!(["alarm.ack"])
    );

    // Audit: one `update` row per successful PUT; the permission changes are
    // `changes` entries; the rejected ones left nothing.
    let rows = audit
        .list(ListParams::default())
        .await
        .unwrap()
        .rows
        .into_iter()
        .filter(|r| r.action == "update" && r.resource == "users")
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 3);
    let details: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| serde_json::from_str(r.detail.as_deref().unwrap()).unwrap())
        .collect();
    let permission_entries: Vec<serde_json::Value> = details
        .iter()
        .flat_map(|d| d["changes"].as_array().unwrap().clone())
        .filter(|c| c["field"] == "permissions")
        .collect();
    assert_eq!(permission_entries.len(), 2);
    assert!(permission_entries.contains(&json!({
        "field": "permissions", "added": ["equipment.operate"], "removed": []
    })));
    assert!(permission_entries.contains(&json!({
        "field": "permissions", "added": ["alarm.ack"], "removed": ["equipment.operate"]
    })));
    for r in &rows {
        assert_eq!(r.actor_username.as_deref(), Some("owner"));
        assert_eq!(r.origin, "rest");
    }
}

/// Owner decision §8-8: `POST /api/users` does not grant permissions - a
/// `permissions` field in the body is ignored, the new account holds none.
#[tokio::test]
async fn users_create_does_not_grant_permissions() {
    let (router, users, _audit) = router_with_permission_catalog().await;
    let owner = rest_login(&router, "owner", REVOCATION_PASSWORD, false).await;
    let created = router
        .clone()
        .oneshot(post_json_auth(
            "/api/users",
            &owner,
            json!({
                "username": "newbie",
                "password": REVOCATION_PASSWORD,
                "displayName": "Newbie",
                "role": "viewer",
                "permissions": ["equipment.operate"]
            }),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let body = body_json(created).await;
    assert!(body.get("permissions").is_none());
    let id = body["id"].as_i64().unwrap();
    assert!(users.permissions_of(id).await.unwrap().is_empty());
}

// --- No-login mode over REST (ADR-0034 §6 / §10) ---------------------------

/// The app's router with public viewing on and the production login wiring,
/// plus the `AuthState` so a test can mirror the stored auth mode the way the
/// two entry points do (`AuthState::switch_auth_mode`).
async fn router_with_public_viewing_and_auth() -> (Router, AuthState, UsersService) {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (tx, _rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_events(tx.clone());
    let users = reserved_users(&pool);
    let settings = SettingsService::new(pool.clone());
    let backup = unused_backup_service(pool.clone());
    let attachments = unused_attachments_service(pool.clone());
    let system_info = SystemInfoService::new(pool.clone());
    let resources = AppResources::new(&pool, &tx);
    let audit = AuditLogService::new(pool);
    settings
        .set_server_config(&crate::settings::ServerSettings {
            viewer_public: true,
            ..crate::settings::ServerSettings::default()
        })
        .await
        .expect("public viewing on");
    let auth = user_auth_state(users.clone(), audit.clone());
    let services = Services {
        items,
        users: users.clone(),
        settings,
        audit,
        backup,
        attachments,
        system_info,
        metrics: None,
        resources,
    };
    (api_router(services, auth.clone(), tx), auth, users)
}

fn new_account_body(username: &str) -> serde_json::Value {
    json!({
        "username": username,
        "password": "password123",
        "displayName": username,
        "role": "viewer"
    })
}

/// ADR-0034 §10 "Tauri のログインなしの間", the REST side - and the whole of
/// what `banto-serve` serves in no-login mode: (a) no account logs in, even
/// with the right password, and a token issued before the switch is refused
/// for reads and writes alike; (b) the public viewer reads and may PUT its
/// own kind's UI settings, and its business / admin writes are refused.
#[tokio::test]
async fn in_no_login_mode_rest_logs_nobody_in_and_only_public_viewing_gets_through() {
    let (router, auth, users) = router_with_public_viewing_and_auth().await;
    users
        .create_user("owner", "password123", "Owner", Role::Admin)
        .await
        .unwrap();
    let call = |request: HttpRequest<Body>| {
        let router = router.clone();
        async move { router.oneshot(request).await.unwrap() }
    };
    let login = || {
        post_json(
            "/api/auth/login",
            json!({ "username": "owner", "password": "password123" }),
        )
    };

    // Login required: the administrator logs in and writes.
    let before = body_json(call(login()).await).await;
    let owner = before["token"].as_str().expect("token").to_string();
    let created = call(post_json_auth(
        "/api/users",
        &owner,
        new_account_body("first"),
    ))
    .await;
    assert_eq!(created.status(), StatusCode::OK);

    // The switch to no-login mode (what both entry points mirror).
    assert_eq!(auth.switch_auth_mode(banto_server::AuthMode::NoLogin), 1);

    // (a) Nobody logs in; the old token is gone for reads and writes.
    let refused = body_json(call(login()).await).await;
    assert_eq!(refused["success"], false, "{refused}");
    assert!(refused.get("token").is_none(), "{refused}");
    let read = call(get_auth("/api/ui-settings/theme", &owner)).await;
    assert_eq!(read.status(), StatusCode::UNAUTHORIZED);
    let write = call(post_json_auth(
        "/api/users",
        &owner,
        new_account_body("second"),
    ))
    .await;
    assert_eq!(write.status(), StatusCode::UNAUTHORIZED);
    assert!(users.get_by_username("second").await.unwrap().is_none());

    // (b) Public viewing: reads, and its own kind's UI settings.
    let viewer = public_viewer_token(&router).await;
    let identity = body_json(call(get_auth("/api/auth/identity", &viewer)).await).await;
    assert_eq!(identity["kind"], "publicViewer");
    assert_eq!(identity["role"], "viewer");
    let put = call(put_ui_setting("theme", &viewer, "dark")).await;
    assert!(put.status().is_success(), "{}", put.status());
    let got = body_json(call(get_auth("/api/ui-settings/theme", &viewer)).await).await;
    assert_eq!(got["value"], "dark");
    // ...and nothing that changes business or admin data.
    let admin_write = call(post_json_auth(
        "/api/users",
        &viewer,
        new_account_body("third"),
    ))
    .await;
    assert_eq!(admin_write.status(), StatusCode::FORBIDDEN);
    assert!(users.get_by_username("third").await.unwrap().is_none());
    // [scaffold:items] begin
    let list = call(post_json_auth(
        "/api/items/list",
        &viewer,
        json!(ListParams::default()),
    ))
    .await;
    assert_eq!(list.status(), StatusCode::OK);
    let item_write = call(post_json_auth(
        "/api/items",
        &viewer,
        json!({ "name": "Widget", "price": 10, "stock": 1 }),
    ))
    .await;
    assert_eq!(item_write.status(), StatusCode::FORBIDDEN);
    // [scaffold:items] end

    // Back to login required: the account logs in again (with a new token).
    auth.switch_auth_mode(banto_server::AuthMode::LoginRequired);
    let again = body_json(call(login()).await).await;
    assert_eq!(again["success"], true, "{again}");
    let stale = call(get_auth("/api/ui-settings/theme", &owner)).await;
    assert_eq!(stale.status(), StatusCode::UNAUTHORIZED);
}

/// ADR-0034 §6 "禁じない (b)" / §10: a grant a derived app registered works in
/// no-login mode as its `GrantSpec` says - here an admin-role grant creates an
/// account - while account logins stay refused.
#[tokio::test]
async fn in_no_login_mode_an_app_grant_acts_as_its_spec_says() {
    let (router, _open, users, _audit, auth) = router_with_app_grant().await;
    users
        .create_user("owner", "password123", "Owner", Role::Admin)
        .await
        .unwrap();
    auth.switch_auth_mode(banto_server::AuthMode::NoLogin);

    let login = router
        .clone()
        .oneshot(post_json(
            "/api/auth/login",
            json!({ "username": "owner", "password": "password123" }),
        ))
        .await
        .unwrap();
    assert_eq!(body_json(login).await["success"], false);

    let issued = router
        .clone()
        .oneshot(post_empty_from(
            "/api/auth/grant/commissioning",
            LOOPBACK_PEER,
        ))
        .await
        .unwrap();
    let grant = body_json(issued).await["token"]
        .as_str()
        .expect("the grant is issued in no-login mode")
        .to_string();
    let created = router
        .oneshot(post_json_auth(
            "/api/users",
            &grant,
            new_account_body("commissioned"),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    assert!(users
        .get_by_username("commissioned")
        .await
        .unwrap()
        .is_some());
}

/// Issue #1331: `DELETE /api/backups/{fileName}` removes the file and writes
/// Issue #1331: nothing is deleted until a number is saved; then a creation
/// deletes the older ones, one audit row each, after its own.
#[tokio::test]
async fn a_saved_keep_count_deletes_older_backups_after_a_creation() {
    let (router, _dir, admin, editor, viewer) = router_with_role_tokens_and_backup().await;
    let create = || async {
        let response = router
            .clone()
            .oneshot(post_bytes_auth("/api/backups", &admin, Vec::new()))
            .await
            .unwrap();
        let status = response.status();
        (status, body_json(response).await)
    };
    let list = || async {
        let response = router
            .clone()
            .oneshot(get_auth("/api/backups", &admin))
            .await
            .unwrap();
        let listed = body_json(response).await;
        listed
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["fileName"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let config = |token: &str, body: Option<serde_json::Value>| {
        let request = match body {
            Some(body) => HttpRequest::put("/api/backups/config")
                .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
                .header("Authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
            None => get_auth("/api/backups/config", token),
        };
        let router = router.clone();
        async move {
            let response = router.oneshot(request).await.unwrap();
            let status = response.status();
            (status, body_json(response).await)
        }
    };

    assert_eq!(
        config(&admin, None).await.1,
        json!({ "keepCount": null, "reminderDays": 7 })
    );
    let first = create().await.1;
    create().await;
    assert_eq!(list().await.len(), 2);

    for token in [&editor, &viewer] {
        assert_eq!(config(token, None).await.0, StatusCode::FORBIDDEN);
        let body = Some(json!({ "keepCount": 1, "reminderDays": 0 }));
        assert_eq!(config(token, body).await.0, StatusCode::FORBIDDEN);
    }
    for (keep, days) in [(-1, 7), (1001, 7), (2, -1), (2, 366)] {
        let body = Some(json!({ "keepCount": keep, "reminderDays": days }));
        let status = config(&admin, body).await.0;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    // Issue #1356: `null` could mean "unlimited" or "as it is": refused.
    let request = HttpRequest::put("/api/backups/config")
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {admin}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({ "keepCount": null }).to_string()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let both = json!({ "keepCount": 2, "reminderDays": 30 });
    let saved = config(&admin, Some(both.clone())).await;
    assert_eq!(saved, (StatusCode::OK, both));
    // Saving deletes nothing.
    assert_eq!(list().await.len(), 2);

    let third = create().await.1;
    let kept = list().await;
    assert_eq!(kept.len(), 2);
    let gone = first["fileName"].as_str().unwrap();
    assert!(!kept.iter().any(|name| name == gone), "{kept:?}");

    let rows = audit_rows_as(&router, &admin).await;
    let mut rows: Vec<_> = rows
        .iter()
        .filter(|r| r["resource"] == "backups" || r["resource"] == "settings")
        .collect();
    rows.sort_by_key(|r| r["id"].as_i64());
    let denied = rows.iter().filter(|r| r["action"] == "denied");
    assert_eq!(
        denied.filter(|r| r["resource"] == "settings").count(),
        4,
        "{rows:?}"
    );
    let saves: Vec<_> = rows
        .iter()
        .filter(|r| r["action"] == "settings_change")
        .collect();
    assert_eq!(saves.len(), 1, "{rows:?}");
    assert_eq!(saves[0]["origin"], "rest");
    assert_eq!(
        saves[0]["detail"],
        r#"{"backupKeepCount":2,"backupReminderDays":30}"#
    );
    let at = rows.iter().position(|r| r["action"] == "delete").unwrap();
    assert_eq!(rows[at - 1]["action"], "backup");
    assert_eq!(rows[at - 1]["entityId"], third["fileName"]);
    let delete = rows[at];
    assert_eq!(delete["result"], "ok");
    assert_eq!(delete["origin"], "rest");
    assert_eq!(delete["actorUsername"], "manager");
    assert_eq!(delete["entityId"], gone);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(delete["detail"].as_str().unwrap()).unwrap(),
        json!({ "sizeBytes": first["sizeBytes"], "reason": "retention", "keep": 2 })
    );
    assert_eq!(rows.iter().filter(|r| r["action"] == "delete").count(), 1);
}

/// one `delete` row; a name that is not there is 404 and writes none.
#[tokio::test]
async fn admin_can_delete_a_backup_and_it_is_audited() {
    let (router, _dir, admin, editor, viewer) = router_with_role_tokens_and_backup().await;
    let created = router
        .clone()
        .oneshot(post_bytes_auth("/api/backups", &admin, Vec::new()))
        .await
        .unwrap();
    let info = body_json(created).await;
    let file_name = info["fileName"].as_str().unwrap().to_string();
    let bare = format!("/api/backups/{file_name}");
    let path = format!("{bare}?version={}", info["version"].as_str().unwrap());

    // Without the list's version, or with another one, nothing is deleted.
    for (path, status) in [
        (bare.clone(), StatusCode::UNPROCESSABLE_ENTITY),
        (format!("{bare}?version=0-0"), StatusCode::CONFLICT),
    ] {
        let response = router
            .clone()
            .oneshot(delete_auth(&path, &admin))
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
    for (token, status) in [
        (&editor[..], StatusCode::FORBIDDEN),
        (&viewer[..], StatusCode::FORBIDDEN),
        ("invalid", StatusCode::UNAUTHORIZED),
    ] {
        let response = router
            .clone()
            .oneshot(delete_auth(&path, token))
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
    let list = router
        .clone()
        .oneshot(get_auth("/api/backups", &admin))
        .await
        .unwrap();
    assert_eq!(body_json(list).await.as_array().unwrap().len(), 1);

    let deleted = router
        .clone()
        .oneshot(delete_auth(&path, &admin))
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    let again = router
        .clone()
        .oneshot(delete_auth(&path, &admin))
        .await
        .unwrap();
    assert_eq!(again.status(), StatusCode::NOT_FOUND);
    // PostgreSQL backup is not configured here.
    let postgres = router
        .clone()
        .oneshot(delete_auth(
            "/api/postgres-backups/00000000-0000-0000-0000-000000000001",
            &admin,
        ))
        .await
        .unwrap();
    assert_eq!(postgres.status(), StatusCode::BAD_REQUEST);
    let list = router
        .clone()
        .oneshot(get_auth("/api/backups", &admin))
        .await
        .unwrap();
    assert_eq!(body_json(list).await, json!([]));

    let rows = audit_rows_as(&router, &admin).await;
    let rows: Vec<_> = rows.iter().filter(|r| r["resource"] == "backups").collect();
    let denied = rows.iter().filter(|r| r["action"] == "denied").count();
    assert_eq!(denied, 2, "{rows:?}");
    let deletes: Vec<_> = rows.iter().filter(|r| r["action"] == "delete").collect();
    assert_eq!(deletes.len(), 1, "{rows:?}");
    assert_eq!(deletes[0]["result"], "ok");
    assert_eq!(deletes[0]["origin"], "rest");
    assert_eq!(deletes[0]["actorUsername"], "manager");
    assert_eq!(deletes[0]["entityId"], file_name.as_str());
    let detail = deletes[0]["detail"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(detail).unwrap(),
        json!({ "sizeBytes": info["sizeBytes"] })
    );
}

// --- Issue #1351: an account that must change its password -----------------

/// One `.route("<path>", <methods>)` found in the sources.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct DeclaredRoute {
    /// Source file, relative to the repository root, with `/`.
    file: String,
    method: String,
    path: String,
}

/// Every route the REST sources declare: the app's own (`src/rest`, where
/// `pnpm banto add resource` puts its routers too) and `banto-server`'s. Read
/// from the source text, because an axum `Router` cannot list its routes -
/// so a route added later is in this list without anybody remembering to add
/// it. Test code is left out (`tests.rs`, `tests/`, an inline `mod tests`).
///
/// A declaration this cannot read (a path that is not a string literal, a
/// method router built elsewhere) is returned in the second list; the caller
/// fails on it rather than skipping it.
fn declared_routes() -> (Vec<DeclaredRoute>, Vec<String>) {
    fn walk(dir: &std::path::Path, files: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read the source directory") {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "tests" {
                    walk(&path, files);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" {
                files.push(path);
            }
        }
    }
    let core = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = core
        .join("../../..")
        .canonicalize()
        .expect("repository root");
    let mut files = Vec::new();
    walk(&core.join("src").join("rest"), &mut files);
    walk(&repo.join("crates/banto-server/src"), &mut files);

    let mut routes = Vec::new();
    let mut unreadable = Vec::new();
    for file in files {
        let relative = file
            .canonicalize()
            .unwrap()
            .strip_prefix(&repo)
            .expect("inside the repository")
            .to_string_lossy()
            .replace('\\', "/");
        let text = std::fs::read_to_string(&file)
            .unwrap()
            .replace("\r\n", "\n");
        // An inline test module is the last item of its file.
        let text = text
            .split("\n#[cfg(test)]\nmod tests {")
            .next()
            .unwrap()
            .to_string();
        let mut rest = text.as_str();
        while let Some(at) = rest.find(".route(") {
            rest = &rest[at + ".route(".len()..];
            // Doc comments mention `.route(...)` too; a real call is followed
            // by its path literal.
            let arguments = rest.trim_start();
            let Some(after_quote) = arguments.strip_prefix('"') else {
                let line = arguments.lines().next().unwrap_or_default();
                // Prose in a comment, e.g. "`.route(...)`", is not a call.
                if !line.starts_with("...") && !line.starts_with('`') {
                    unreadable.push(format!("{relative}: .route({line}"));
                }
                continue;
            };
            let Some(end) = after_quote.find('"') else {
                continue;
            };
            let path = &after_quote[..end];
            // An example in a doc comment (`.route("...", ...)`).
            if !path.starts_with('/') {
                continue;
            }
            // The method router: up to the parenthesis that closes `.route(`.
            let mut depth = 1usize;
            let mut body = String::new();
            for ch in after_quote[end + 1..].chars() {
                match ch {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    break;
                }
                body.push(ch);
            }
            let mut methods = Vec::new();
            for method in ["get", "post", "put", "delete", "patch"] {
                let call = format!("{method}(");
                let mut from = 0;
                while let Some(found) = body[from..].find(&call) {
                    let at = from + found;
                    let standalone = body[..at]
                        .chars()
                        .next_back()
                        .is_none_or(|ch| !(ch.is_alphanumeric() || ch == '_'));
                    if standalone && !methods.contains(&method) {
                        methods.push(method);
                    }
                    from = at + call.len();
                }
            }
            if methods.is_empty() {
                unreadable.push(format!(
                    "{relative}: .route(\"{path}\", ...) names no method"
                ));
            }
            for method in methods {
                routes.push(DeclaredRoute {
                    file: relative.clone(),
                    method: method.to_uppercase(),
                    path: path.to_string(),
                });
            }
        }
    }
    routes.sort();
    routes.dedup();
    (routes, unreadable)
}

/// `path` with every `{parameter}` filled in.
fn concrete_path(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if segment.starts_with("{*") {
                "x"
            } else if segment.starts_with('{') {
                "1"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn route_request(route: &DeclaredRoute, token: Option<&str>) -> HttpRequest<Body> {
    let mut request = HttpRequest::builder()
        .method(route.method.as_str())
        .uri(concrete_path(&route.path))
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1);
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    if route.method == "GET" {
        request.body(Body::empty()).unwrap()
    } else {
        request
            .header("content-type", "application/json")
            .body(Body::from("{}"))
            .unwrap()
    }
}

/// Status and JSON body (`Null` when the body is not JSON) of one call.
async fn route_answer(
    router: &Router,
    route: &DeclaredRoute,
    token: Option<&str>,
) -> (StatusCode, serde_json::Value) {
    let response = router
        .clone()
        .oneshot(route_request(route, token))
        .await
        .unwrap();
    let status = response.status();
    // An event stream never ends; its status is all that is needed.
    let is_stream = response
        .headers()
        .get("content-type")
        .is_some_and(|value| value.as_bytes().starts_with(b"text/event-stream"));
    if is_stream {
        return (status, serde_json::Value::Null);
    }
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

/// Every router the two servers mount (`bin/banto-serve.rs`, `src-tauri`'s
/// `start_embedded_server`): `api_router` and the ones merged next to it.
fn every_mounted_router(bench: &UserSessionsBench) -> Router {
    // (`mut` is unused in a preset without the config drafts and comments.)
    #[allow(unused_mut)]
    let mut router = bench
        .router
        .clone()
        .merge(resources_router(
            AppResources::new(&bench.pool, &bench.events),
            bench.audit.clone(),
            bench.auth.clone(),
        ))
        .merge(message_overrides_api_router(
            crate::open_message_overrides(&bench.pool).expect("open_message_overrides"),
            bench.audit.clone(),
            bench.auth.clone(),
        ));
    // [scaffold:config-drafts] begin
    router = router.merge(config_router(
        ConfigDraftsService::new(bench.pool.clone(), crate::config_targets()),
        bench.audit.clone(),
        bench.auth.clone(),
        bench.events.clone(),
    ));
    // [scaffold:config-drafts] end
    // [scaffold:comments] begin
    router = router.merge(comments_api_router(
        crate::comment_wiring::CommentsService::new(bench.pool.clone()),
        crate::comment_wiring::CommentParents::new(
            crate::items::ItemsService::new(bench.pool.clone()),
            AppResources::new(&bench.pool, &bench.events),
        ),
        bench.audit.clone(),
        bench.auth.clone(),
        bench.events.clone(),
    ));
    // [scaffold:comments] end
    router
}

/// The routes that take a session whose account must change its password
/// (conventions section 6). Nothing else may.
const PASSWORD_CHANGE_ROUTES: &[(&str, &str)] = &[
    ("GET", "/api/auth/check"),
    ("GET", "/api/auth/identity"),
    ("POST", "/api/auth/change-password"),
    ("POST", "/api/auth/logout"),
];

/// The routes that need no session at all (they answer something other than
/// `401` without a token). A session with a pending password change gets
/// from them exactly what a visitor without a session gets.
const SESSIONLESS_ROUTES: &[(&str, &str)] = &[
    ("POST", "/api/auth/login"),
    ("GET", "/api/auth/status"),
    ("POST", "/api/auth/grant/{kind}"),
    ("GET", "/api/health"),
    ("GET", "/api/health/ready"),
    ("GET", "/api/login-notice"),
    ("GET", "/api/message-overrides"),
];

/// Source files whose routes this app's servers do not mount: the issuer's
/// routes (feature `identity`, which the template does not turn on), the
/// config drafts in a preset without them, and routes that only appear in
/// documentation examples. A route of any OTHER file that answers `404` is a
/// failure - it would otherwise be skipped without anybody noticing.
const FILES_NOT_MOUNTED_HERE: &[&str] = &[
    "crates/banto-server/src/identity.rs",
    "crates/banto-server/src/routes/config_drafts.rs",
];

/// Issue #1351, the gate itself: a session whose account must change its
/// password is answered `403` `password_change_required` by EVERY route that
/// needs a session, except the four that exist to get out of that state.
/// The routes come from the sources ([`declared_routes`]), so one added
/// later is checked without being listed here; a new route that needs no
/// session has to be added to [`SESSIONLESS_ROUTES`] by hand.
#[tokio::test]
async fn a_pending_password_change_is_refused_on_every_route_but_the_named_ones() {
    let bench = user_sessions_bench().await;
    let router = every_mounted_router(&bench);
    let operator = rest_login(&router, "operator", REVOCATION_PASSWORD, false).await;

    // An account created over REST with the mark logs in...
    let created = router
        .clone()
        .oneshot(post_json_auth(
            "/api/users",
            &operator,
            json!({
                "username": "newcomer",
                "password": "temporary-pass-1",
                "displayName": "新人",
                "role": "admin",
                "mustChangePassword": true,
            }),
        ))
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let marked = rest_login(&router, "newcomer", "temporary-pass-1", false).await;
    let other_device = rest_login(&router, "newcomer", "temporary-pass-1", true).await;

    let (routes, unreadable) = declared_routes();
    assert!(
        unreadable.is_empty(),
        "route declarations this test cannot read: {unreadable:#?}"
    );
    let is = |list: &[(&str, &str)], route: &DeclaredRoute| {
        list.contains(&(route.method.as_str(), route.path.as_str()))
    };
    let pending = |status: StatusCode, body: &serde_json::Value| {
        status == StatusCode::FORBIDDEN
            && body["kind"] == banto_server::PASSWORD_CHANGE_REQUIRED_KIND
    };

    // ...and is refused everywhere a session is needed.
    let mut refused = Vec::new();
    let mut seen_named = Vec::new();
    let mut seen_sessionless = Vec::new();
    for route in &routes {
        let (anonymous, _) = route_answer(&router, route, None).await;
        if is(PASSWORD_CHANGE_ROUTES, route) {
            seen_named.push((route.method.as_str(), route.path.as_str()));
            continue;
        }
        // (A sessionless route may answer `404` itself: an unknown grant.)
        if anonymous == StatusCode::NOT_FOUND && !is(SESSIONLESS_ROUTES, route) {
            assert!(
                FILES_NOT_MOUNTED_HERE.contains(&route.file.as_str()),
                "{route:?} is declared but answers 404: mount it in `every_mounted_router`"
            );
            continue;
        }
        let (status, body) = route_answer(&router, route, Some(&marked)).await;
        if anonymous != StatusCode::UNAUTHORIZED {
            assert!(
                is(SESSIONLESS_ROUTES, route),
                "{route:?} answers {anonymous} without a session: if that is meant, add it to \
                 SESSIONLESS_ROUTES"
            );
            assert!(!pending(status, &body), "{route:?}");
            seen_sessionless.push((route.method.as_str(), route.path.as_str()));
            continue;
        }
        assert!(
            pending(status, &body),
            "{route:?} answered {status} {body} to a session with a pending password change"
        );
        assert_eq!(
            body["message"],
            banto_server::PASSWORD_CHANGE_REQUIRED_MESSAGE
        );
        refused.push(route.clone());
    }
    // The lists above name real routes (a renamed route must not leave a
    // stale exemption behind), and the scan did find the app's routes.
    seen_named.sort();
    let mut named = PASSWORD_CHANGE_ROUTES.to_vec();
    named.sort();
    assert_eq!(seen_named, named);
    seen_sessionless.sort();
    let mut sessionless = SESSIONLESS_ROUTES.to_vec();
    sessionless.sort();
    assert_eq!(seen_sessionless, sessionless);
    assert!(
        refused.len() >= 50,
        "only {} routes: {refused:#?}",
        refused.len()
    );
    for needed in [
        ("GET", "/api/users"),
        ("PUT", "/api/users/{id}/must-change-password"),
        ("GET", "/api/events"),
        ("GET", "/api/ui-settings/{key}"),
        ("POST", "/api/backups/restore"),
        ("GET", "/api/backups/{fileName}"),
        ("GET", "/api/audit-log/config"),
        ("GET", "/api/machine-tokens"),
    ] {
        assert!(
            refused
                .iter()
                .any(|route| (route.method.as_str(), route.path.as_str()) == needed),
            "{needed:?} was not among the refused routes: {refused:#?}"
        );
    }
    // The refusals are not audited (like a `401`).
    let rows = audit_rows_as(&router, &operator).await;
    assert!(
        rows.iter()
            .all(|row| row["actorUsername"] != "newcomer" || row["action"] == "login"),
        "{rows:#?}"
    );

    // The named routes answer it.
    assert!(rest_check(&router, &marked).await);
    let identity = body_json(
        router
            .clone()
            .oneshot(get_auth("/api/auth/identity", &marked))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(identity["id"], "newcomer");
    assert_eq!(identity["passwordChangeRequired"], true);
    assert_eq!(identity["permissions"], json!([]));

    // The change: the same password is refused while the mark is set...
    let change = |token: &str, current: &str, new: &str| {
        let request = post_json_auth(
            "/api/auth/change-password",
            token,
            json!({ "currentPassword": current, "newPassword": new }),
        );
        let router = router.clone();
        async move {
            let response = router.oneshot(request).await.unwrap();
            (response.status(), body_json(response).await)
        }
    };
    let (status, body) = change(&marked, "temporary-pass-1", "temporary-pass-1").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["field_errors"][0]["field"], "newPassword");
    let (status, body) = change(&marked, "wrong-password", "my-own-password-1").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["field_errors"][0]["field"], "currentPassword");
    assert_eq!(
        identity_of(&router, &marked).await["passwordChangeRequired"],
        true
    );

    // ...and a real one clears it: the SAME session now works everywhere,
    let (status, body) = change(&marked, "temporary-pass-1", "my-own-password-1").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let identity = identity_of(&router, &marked).await;
    assert!(
        identity.get("passwordChangeRequired").is_none(),
        "{identity}"
    );
    // (The reads only: this is not the place to delete accounts or to take
    // backups. One guard decides for every method of a router.)
    for route in refused.iter().filter(|route| route.method == "GET") {
        let (status, body) = route_answer(&router, route, Some(&marked)).await;
        assert!(!pending(status, &body), "{route:?} after the change");
        assert_ne!(
            status,
            StatusCode::UNAUTHORIZED,
            "{route:?} after the change"
        );
    }
    assert_eq!(
        status_of(&router, get_auth("/api/users", &marked)).await,
        StatusCode::OK
    );
    // the account's other session ended,
    assert_eq!(
        status_of(&router, get_auth("/api/users", &other_device)).await,
        StatusCode::UNAUTHORIZED
    );
    // and the row says so.
    let row = user_row(&router, &operator, "newcomer").await;
    assert_eq!(row["mustChangePassword"], false);

    // The audit rows: the creation names the mark, the change names nothing.
    let rows = audit_rows_as(&router, &operator).await;
    let create = rows
        .iter()
        .find(|row| row["action"] == "create" && row["resource"] == "users")
        .expect("the create row");
    let detail: serde_json::Value =
        serde_json::from_str(create["detail"].as_str().unwrap()).unwrap();
    assert!(
        detail["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|change| change["field"] == "mustChangePassword" && change["after"] == true),
        "{detail}"
    );
    let changed = rows
        .iter()
        .find(|row| row["action"] == "password_change")
        .expect("the password_change row");
    assert_eq!(changed["actorUsername"], "newcomer");
    assert_eq!(changed["detail"], serde_json::Value::Null);
    let text = serde_json::to_string(&rows).unwrap();
    assert!(!text.contains("temporary-pass") && !text.contains("my-own-password"));

    // Logout, the fourth named route, with a session that is marked again.
    let newcomer_id = row["id"].as_i64().unwrap();
    let marked_again = mark_over_rest(&router, &operator, newcomer_id, true).await;
    assert_eq!(marked_again.0, StatusCode::OK, "{}", marked_again.1);
    let session = rest_login(&router, "newcomer", "my-own-password-1", false).await;
    assert_eq!(
        route_answer(
            &router,
            &DeclaredRoute {
                file: String::new(),
                method: "GET".into(),
                path: "/api/users".into(),
            },
            Some(&session),
        )
        .await
        .1["kind"],
        banto_server::PASSWORD_CHANGE_REQUIRED_KIND
    );
    let logout = router
        .clone()
        .oneshot(post_json_auth("/api/auth/logout", &session, json!({})))
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    assert!(!rest_check(&router, &session).await);
    let rows = audit_rows_as(&router, &operator).await;
    let logouts: Vec<_> = rows
        .iter()
        .filter(|row| row["action"] == "logout" && row["actorUsername"] == "newcomer")
        .collect();
    assert_eq!(
        logouts.len(),
        1,
        "the logout of a marked session is audited"
    );
}

async fn identity_of(router: &Router, token: &str) -> serde_json::Value {
    body_json(
        router
            .clone()
            .oneshot(get_auth("/api/auth/identity", token))
            .await
            .unwrap(),
    )
    .await
}

/// The `GET /api/users` row of `username`, read as `admin`.
async fn user_row(router: &Router, admin: &str, username: &str) -> serde_json::Value {
    let list = body_json(
        router
            .clone()
            .oneshot(get_auth("/api/users", admin))
            .await
            .unwrap(),
    )
    .await;
    list.as_array()
        .unwrap()
        .iter()
        .find(|row| row["username"] == username)
        .unwrap_or_else(|| panic!("no row of {username}: {list}"))
        .clone()
}

/// `PUT /api/users/{id}/must-change-password`.
async fn mark_over_rest(
    router: &Router,
    token: &str,
    id: i64,
    required: bool,
) -> (StatusCode, serde_json::Value) {
    let response = router
        .clone()
        .oneshot(put_json(
            &format!("/api/users/{id}/must-change-password"),
            token,
            json!({ "mustChangePassword": required }),
        ))
        .await
        .unwrap();
    (response.status(), body_json(response).await)
}

/// Issue #1351 (cross-review of PR #1435): an app that builds its
/// `AuthState` by hand and forgets `with_password_change_reader`. The routes
/// that set the mark bring the enforcement with them - to every clone of the
/// state, the routes of other routers included - so the account cannot just
/// log in again with the temporary password and go on.
#[tokio::test]
async fn a_hand_built_auth_state_enforces_the_mark_its_users_router_sets() {
    let pool = migrate_memory().await.expect("migrate_memory");
    let users = reserved_users(&pool);
    let audit = AuditLogService::new(pool.clone());
    for name in ["operator", "target"] {
        users
            .create_user(name, REVOCATION_PASSWORD, name, Role::Admin)
            .await
            .unwrap();
    }
    let target_id = users.get_by_username("target").await.unwrap().unwrap().id;
    let auth = AuthState::new(
        audited_credential_verifier(users.clone(), audit.clone()),
        SessionValidation::lookup(banto_server::routes::user_session_lookup(users.clone())),
    );
    // An app's own route, guarded by a clone made before `users_router`.
    let router = axum::Router::new()
        .route("/api/own", axum::routing::get(|| async { "data" }))
        .layer(axum::middleware::from_fn_with_state(
            auth.clone(),
            banto_server::require_auth,
        ))
        .merge(banto_server::routes::users_router(
            users,
            audit,
            auth.clone(),
        ));
    let status_of = |token: String| {
        let router = router.clone();
        async move {
            let response = router.oneshot(get_auth("/api/own", &token)).await.unwrap();
            response.status()
        }
    };

    let operator = auth.login("operator", REVOCATION_PASSWORD).await.unwrap();
    let old = auth.login("target", REVOCATION_PASSWORD).await.unwrap();
    assert_eq!(status_of(old.clone()).await, StatusCode::OK);
    let response = router
        .clone()
        .oneshot(put_json(
            &format!("/api/users/{target_id}/must-change-password"),
            &operator,
            json!({ "mustChangePassword": true }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    assert_eq!(status_of(old).await, StatusCode::UNAUTHORIZED);
    let fresh = auth.login("target", REVOCATION_PASSWORD).await.unwrap();
    assert_eq!(status_of(fresh).await, StatusCode::FORBIDDEN);
    assert_eq!(status_of(operator).await, StatusCode::OK);
}

/// Issue #1351: `PUT /api/users/{id}/must-change-password` and the
/// `mustChangePassword` of a reset over REST - the admin floor, the refusals,
/// the `409`, what happens to the account's sessions, and the audit rows.
#[tokio::test]
async fn the_mark_is_set_and_cleared_over_rest() {
    let (router, users) = router_with_user_sessions().await;
    let operator = rest_login(&router, "operator", REVOCATION_PASSWORD, false).await;
    let bystander = rest_login(&router, "bystander", REVOCATION_PASSWORD, false).await;
    let old_session = rest_login(&router, "target", REVOCATION_PASSWORD, true).await;
    let operator_id = users.get_by_username("operator").await.unwrap().unwrap().id;
    let target_id = users.get_by_username("target").await.unwrap().unwrap().id;
    let builtin_id = user_row(&router, &operator, "admin").await["id"]
        .as_i64()
        .unwrap();
    let path = format!("/api/users/{target_id}/must-change-password");
    let call = |token: &str, path: &str, body: serde_json::Value| {
        let request = put_json(path, token, body);
        let router = router.clone();
        async move {
            let response = router.oneshot(request).await.unwrap();
            (response.status(), body_json(response).await)
        }
    };

    // The admin floor.
    let (status, body) = call(&bystander, &path, json!({ "mustChangePassword": true })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["kind"], "forbidden");
    // Oneself, the built-in row, nobody, a stale version: nothing changes.
    let (status, _) = mark_over_rest(&router, &operator, operator_id, true).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let (status, body) = mark_over_rest(&router, &operator, builtin_id, true).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, _) = mark_over_rest(&router, &operator, 9999, true).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = call(
        &operator,
        &path,
        json!({ "mustChangePassword": true, "version": 99 }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["current"]["mustChangePassword"], false);
    assert_eq!(
        status_of(&router, get_auth("/api/users", &old_session)).await,
        StatusCode::OK
    );

    // Set: the row with its permissions, a bumped version...
    let (status, body) = call(
        &operator,
        &path,
        json!({ "mustChangePassword": true, "version": 1 }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["mustChangePassword"], true);
    assert_eq!(body["version"], 2);
    assert_eq!(body["permissions"], json!([]));
    // ...the session from before the mark has ended,
    assert_eq!(
        status_of(&router, get_auth("/api/users", &old_session)).await,
        StatusCode::UNAUTHORIZED
    );
    // and one from a login after it is held to the mark.
    let session = rest_login(&router, "target", REVOCATION_PASSWORD, false).await;
    let refused = router
        .clone()
        .oneshot(get_auth("/api/users", &session))
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        body_json(refused).await["kind"],
        banto_server::PASSWORD_CHANGE_REQUIRED_KIND
    );
    // Asked again: the same row, and no second audit row (below).
    let (status, body) = mark_over_rest(&router, &operator, target_id, true).await;
    assert_eq!((status, &body["version"]), (StatusCode::OK, &json!(2)));

    // Cleared: the SAME session works (the epoch did not move).
    let (status, body) = mark_over_rest(&router, &operator, target_id, false).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["mustChangePassword"], false);
    assert_eq!(
        status_of(&router, get_auth("/api/users", &session)).await,
        StatusCode::OK
    );

    // A reset with the mark sets it; one without clears it.
    let reset = |must_change: Option<bool>| {
        let mut body = json!({ "newPassword": "temporary-pass-1" });
        if let Some(must_change) = must_change {
            body["mustChangePassword"] = json!(must_change);
        }
        let request = post_json_auth(
            &format!("/api/users/{target_id}/reset-password"),
            &operator,
            body,
        );
        let router = router.clone();
        async move { router.oneshot(request).await.unwrap().status() }
    };
    assert_eq!(reset(Some(true)).await, StatusCode::OK);
    assert_eq!(
        user_row(&router, &operator, "target").await["mustChangePassword"],
        true
    );
    let session = rest_login(&router, "target", "temporary-pass-1", false).await;
    assert_eq!(
        status_of(&router, get_auth("/api/users", &session)).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(reset(None).await, StatusCode::OK);
    assert_eq!(
        user_row(&router, &operator, "target").await["mustChangePassword"],
        false
    );
    assert_eq!(reset(None).await, StatusCode::OK);

    // The audit rows of `target`, oldest first.
    let rows = audit_rows_as(&router, &operator).await;
    let target_entity = target_id.to_string();
    let mut rows: Vec<_> = rows
        .iter()
        .filter(|row| {
            row["resource"] == "users"
                && row["entityId"] == target_entity.as_str()
                && row["action"] != "denied"
        })
        .collect();
    rows.sort_by_key(|row| row["id"].as_i64());
    let summary: Vec<(String, serde_json::Value)> = rows
        .iter()
        .map(|row| {
            let changes = row["detail"]
                .as_str()
                .map(|detail| serde_json::from_str::<serde_json::Value>(detail).unwrap())
                .map(|detail| detail["changes"].clone())
                .unwrap_or(serde_json::Value::Null);
            (row["action"].as_str().unwrap().to_string(), changes)
        })
        .collect();
    let mark = |before: bool, after: bool| json!([{ "field": "mustChangePassword", "before": before, "after": after }]);
    assert_eq!(
        summary,
        vec![
            ("require_password_change".to_string(), mark(false, true)),
            ("clear_password_change".to_string(), mark(true, false)),
            ("password_reset".to_string(), mark(false, true)),
            ("password_reset".to_string(), mark(true, false)),
            // A reset that leaves the mark alone says only that it happened.
            ("password_reset".to_string(), serde_json::Value::Null),
        ]
    );
    assert!(!serde_json::to_string(&rows)
        .unwrap()
        .contains("temporary-pass"));
}
