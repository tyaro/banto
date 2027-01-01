//! Issue #1365 (docs/design/record-comments-design.md §4.2-4.3):
//! `/api/comments*` as THIS app mounts it ([`comments_api_router`]) - the
//! floors, who the writer is, what a refusal shows, the audit rows and the
//! change event. The rules themselves are tested in
//! `comment_wiring/tests.rs`; the Tauri twins in `src-tauri`'s
//! `tests/comments.rs` against the same JSON.

use super::*;
// Named here too: a preset's import pruning of `rest/mod.rs` and of
// `rest/tests.rs` must not matter.
use crate::audit::AuditLogService;
use crate::comment_wiring::{
    with_comment_interrupt_for_tests, with_comment_refusal_for_tests, CommentAccess, CommentCaller,
    CommentInterrupt, CommentParents, CommentsService,
};
use crate::items::{ItemInput, ItemsService};
use crate::resources::AppResources;
use crate::users::{PermissionCatalog, PermissionKey, Role, UsersService};
use axum::http::StatusCode;
use banto_core::ListParams;
use banto_server::{GrantKind, GrantSpec, ServerEvent};
use serde_json::{json, Value};
use tokio::sync::broadcast;

const SECRET: &str = "the text of the comment";

struct Bench {
    router: Router,
    db: banto_storage::Db,
    audit: AuditLogService,
    auth: AuthState,
    users: UsersService,
    items: ItemsService,
    events: broadcast::Receiver<ServerEvent>,
    admin: String,
    alice: String,
    bob: String,
    viewer: String,
}

/// Accounts `manager` (admin), `alice` and `bob` (editors), `viewer`; items
/// 1 and 2, whose deletes go to the trash.
async fn bench() -> Bench {
    let pool = migrate_memory().await.expect("migrate_memory");
    let users = reserved_users(&pool).with_permission_catalog(
        PermissionCatalog::empty()
            .register("notes.use", "perm.notes", "perm.notes_desc")
            .unwrap(),
    );
    let audit = AuditLogService::new(pool.clone());
    for (name, role) in [
        ("manager", Role::Admin),
        ("alice", Role::Editor),
        ("bob", Role::Editor),
        ("viewer", Role::Viewer),
    ] {
        users
            .create_user(name, "password123", &format!("{name} さん"), role)
            .await
            .expect("create user");
    }
    let auth = user_auth_state(users.clone(), audit.clone());
    let mut tokens = Vec::new();
    for name in ["manager", "alice", "bob", "viewer"] {
        tokens.push(auth.login(name, "password123").await.expect("login"));
    }
    let (events, events_rx) = broadcast::channel(16);
    let items = ItemsService::new(pool.clone()).with_trash();
    for name in ["one", "two"] {
        items
            .create(ItemInput {
                name: name.to_string(),
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .expect("an item");
    }
    let router = router_with(&pool, &items, &audit, &auth, &events);
    Bench {
        router,
        db: pool,
        audit,
        auth,
        users,
        items,
        events: events_rx,
        admin: tokens.remove(0),
        alice: tokens.remove(0),
        bob: tokens.remove(0),
        viewer: tokens.remove(0),
    }
}

fn router_with(
    pool: &banto_storage::Db,
    items: &ItemsService,
    audit: &AuditLogService,
    auth: &AuthState,
    events: &broadcast::Sender<ServerEvent>,
) -> Router {
    comments_api_router(
        CommentsService::new(pool.clone()),
        CommentParents::new(items.clone(), AppResources::new(pool, events)),
        audit.clone(),
        auth.clone(),
        events.clone(),
    )
}

fn request(
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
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

async fn call_on(router: &Router, request: HttpRequest<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn list_path(item: &str) -> String {
    format!("/api/comments?resource=items&resourceId={item}")
}

impl Bench {
    async fn call(&self, request: HttpRequest<Body>) -> (StatusCode, Value) {
        call_on(&self.router, request).await
    }

    async fn list(&self, token: Option<&str>, item: &str) -> (StatusCode, Value) {
        self.call(request("GET", &list_path(item), token, None))
            .await
    }

    async fn create(&self, token: Option<&str>, item: &str, body: &str) -> (StatusCode, Value) {
        self.call(request(
            "POST",
            "/api/comments",
            token,
            Some(json!({ "resource": "items", "resourceId": item, "body": body })),
        ))
        .await
    }

    /// A comment `token` wrote on `item`: `(id, version)`.
    async fn written(&self, token: &str, item: &str) -> (i64, i64) {
        let (status, body) = self.create(Some(token), item, SECRET).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        (
            body["id"].as_i64().unwrap(),
            body["version"].as_i64().unwrap(),
        )
    }

    async fn update(&self, token: Option<&str>, id: i64, version: i64) -> (StatusCode, Value) {
        self.call(request(
            "PUT",
            &format!("/api/comments/{id}"),
            token,
            Some(json!({ "version": version, "body": "edited" })),
        ))
        .await
    }

    async fn delete(&self, token: Option<&str>, id: i64, version: i64) -> (StatusCode, Value) {
        self.call(request(
            "DELETE",
            &format!("/api/comments/{id}?version={version}"),
            token,
            None,
        ))
        .await
    }

    /// The audit rows of resource `comments`, oldest first, as JSON.
    async fn audit_rows(&self) -> Vec<Value> {
        let mut rows = self
            .audit
            .list(ListParams::default())
            .await
            .expect("audit list")
            .rows;
        rows.retain(|row| row.resource == "comments");
        rows.sort_by_key(|row| row.id);
        // `detail` is stored as JSON text: parsed here, to compare values.
        rows.iter()
            .map(|row| {
                let mut row = serde_json::to_value(row).unwrap();
                if let Some(detail) = row["detail"].as_str() {
                    row["detail"] = serde_json::from_str(detail).unwrap();
                }
                row
            })
            .collect()
    }

    async fn stored(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM record_comments")
            .fetch_one(self.db.as_sqlite().unwrap())
            .await
            .unwrap()
    }

    /// The events sent since the last call.
    fn sent(&mut self) -> Vec<ServerEvent> {
        let mut sent = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            sent.push(event);
        }
        sent
    }

    /// A session of grant `kind` with `role`, marked as the built-in
    /// `admin`'s in the audit log or not.
    fn grant(&self, kind: GrantKind, id: &str, role: &str, as_builtin_admin: bool) -> String {
        let mut spec = GrantSpec::new(
            kind.clone(),
            Identity {
                id: id.to_string(),
                name: id.to_string(),
                role: role.to_string(),
                // A grant is no account, whatever its identity carries.
                account_id: Some("uid-of-a-grant".to_string()),
            },
            std::sync::Arc::new(|| Box::pin(async { Ok(true) })),
        );
        spec.audit_as_builtin_admin = as_builtin_admin;
        self.auth
            .issue_grant_token(&spec, self.auth.grant_generation(&kind))
            .expect("a grant token")
    }
}

fn assert_no_text(status: StatusCode, body: &Value) {
    let text = body.to_string();
    assert!(
        !text.contains(SECRET) && !text.contains("alice") && !text.contains("current"),
        "{status}: {text}"
    );
}

/// The floors: no session is `401`, a viewer reads and does not write (with a
/// `denied` row), an editor writes. The wire shape of a comment.
#[tokio::test]
async fn comments_floors_and_wire_shape() {
    let mut bench = bench().await;
    let (id, version) = bench.written(&bench.alice, "1").await;

    for (status, body) in [
        bench.list(None, "1").await,
        bench.create(None, "1", "x").await,
        bench.update(None, id, version).await,
        bench.delete(None, id, version).await,
    ] {
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_no_text(status, &body);
    }

    let (status, page) = bench.list(Some(&bench.viewer), "1").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["hasMore"], false);
    let row = &page["rows"][0];
    assert_eq!(
        row,
        &json!({
            "id": id,
            "resource": "items",
            "resourceId": "1",
            "body": SECRET,
            "authorUsername": "alice",
            "authorName": "alice さん",
            "createdAt": row["createdAt"],
            "updatedAt": null,
            "version": 1,
            "canEdit": false,
            "canDelete": false,
        })
    );
    bench.sent();
    let before = bench.audit_rows().await.len();
    for (status, body) in [
        bench.create(Some(&bench.viewer), "1", "x").await,
        bench.update(Some(&bench.viewer), id, version).await,
        bench.delete(Some(&bench.viewer), id, version).await,
    ] {
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_no_text(status, &body);
    }
    let rows = bench.audit_rows().await;
    assert_eq!(rows.len(), before + 3);
    assert!(rows[before..]
        .iter()
        .all(|row| row["result"] == "denied" && row["actorUsername"] == "viewer"));
    assert!(bench.sent().is_empty(), "a refusal sends no event");
    assert_eq!(bench.stored().await, 1);

    // Malformed input is the usual error body.
    let (status, _) = bench
        .call(request(
            "GET",
            "/api/comments?resource=items",
            Some(&bench.alice),
            None,
        ))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = bench
        .call(request(
            "DELETE",
            &format!("/api/comments/{id}"),
            Some(&bench.alice),
            None,
        ))
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a delete needs the version"
    );
    let (status, body) = bench.create(Some(&bench.alice), "1", "   ").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, _) = bench
        .create(Some(&bench.alice), "1", &"あ".repeat(70_000))
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(bench.stored().await, 1);
}

/// A viewer-public session gets no comment: not the text, not the names, not
/// how many there are - the answer of a parent that does not exist. A device
/// grant is not viewer-public and reads by its role.
#[tokio::test]
async fn comments_are_not_shown_to_a_viewer_public_session() {
    let bench = bench().await;
    bench.written(&bench.alice, "1").await;

    let public = bench.grant(GrantKind::public_viewer(), "public", "viewer", false);
    let mut answers = Vec::new();
    for item in ["1", "2", "9"] {
        let (status, body) = bench.list(Some(&public), item).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
        assert_no_text(status, &body);
        assert!(body.get("rows").is_none() && body.get("hasMore").is_none());
        answers.push(
            body.to_string()
                .replace(&format!("\"id\":\"{item}\""), "\"id\":\"N\""),
        );
    }
    assert!(
        answers.windows(2).all(|pair| pair[0] == pair[1]),
        "with comments, without, and no such item answer alike: {answers:?}"
    );

    // The kind decides, not the name: an account named like the grant reads.
    bench
        .users
        .create_user("publicreader", "password123", "public", Role::Viewer)
        .await
        .unwrap();
    let named = bench
        .auth
        .login("publicreader", "password123")
        .await
        .unwrap();
    let (status, page) = bench.list(Some(&named), "1").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["rows"].as_array().unwrap().len(), 1);

    let panel = bench.grant(
        GrantKind::new("device_panel").unwrap(),
        "panel",
        "viewer",
        false,
    );
    let (status, page) = bench.list(Some(&panel), "1").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["rows"][0]["body"], SECRET);
}

/// The writer edits and deletes; another editor does neither; an admin
/// deletes and does not edit. A `uid` a client adds to its request changes
/// nothing.
#[tokio::test]
async fn only_the_writer_edits_and_an_admin_may_delete() {
    let mut bench = bench().await;
    let (id, version) = bench.written(&bench.alice, "1").await;

    let alice_uid: String =
        sqlx::query_scalar("SELECT author_uid FROM record_comments WHERE id = ?")
            .bind(id)
            .fetch_one(bench.db.as_sqlite().unwrap())
            .await
            .unwrap();
    assert!(!alice_uid.is_empty());
    bench.sent();

    for token in [&bench.bob, &bench.admin] {
        let (status, body) = bench.update(Some(token), id, version).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        assert_no_text(status, &body);
    }
    let (status, body) = bench.delete(Some(&bench.bob), id, version).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    // Bob writes the writer's id wherever a request could carry one.
    let forged = HttpRequest::builder()
        .method("PUT")
        .uri(format!(
            "/api/comments/{id}?uid={alice_uid}&authorUid={alice_uid}&accountId={alice_uid}"
        ))
        .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
        .header("Authorization", format!("Bearer {}", bench.bob))
        .header("X-Banto-Account-Id", &alice_uid)
        .header("Content-Type", "application/json")
        .body(Body::from(
            json!({
                "version": version,
                "body": "forged",
                "uid": alice_uid,
                "authorUid": alice_uid,
                "accountId": alice_uid,
                "author": { "uid": alice_uid },
            })
            .to_string(),
        ))
        .unwrap();
    let (status, _) = bench.call(forged).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(bench.sent().is_empty());
    // A forged id on a create is not stored either.
    let (status, created) = bench
        .call(request(
            "POST",
            "/api/comments",
            Some(&bench.bob),
            Some(json!({
                "resource": "items", "resourceId": "2", "body": "bob's",
                "authorUid": alice_uid, "authorUsername": "alice", "authorName": "alice さん",
            })),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(created["authorUsername"], "bob");
    let (status, _) = bench
        .update(Some(&bench.alice), created["id"].as_i64().unwrap(), 1)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "alice is not its writer");

    let (status, edited) = bench.update(Some(&bench.alice), id, version).await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["body"], "edited");
    assert_eq!(
        (&edited["canEdit"], &edited["canDelete"]),
        (&json!(true), &json!(true))
    );
    assert!(edited["updatedAt"].is_string());
    let (status, _) = bench
        .delete(Some(&bench.admin), id, edited["version"].as_i64().unwrap())
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // The audit rows: the parent and the length, never the text or an id of
    // the writer; refusals name only the comment.
    let rows = bench.audit_rows().await;
    let shape: Vec<(String, String, Value)> = rows
        .iter()
        .map(|row| {
            (
                row["action"].as_str().unwrap().to_string(),
                row["result"].as_str().unwrap().to_string(),
                row["detail"].clone(),
            )
        })
        .collect();
    let parent = |item: &str, chars: usize| json!({ "parentResource": "items", "parentId": item, "chars": chars });
    let refused = json!({ "commentId": id.to_string(), "reason": "author" });
    let by = |action: &str, result: &str, detail: Value| {
        (action.to_string(), result.to_string(), detail)
    };
    assert_eq!(
        shape,
        vec![
            by("create", "ok", parent("1", SECRET.chars().count())),
            by("denied", "denied", refused.clone()),
            by("denied", "denied", refused.clone()),
            by("denied", "denied", refused.clone()),
            by("denied", "denied", refused),
            by("create", "ok", parent("2", 5)),
            by(
                "denied",
                "denied",
                json!({ "commentId": created["id"].to_string(), "reason": "author" })
            ),
            by("update", "ok", parent("1", 6)),
            by("delete", "ok", parent("1", 6)),
        ]
    );
    for row in &rows {
        let detail = row["detail"].to_string();
        assert!(
            !detail.contains(SECRET) && !detail.contains("edited") && !detail.contains(&alice_uid),
            "{detail}"
        );
        assert_eq!(row["origin"], "rest");
    }
    assert_eq!(rows[0]["entityId"], id.to_string());
    assert_eq!(
        rows[0]["actorUid"], alice_uid,
        "the actor column, as for every write"
    );

    // One event per successful write, with the resource's name only.
    let sent = bench.sent();
    assert_eq!(sent.len(), 3, "{sent:?}");
    for event in sent {
        assert!(!serde_json::to_value(&event)
            .unwrap()
            .to_string()
            .contains("items"));
        assert!(
            matches!(event, ServerEvent::ResourceChanged { resource } if resource == "comments")
        );
    }
}

/// "The writer" is the account, not the name: a new account that got a
/// deleted account's name is not the writer; the same account under another
/// name is.
#[tokio::test]
async fn the_writer_is_the_account_not_the_name() {
    let bench = bench().await;
    let (first, first_version) = bench.written(&bench.alice, "1").await;
    let (second, second_version) = bench.written(&bench.bob, "1").await;
    let pool = bench.db.as_sqlite().unwrap();

    // `alice` is deleted and the name is given to a new account.
    let alice_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'alice'")
        .fetch_one(pool)
        .await
        .unwrap();
    bench.users.delete_user(alice_id, None).await.unwrap();
    bench
        .users
        .create_user("alice", "password456", "alice さん", Role::Editor)
        .await
        .unwrap();
    let new_alice = bench.auth.login("alice", "password456").await.unwrap();
    let (status, page) = bench.list(Some(&new_alice), "1").await;
    assert_eq!(status, StatusCode::OK);
    let row = page["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == first)
        .unwrap();
    assert_eq!(row["authorUsername"], "alice");
    assert_eq!(
        (&row["canEdit"], &row["canDelete"]),
        (&json!(false), &json!(false))
    );
    let (status, body) = bench.update(Some(&new_alice), first, first_version).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, _) = bench.delete(Some(&new_alice), first, first_version).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // `bob` is renamed (the account's id stays) and signs in again.
    sqlx::query(
        "UPDATE users SET username = 'robert', display_name = 'Robert' WHERE username = 'bob'",
    )
    .execute(pool)
    .await
    .unwrap();
    let robert = bench.auth.login("robert", "password123").await.unwrap();
    let (status, edited) = bench.update(Some(&robert), second, second_version).await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(
        edited["authorUsername"], "bob",
        "the name it was written under"
    );
    let (status, _) = bench
        .delete(Some(&robert), second, edited["version"].as_i64().unwrap())
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// Sessions without an account write by their role but are nobody's writer:
/// a device grant, a grant recorded as the built-in `admin`. Two of them are
/// never "the same person".
#[tokio::test]
async fn a_grant_session_cannot_edit_even_what_it_wrote() {
    let bench = bench().await;
    let panel = bench.grant(
        GrantKind::new("device_panel").unwrap(),
        "panel",
        "editor",
        false,
    );
    let other_panel = bench.grant(
        GrantKind::new("device_other").unwrap(),
        "panel",
        "editor",
        false,
    );
    let commissioning = bench.grant(
        GrantKind::new("commissioning").unwrap(),
        "setup",
        "admin",
        true,
    );

    let (status, created) = bench.create(Some(&panel), "1", "from the panel").await;
    assert_eq!(status, StatusCode::OK, "{created}");
    assert_eq!(
        (&created["canEdit"], &created["canDelete"]),
        (&json!(false), &json!(false))
    );
    let id = created["id"].as_i64().unwrap();
    let stored: Option<String> =
        sqlx::query_scalar("SELECT author_uid FROM record_comments WHERE id = ?")
            .bind(id)
            .fetch_one(bench.db.as_sqlite().unwrap())
            .await
            .unwrap();
    assert_eq!(
        stored, None,
        "the identity's `accountId` of a grant is not used"
    );

    for token in [&panel, &other_panel, &commissioning] {
        let (status, body) = bench.update(Some(token), id, 1).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }
    let (status, _) = bench.delete(Some(&panel), id, 1).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, by_admin) = bench
        .create(Some(&commissioning), "1", "from the setup")
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (&by_admin["canEdit"], &by_admin["canDelete"]),
        (&json!(false), &json!(true))
    );
    let (status, _) = bench
        .update(Some(&commissioning), by_admin["id"].as_i64().unwrap(), 1)
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "not the writer of its own comment"
    );
    let (status, _) = bench.delete(Some(&commissioning), id, 1).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "an admin deletes");
}

/// A joining app's session (ADR-0042): no `users` row behind it, the id is
/// the assertion's `sub`. The same `sub` is the writer under another name;
/// another `sub` under the same name is not.
#[tokio::test]
async fn a_session_vouched_for_by_an_issuer_is_the_writer_by_its_sub() {
    let bench = bench().await;
    // What a joining app's `AuthState` holds per session, as far as the audit
    // actor reads it: an account session without a local stamp whose
    // `accountId` is the `sub`. (The template does not build the `identity`
    // feature; the exchange itself is tested in `banto-server`.)
    let auth = AuthState::new(
        |username: String, password: String| {
            Box::pin(async move {
                let (name, sub) = password.split_once(':')?;
                Some(Identity {
                    id: username,
                    name: name.to_string(),
                    role: "editor".to_string(),
                    account_id: Some(sub.to_string()),
                })
            })
        },
        SessionValidation::DisabledNoRevocation,
    );
    let (events, _rx) = broadcast::channel(4);
    let router = router_with(&bench.db, &bench.items, &bench.audit, &auth, &events);
    let carol = auth.login("carol", "Carol:sub-1").await.unwrap();
    let carol_renamed = auth.login("caroline", "Caroline:sub-1").await.unwrap();
    let other_carol = auth.login("carol", "Carol:sub-2").await.unwrap();

    let (status, created) = call_on(
        &router,
        request(
            "POST",
            "/api/comments",
            Some(&carol),
            Some(json!({ "resource": "items", "resourceId": "1", "body": "joined" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let id = created["id"].as_i64().unwrap();
    let put = |token: &str, version: i64| {
        request(
            "PUT",
            &format!("/api/comments/{id}"),
            Some(token),
            Some(json!({ "version": version, "body": "edited" })),
        )
    };
    let (status, _) = call_on(&router, put(&other_carol, 1)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the same name, another sub");
    let (status, edited) = call_on(&router, put(&carol_renamed, 1)).await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    // An account of THIS database is not that writer.
    let (status, _) = bench.update(Some(&bench.alice), id, 2).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

fn refuse_reading_item_1(
    access: CommentAccess,
    _: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> bool {
    access == CommentAccess::Read && resource == "items" && resource_id == "1"
}

/// The parent: missing, in the trash, not canonical, not supported, hidden by
/// the hook. Walking comment ids tells nothing about parents or texts.
#[tokio::test]
async fn comments_of_a_parent_out_of_reach_answer_like_none() {
    let mut bench = bench().await;
    let (hidden, hidden_version) = bench.written(&bench.alice, "1").await;
    let (trashed, trashed_version) = bench.written(&bench.alice, "2").await;
    bench.sent();
    let before = bench.audit_rows().await.len();

    for (path, expected) in [
        (
            "/api/comments?resource=users&resourceId=1",
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/comments?resource=items&resourceId=01",
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/comments?resource=items&resourceId=abc",
            StatusCode::BAD_REQUEST,
        ),
        (
            "/api/comments?resource=items&resourceId=999",
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (status, body) = bench
            .call(request("GET", path, Some(&bench.alice), None))
            .await;
        assert_eq!(status, expected, "{path}: {body}");
        assert_no_text(status, &body);
    }
    for (resource, item, expected) in [
        ("users", "1", StatusCode::BAD_REQUEST),
        ("items", "01", StatusCode::BAD_REQUEST),
        ("items", "999", StatusCode::NOT_FOUND),
    ] {
        let (status, _) = bench
            .call(request(
                "POST",
                "/api/comments",
                Some(&bench.alice),
                Some(json!({ "resource": resource, "resourceId": item, "body": "x" })),
            ))
            .await;
        assert_eq!(status, expected, "{resource}/{item}");
    }

    bench.items.delete_as(2, None, Some("bob")).await.unwrap();
    let (status, body) = bench.list(Some(&bench.alice), "2").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_no_text(status, &body);
    let (status, _) = bench.create(Some(&bench.alice), "2", "x").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // By id, as the writer and with a stale version: a comment of a trashed
    // parent, one of a hidden parent and an id never used answer alike.
    let router = bench.router.clone();
    let alice = bench.alice.clone();
    let admin = bench.admin.clone();
    let answers = with_comment_refusal_for_tests(refuse_reading_item_1, async move {
        let mut answers = Vec::new();
        for (id, version) in [
            (hidden, hidden_version),
            (hidden, hidden_version + 3),
            (trashed, trashed_version),
            (trashed, trashed_version + 3),
            (4242, 1),
        ] {
            for token in [&alice, &admin] {
                for (method, path, body) in [
                    (
                        "PUT",
                        format!("/api/comments/{id}"),
                        Some(json!({ "version": version, "body": "edited" })),
                    ),
                    (
                        "DELETE",
                        format!("/api/comments/{id}?version={version}"),
                        None,
                    ),
                ] {
                    let (status, body) =
                        call_on(&router, request(method, &path, Some(token), body)).await;
                    assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}: {body}");
                    assert_no_text(status, &body);
                    answers.push(body.to_string().replace(&id.to_string(), "N"));
                }
            }
        }
        let (status, body) =
            call_on(&router, request("GET", &list_path("1"), Some(&alice), None)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_no_text(status, &body);
        answers
    })
    .await;
    assert!(
        answers.windows(2).all(|pair| pair[0] == pair[1]),
        "{answers:?}"
    );

    // Nothing was written, no event was sent; the hook's refusals are
    // recorded by the comment's id only.
    assert_eq!(bench.stored().await, 2);
    assert!(bench.sent().is_empty());
    let rows = bench.audit_rows().await;
    // The hidden comment: 2 versions x 2 callers x 2 methods.
    assert_eq!(rows.len(), before + 8);
    for row in &rows[before..] {
        assert_eq!(row["result"], "denied");
        assert_eq!(
            row["detail"],
            json!({ "commentId": hidden.to_string(), "reason": "parent" })
        );
    }
}

/// A stale version: the writer (and an admin deleting) gets `409` with the
/// comment as it is now, without an id of the writer; everyone else gets
/// their `403` / `404`, without `current`. Nothing of it reaches the audit
/// log.
#[tokio::test]
async fn a_stale_version_conflicts_with_current_only_for_those_who_may_write() {
    let mut bench = bench().await;
    let (id, version) = bench.written(&bench.alice, "1").await;
    bench.sent();
    let before = bench.audit_rows().await.len();
    let stale = version + 4;

    let (status, conflict) = bench.update(Some(&bench.alice), id, stale).await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
    assert_eq!(conflict["current"]["body"], SECRET);
    assert_eq!(conflict["current"]["version"], version);
    assert_eq!(conflict["current"]["canEdit"], true);
    assert!(
        !conflict.to_string().to_lowercase().contains("uid"),
        "{conflict}"
    );
    let (status, conflict) = bench.delete(Some(&bench.admin), id, stale).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["current"]["canEdit"], false);
    assert_eq!(conflict["current"]["canDelete"], true);

    for (status, body) in [
        bench.update(Some(&bench.bob), id, stale).await,
        bench.update(Some(&bench.admin), id, stale).await,
        bench.delete(Some(&bench.bob), id, stale).await,
        bench.update(Some(&bench.viewer), id, stale).await,
    ] {
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_no_text(status, &body);
    }
    bench.items.delete_as(1, None, Some("bob")).await.unwrap();
    let (status, body) = bench.update(Some(&bench.alice), id, stale).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "the parent went to the trash"
    );
    assert_no_text(status, &body);

    assert!(bench.sent().is_empty(), "no write succeeded");
    let rows = bench.audit_rows().await;
    // The conflicts and the 404 record nothing; the four refusals are `denied`.
    assert_eq!(rows.len(), before + 4);
    for row in &rows {
        let text = row.to_string();
        assert!(
            !text.contains(SECRET) && !text.contains("current"),
            "{text}"
        );
    }
    assert_eq!(bench.stored().await, 1);
}

/// Stands for a derived app whose parent is for holders of a permission key.
fn refuse_without_the_key(_: CommentAccess, caller: &CommentCaller<'_>, _: &str, _: &str) -> bool {
    !caller
        .permissions
        .has(&PermissionKey::parse("notes.use").unwrap())
}

/// A `409` is answered by the session as of then: a caller who lost the
/// permission key, the role or the session while the write was on its way
/// gets a refusal without the text - although every check had passed.
#[tokio::test]
async fn a_conflict_after_the_caller_lost_its_rights_carries_no_text() {
    for (lost, expected) in [
        ("nothing", StatusCode::CONFLICT),
        ("key", StatusCode::NOT_FOUND),
        // A role change ends the account's sessions.
        ("role", StatusCode::UNAUTHORIZED),
        ("session", StatusCode::UNAUTHORIZED),
    ] {
        for deleting in [false, true] {
            let bench = bench().await;
            let alice = bench
                .users
                .get_by_username("alice")
                .await
                .unwrap()
                .unwrap()
                .id;
            let key = PermissionKey::parse("notes.use").unwrap();
            bench
                .users
                .set_permissions(alice, &[key], None, "manager")
                .await
                .unwrap();
            let (id, version) = bench.written(&bench.alice, "1").await;
            let before = bench.audit_rows().await.len();

            let comments = CommentsService::new(bench.db.clone());
            let (users, auth, token) =
                (bench.users.clone(), bench.auth.clone(), bench.alice.clone());
            let interrupt: CommentInterrupt = std::sync::Arc::new(move |judged| {
                let (comments, users, auth, token) =
                    (comments.clone(), users.clone(), auth.clone(), token.clone());
                Box::pin(async move {
                    comments.update(judged.id, version, SECRET).await.unwrap();
                    match lost {
                        "key" => {
                            let none = users.set_permissions(alice, &[], None, "manager").await;
                            none.unwrap();
                        }
                        "role" => {
                            let viewer = users.update_user(alice, "alice さん", Role::Viewer).await;
                            viewer.unwrap();
                        }
                        "session" => auth.logout(&token),
                        _ => {}
                    }
                })
            });
            let write = async {
                if deleting {
                    bench.delete(Some(&bench.alice), id, version).await
                } else {
                    bench.update(Some(&bench.alice), id, version).await
                }
            };
            let (status, body) = with_comment_refusal_for_tests(
                refuse_without_the_key,
                with_comment_interrupt_for_tests(interrupt, write),
            )
            .await;
            assert_eq!(status, expected, "{lost}, deleting={deleting}: {body}");
            if lost == "nothing" {
                assert_eq!(body["current"]["body"], SECRET);
                assert_eq!(body["current"]["version"], version + 1);
            } else {
                assert_no_text(status, &body);
            }
            let rows = bench.audit_rows().await;
            let denied = usize::from(lost == "key");
            assert_eq!(rows.len(), before + denied, "{lost}");
            assert!(rows.iter().all(|row| !row.to_string().contains(SECRET)));
            assert_eq!(bench.stored().await, 1);
        }
    }
}

/// The routes that remove a parent, next to the comments' own: `items` as
/// given (its deletes go to the trash, or not) and the trash.
fn router_with_deletes(bench: &Bench, items: &ItemsService) -> Router {
    let (events, _rx) = broadcast::channel(16);
    let pool = &bench.db;
    let settings = crate::settings::SettingsService::new(pool.clone());
    let trash = crate::trash_wiring::TrashWiring::new(crate::trash_wiring::TrashParts {
        items: items.clone(),
        resources: AppResources::new(pool, &events),
        // [scaffold:attachments] begin
        attachments: banto_attachments::AttachmentsService::new(
            pool.clone(),
            std::path::PathBuf::from("unused-in-tests").join("attachments"),
        ),
        // [scaffold:attachments] end
        comments: CommentsService::new(pool.clone()),
        audit: bench.audit.clone(),
        events: events.clone(),
        origin: "rest",
    });
    router_with(pool, items, &bench.audit, &bench.auth, &events)
        .merge(super::super::items::items_router(
            items.clone(),
            banto_server::routes::machine_tokens::MachineTokens::new(&settings, true),
            bench.audit.clone(),
            bench.auth.clone(),
            // [scaffold:attachments] begin
            banto_attachments::AttachmentsService::new(
                pool.clone(),
                std::path::PathBuf::from("unused-in-tests").join("attachments"),
            ),
            // [scaffold:attachments] end
        ))
        .merge(trash_api_router(
            trash,
            bench.audit.clone(),
            bench.auth.clone(),
        ))
}

/// The `detail` of the last audit row of `action` on `resource`.
async fn last_detail(bench: &Bench, resource: &str, action: &str) -> Value {
    let mut rows = bench
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.retain(|row| row.resource == resource && row.action == action);
    rows.sort_by_key(|row| row.id);
    let row = rows.last().expect("an audit row");
    serde_json::from_str(row.detail.as_deref().expect("a detail")).unwrap()
}

async fn comments_of(bench: &Bench, item: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM record_comments WHERE resource = 'items' AND resource_id = ?",
    )
    .bind(item)
    .fetch_one(bench.db.as_sqlite().unwrap())
    .await
    .unwrap()
}

/// Design §4.4: a delete that does not go to the trash - single and bulk -
/// takes the comments of those items, and says how many in its audit row.
#[tokio::test]
async fn a_delete_without_the_trash_takes_the_items_comments() {
    let bench = bench().await;
    let (events, mut rx) = broadcast::channel(16);
    let items = ItemsService::new(bench.db.clone()).with_events(events);
    let third = items
        .create(ItemInput {
            name: "three".to_string(),
            price: 1,
            stock: 1,
            version: None,
        })
        .await
        .expect("an item")
        .id
        .to_string();
    for item in ["1", "1", "2", &third] {
        bench.written(&bench.alice, item).await;
    }
    let router = router_with_deletes(&bench, &items);

    let delete = request("DELETE", "/api/items/1", Some(&bench.alice), None);
    assert_eq!(call_on(&router, delete).await.0, StatusCode::NO_CONTENT);
    assert_eq!(comments_of(&bench, "1").await, 0);
    assert_eq!(comments_of(&bench, "2").await, 1);
    let detail = last_detail(&bench, "items", "delete").await;
    assert_eq!(detail["commentsRemoved"], json!(2));
    assert!(!detail.to_string().contains(SECRET));
    let mut sent = Vec::new();
    while let Ok(ServerEvent::ResourceChanged { resource }) = rx.try_recv() {
        sent.push(resource);
    }
    // One `comments` event for the whole sweep, after the item's own.
    assert_eq!(sent.iter().filter(|name| *name == "comments").count(), 1);
    assert_eq!(sent.last().map(String::as_str), Some("comments"));

    let bulk = request(
        "POST",
        "/api/items/bulk-delete",
        Some(&bench.alice),
        Some(json!({ "kind": "ids", "items": [{ "id": 2 }] })),
    );
    assert_eq!(call_on(&router, bulk).await.0, StatusCode::OK);
    assert_eq!(comments_of(&bench, "2").await, 0);
    assert_eq!(comments_of(&bench, &third).await, 1);
    let detail = last_detail(&bench, "items", "bulk_delete").await;
    assert_eq!(detail["commentsRemoved"], json!(1));

    // The sweep fails: the delete has succeeded all the same, and its audit
    // row has no count.
    sqlx::query("ALTER TABLE record_comments RENAME TO record_comments_away")
        .execute(bench.db.as_sqlite().unwrap())
        .await
        .unwrap();
    let delete = request(
        "DELETE",
        &format!("/api/items/{third}"),
        Some(&bench.alice),
        None,
    );
    assert_eq!(call_on(&router, delete).await.0, StatusCode::NO_CONTENT);
    let detail = last_detail(&bench, "items", "delete").await;
    assert!(detail.get("commentsRemoved").is_none());
}

/// Design §4.4: in the trash the comments stay, a restore shows them again,
/// and the purge takes them - without a word of it in the answer.
#[tokio::test]
async fn the_trash_keeps_the_comments_until_the_purge() {
    let bench = bench().await;
    for item in ["1", "2"] {
        bench.written(&bench.alice, item).await;
    }
    let router = router_with_deletes(&bench, &bench.items);
    let trash_id = |response: &axum::response::Response| -> i64 {
        response.headers()[crate::trash_wiring::TRASH_ID_HEADER]
            .to_str()
            .unwrap()
            .parse()
            .unwrap()
    };

    let delete = || request("DELETE", "/api/items/1", Some(&bench.alice), None);
    let response = router.clone().oneshot(delete()).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(comments_of(&bench, "1").await, 1);
    let detail = last_detail(&bench, "items", "delete").await;
    assert!(detail.get("commentsRemoved").is_none());
    let list = || request("GET", &list_path("1"), Some(&bench.alice), None);
    assert_eq!(call_on(&router, list()).await.0, StatusCode::NOT_FOUND);

    let restore = request(
        "POST",
        "/api/items/restore",
        Some(&bench.alice),
        Some(json!({ "trashIds": [trash_id(&response)] })),
    );
    assert_eq!(call_on(&router, restore).await.0, StatusCode::OK);
    let (status, page) = call_on(&router, list()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["rows"].as_array().unwrap().len(), 1);

    let response = router.clone().oneshot(delete()).await.unwrap();
    let purge = request(
        "POST",
        "/api/trash/purge",
        Some(&bench.admin),
        Some(json!({ "trashIds": [trash_id(&response)] })),
    );
    let (status, answer) = call_on(&router, purge).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer, json!({ "purged": 1, "attachmentsPending": 0 }));
    assert_eq!(comments_of(&bench, "1").await, 0);
    assert_eq!(comments_of(&bench, "2").await, 1);
    let detail = last_detail(&bench, "items", "purge").await;
    assert_eq!(detail["commentsRemoved"], json!(1));
    assert!(!detail.to_string().contains(SECRET));
}
