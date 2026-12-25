//! `/api/list-views/{resource}` (Issue #1312): who reads and writes the shared
//! views, the revision condition, and the audit rows.

use super::*;

const PATH: &str = "/api/list-views/items";

fn value(label: &str) -> String {
    json!({ "version": 1, "views": [{ "id": "a", "label": label, "search": "secret" }] })
        .to_string()
}

fn put(token: &str, value: &str, if_revision: &str) -> HttpRequest<Body> {
    put_json(
        PATH,
        token,
        json!({ "value": value, "ifRevision": if_revision }),
    )
}

async fn send(router: &Router, request: HttpRequest<Body>) -> axum::response::Response {
    router.clone().oneshot(request).await.unwrap()
}

#[tokio::test]
async fn any_session_reads_only_admin_writes_and_saves_are_audited() {
    let (router, audit, admin, editor, viewer) = router_with_role_tokens_and_audit().await;

    for request in [
        get(PATH),
        HttpRequest::put(PATH)
            .header(CLIENT_HEADER.0, CLIENT_HEADER.1)
            .header("content-type", "application/json")
            .body(Body::from(
                json!({ "value": value("A"), "ifRevision": "0" }).to_string(),
            ))
            .unwrap(),
    ] {
        assert_eq!(
            send(&router, request).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let empty = send(&router, get_auth(PATH, &viewer)).await;
    assert_eq!(empty.status(), StatusCode::OK);
    assert_eq!(empty.headers()["cache-control"], "no-store");
    assert_eq!(
        body_json(empty).await,
        json!({ "value": null, "revision": "0" })
    );
    for token in [&viewer, &editor] {
        let refused = send(&router, put(token, &value("A"), "0")).await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    }

    let invalid = send(&router, put(&admin, "{}", "0")).await;
    assert_eq!(invalid.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let saved = send(&router, put(&admin, &value("A"), "0")).await;
    assert_eq!(saved.status(), StatusCode::OK);
    let saved = body_json(saved).await;
    assert_eq!(saved["value"], value("A"));
    let read = send(&router, get_auth(PATH, &viewer)).await;
    assert_eq!(body_json(read).await, saved);

    let stale = send(&router, put(&admin, &value("B"), "0")).await;
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    let stale = body_json(stale).await;
    assert_eq!(stale["kind"], "conflict");
    assert_eq!(stale["current"], saved);

    // Unchanged: answered, not audited.
    let revision = saved["revision"].as_str().unwrap();
    let again = send(&router, put(&admin, &value("A"), revision)).await;
    assert_eq!(again.status(), StatusCode::OK);

    let rows = audit.list(ListParams::default()).await.unwrap().rows;
    let saves: Vec<_> = rows
        .iter()
        .filter(|row| row.resource == "list_views" && row.result == "ok")
        .collect();
    assert_eq!(saves.len(), 1);
    assert_eq!(saves[0].action, "update");
    assert_eq!(saves[0].entity_id.as_deref(), Some("items"));
    let detail = saves[0].detail.as_deref().unwrap();
    assert!(!detail.contains("secret"), "{detail}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(detail).unwrap(),
        json!({ "views": 1, "added": ["A"], "removed": [], "changed": [] })
    );
    let denied = rows
        .iter()
        .filter(|row| row.resource == "list_views" && row.action == "denied")
        .count();
    assert_eq!(denied, 2);
}

#[tokio::test]
async fn the_public_viewing_grant_reads_but_does_not_write() {
    let (router, settings, _audit, _users) = router_with_viewer_public(true).await;
    settings
        .shared_views_set("items", &value("A"), "0")
        .await
        .unwrap();
    let token = public_viewer_token(&router).await;
    let read = send(&router, get_auth(PATH, &token)).await;
    assert_eq!(read.status(), StatusCode::OK);
    assert_eq!(body_json(read).await["value"], value("A"));
    let refused = send(&router, put(&token, &value("B"), "0")).await;
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_machine_token_reaches_neither_route() {
    let (router, settings, _audit, _users) = router_with_viewer_public(false).await;
    let issued = settings
        .issue_machine_token(
            serde_json::from_value(json!({ "name": "writer", "role": "editor" })).unwrap(),
        )
        .await
        .unwrap();
    for request in [
        get_auth(PATH, &issued.token),
        put(&issued.token, &value("A"), "0"),
    ] {
        assert_eq!(
            send(&router, request).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }
}
