//! The REST half of the two-path symmetry (conventions section 1) for the
//! line-items sample (Issue #1360): the role floor, the `denied` entry, the
//! one audit entry of each save, and the requests that must change nothing.
//! The Tauri half is in `src-tauri/src/tests.rs` (`quotes_*` tests). The
//! helpers are this file's own: the ones in `rest/tests.rs` go away with the
//! items screens (scaffold).

use super::*;
use axum::body::Body;
use axum::http::Request;
use banto_server::{Identity, SessionValidation};
use serde_json::{json, Value};
use tokio::sync::broadcast;
use tower::ServiceExt;

struct Fixture {
    router: Router,
    audit: AuditLogService,
    quotes: QuotesService,
    db: banto_storage::Db,
    editor: String,
    viewer: String,
}

/// The routes as the servers mount them (`rest::resources_router`), the audit
/// log behind them, and one bearer token per role.
async fn fixture() -> Fixture {
    let db = crate::db::init_db_memory().await.expect("init_db_memory");
    let (events, _rx) = broadcast::channel(16);
    let audit = AuditLogService::new(db.clone());
    // Each account's role is its username; the password is the same.
    let auth = AuthState::new(
        |username: String, password: String| {
            Box::pin(async move {
                let known = matches!(username.as_str(), "admin" | "editor" | "viewer");
                (known && password == "password123").then(|| Identity {
                    id: username.clone(),
                    name: username.clone(),
                    role: username,
                    account_id: None,
                })
            })
        },
        SessionValidation::DisabledNoRevocation,
    );
    let editor = auth.login("editor", "password123").await.expect("editor");
    let viewer = auth.login("viewer", "password123").await.expect("viewer");
    let resources = crate::resources::AppResources::new(&db, &events);
    let quotes = resources.quotes.clone();
    let router = crate::rest::resources_router(resources, audit.clone(), auth);
    Fixture {
        router,
        audit,
        quotes,
        db,
        editor,
        viewer,
    }
}

fn request(method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("X-Banto-Client", "banto");
    if let Some(token) = token {
        builder = builder.header("Authorization", format!("Bearer {token}"));
    }
    match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

async fn send(
    fixture: &Fixture,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let response = fixture
        .router
        .clone()
        .oneshot(request(method, path, token, body))
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    // A rejection of axum's own (a body that is not a `QuoteInput`) is text.
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, body)
}

fn sample_body() -> Value {
    json!({
        "title": "A 社 12 月分",
        "customer": "A 社",
        "issuedOn": "2031-02-03",
        "lines": [
            { "description": "部品 A", "quantity": 2, "unitPrice": 1500 },
            { "description": "送料", "quantity": 1, "unitPrice": 800 },
        ],
    })
}

async fn create(fixture: &Fixture) -> Value {
    let (status, body) = send(
        fixture,
        "POST",
        "/api/quotes",
        Some(&fixture.editor),
        Some(sample_body()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// `(action, result, actor, origin)` of every `quotes` audit entry, oldest first.
async fn audit_entries(audit: &AuditLogService) -> Vec<(String, String, String, String)> {
    audit_rows(audit)
        .await
        .into_iter()
        .map(|row| {
            (
                row.action,
                row.result,
                row.actor_username.unwrap_or_default(),
                row.origin,
            )
        })
        .collect()
}

async fn audit_rows(audit: &AuditLogService) -> Vec<crate::audit::AuditLogEntry> {
    let mut rows = audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.sort_by_key(|row| row.id);
    rows.into_iter()
        .filter(|row| row.resource == "quotes")
        .collect()
}

fn detail_of(row: &crate::audit::AuditLogEntry) -> Value {
    serde_json::from_str(row.detail.as_deref().expect("detail")).expect("detail json")
}

/// The stored quote as the service reads it: what "nothing changed" compares
/// (the header, `total`, `version` and every line).
async fn stored(fixture: &Fixture, id: i64) -> Value {
    serde_json::to_value(fixture.quotes.get(id).await.expect("get")).unwrap()
}

#[tokio::test]
async fn without_a_session_every_route_is_unauthorized_and_nothing_is_audited() {
    let fixture = fixture().await;
    for (method, path, body) in [
        ("POST", "/api/quotes/list", Some(json!({}))),
        ("GET", "/api/quotes/1", None),
        ("POST", "/api/quotes", Some(sample_body())),
        ("PUT", "/api/quotes/1", Some(sample_body())),
        ("DELETE", "/api/quotes/1?version=1", None),
    ] {
        let (status, _) = send(&fixture, method, path, None, body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
    assert!(audit_entries(&fixture.audit).await.is_empty());
}

#[tokio::test]
async fn viewer_can_read_but_a_write_is_forbidden_and_recorded_as_denied() {
    let fixture = fixture().await;
    let created = create(&fixture).await;
    let id = created["id"].as_i64().expect("id");
    let viewer = Some(fixture.viewer.as_str());

    let (status, listed) = send(
        &fixture,
        "POST",
        "/api/quotes/list",
        viewer,
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["totalCount"], 1);
    // The list carries the parent only: `total`, no lines.
    assert_eq!(listed["rows"][0]["total"], 3800);
    assert!(listed["rows"][0].get("lines").is_none(), "{listed}");
    let (status, read) = send(&fixture, "GET", &format!("/api/quotes/{id}"), viewer, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read, created);

    let mut update = sample_body();
    update["version"] = json!(1);
    update["lines"] = json!([]);
    for (method, path, body) in [
        ("POST", "/api/quotes".to_string(), Some(sample_body())),
        ("PUT", format!("/api/quotes/{id}"), Some(update)),
        ("DELETE", format!("/api/quotes/{id}?version=1"), None),
    ] {
        let (status, body) = send(&fixture, method, &path, viewer, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(body["kind"], "forbidden");
    }
    assert_eq!(stored(&fixture, id).await, created);

    let entries = audit_entries(&fixture.audit).await;
    let denied: Vec<_> = entries.iter().filter(|entry| entry.0 == "denied").collect();
    assert_eq!(denied.len(), 3, "{entries:?}");
    for entry in denied {
        assert_eq!(
            (entry.1.as_str(), entry.2.as_str(), entry.3.as_str()),
            ("denied", "viewer", "rest")
        );
    }
    // Nothing but the editor's create went through.
    assert_eq!(
        entries.iter().filter(|entry| entry.1 == "ok").count(),
        1,
        "{entries:?}"
    );
}

#[tokio::test]
async fn editor_saves_are_recorded_once_each_with_the_line_changes() {
    let fixture = fixture().await;
    let editor = Some(fixture.editor.as_str());
    let created = create(&fixture).await;
    let id = created["id"].as_i64().expect("id");
    assert_eq!(created["version"], 1);
    assert_eq!(created["total"], 3800);
    let part = created["lines"][0]["id"].as_i64().expect("line id");
    let shipping = created["lines"][1]["id"].as_i64().expect("line id");

    // A sent `total` is ignored; 送料 goes, 部品 A changes, one line is new.
    let (status, updated) = send(
        &fixture,
        "PUT",
        &format!("/api/quotes/{id}"),
        editor,
        Some(json!({
            "title": "A 社 12 月分",
            "customer": "A 社",
            "issuedOn": "2031-02-03",
            "version": 1,
            "total": 1,
            "lines": [
                { "description": "値引き", "quantity": 1, "unitPrice": 0 },
                { "id": part, "description": "部品 A", "quantity": 3, "unitPrice": 1500 },
            ],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["version"], 2);
    assert_eq!(updated["total"], 4500);
    assert_eq!(updated["lines"][1]["id"], part);
    assert_eq!(updated["lines"][0]["description"], "値引き");
    let added = updated["lines"][0]["id"].as_i64().expect("line id");
    assert_eq!(stored(&fixture, id).await, updated);

    let (status, _) = send(
        &fixture,
        "DELETE",
        &format!("/api/quotes/{id}?version=2"),
        editor,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(&fixture, "GET", &format!("/api/quotes/{id}"), editor, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let entries = audit_entries(&fixture.audit).await;
    let expected: Vec<(String, String, String, String)> = ["create", "update", "delete"]
        .into_iter()
        .map(|action| {
            (
                action.to_string(),
                "ok".to_string(),
                "editor".to_string(),
                "rest".to_string(),
            )
        })
        .collect();
    assert_eq!(entries, expected);

    let rows = audit_rows(&fixture.audit).await;
    assert!(rows
        .iter()
        .all(|row| row.entity_id.as_deref() == Some(&id.to_string())));
    let fields = |row: &crate::audit::AuditLogEntry| -> Vec<String> {
        detail_of(row)["changes"]
            .as_array()
            .expect("changes")
            .iter()
            .map(|change| change["field"].as_str().expect("field").to_string())
            .collect()
    };
    let mut update_fields = fields(&rows[1]);
    update_fields.sort();
    let mut expected_fields = vec![
        "total".to_string(),
        format!("/lines/{part}/position"),
        format!("/lines/{part}/quantity"),
        format!("/lines/{shipping}"),
        format!("/lines/{added}"),
    ];
    expected_fields.sort();
    assert_eq!(update_fields, expected_fields);
    assert_eq!(detail_of(&rows[1])["name"], "A 社 12 月分");
    // The create and the delete carry the header and each line as a whole.
    assert_eq!(fields(&rows[0]).len(), 4 + 2);
    assert_eq!(fields(&rows[2]).len(), 4 + 2);
}

#[tokio::test]
async fn a_stale_version_is_a_conflict_with_the_lines_and_is_not_audited() {
    let fixture = fixture().await;
    let editor = Some(fixture.editor.as_str());
    let created = create(&fixture).await;
    let id = created["id"].as_i64().expect("id");

    let mut body = sample_body();
    body["version"] = json!(99);
    body["lines"] = json!([]);
    let (status, conflict) = send(
        &fixture,
        "PUT",
        &format!("/api/quotes/{id}"),
        editor,
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["kind"], "conflict");
    assert_eq!(conflict["current"], created);
    assert_eq!(conflict["current"]["lines"].as_array().unwrap().len(), 2);

    let (status, conflict) = send(
        &fixture,
        "DELETE",
        &format!("/api/quotes/{id}?version=99"),
        editor,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["current"], created);

    assert_eq!(stored(&fixture, id).await, created);
    // Only the create is in the log: a conflict changed nothing.
    let actions: Vec<String> = audit_entries(&fixture.audit)
        .await
        .into_iter()
        .map(|entry| entry.0)
        .collect();
    assert_eq!(actions, vec!["create".to_string()]);
}

/// A quote without lines: the read, the save's answer and the conflict's
/// `current` all say `lines: []` and `total: 0`.
#[tokio::test]
async fn a_quote_without_lines_answers_an_empty_array_and_total_zero() {
    let fixture = fixture().await;
    let editor = Some(fixture.editor.as_str());
    let (status, created) = send(
        &fixture,
        "POST",
        "/api/quotes",
        editor,
        Some(json!({ "title": "空の見積" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    assert_eq!(
        (&created["lines"], &created["total"]),
        (&json!([]), &json!(0))
    );
    let id = created["id"].as_i64().expect("id");
    let path = format!("/api/quotes/{id}");

    let (_, read) = send(&fixture, "GET", &path, editor, None).await;
    assert_eq!(read, created);
    let (status, updated) = send(
        &fixture,
        "PUT",
        &path,
        editor,
        Some(json!({ "title": "空の見積 2", "version": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (&updated["lines"], &updated["total"]),
        (&json!([]), &json!(0))
    );
    let (status, conflict) = send(
        &fixture,
        "PUT",
        &path,
        editor,
        Some(json!({ "title": "古い", "version": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(conflict["current"]["lines"], json!([]));
    assert_eq!(conflict["current"]["total"], 0);
}

/// No `version`, `version: null`, a `version` that is not a number,
/// `lines: null`, a bad line id, a bad value: each is refused, and the
/// parent, the lines, `total`, the version and the audit log stay as they were.
#[tokio::test]
async fn a_request_without_a_usable_version_or_with_bad_lines_changes_nothing() {
    let fixture = fixture().await;
    let editor = Some(fixture.editor.as_str());
    let created = create(&fixture).await;
    let other = create(&fixture).await;
    let id = created["id"].as_i64().expect("id");
    let path = format!("/api/quotes/{id}");
    let with = |patch: Value| {
        let mut body = sample_body();
        body["title"] = json!("変えた題");
        body["version"] = json!(1);
        for (key, value) in patch.as_object().expect("patch") {
            body[key] = value.clone();
        }
        body
    };
    let without_version = {
        let mut body = with(json!({}));
        body.as_object_mut().unwrap().remove("version");
        body
    };

    // (request, status, the field the validation error names)
    let version = Some("version");
    let lines = Some("lines");
    let unprocessable = StatusCode::UNPROCESSABLE_ENTITY;
    type Case = (
        &'static str,
        String,
        Option<Value>,
        StatusCode,
        Option<&'static str>,
    );
    let cases: Vec<Case> = vec![
        (
            "PUT",
            path.clone(),
            Some(without_version.clone()),
            unprocessable,
            version,
        ),
        (
            "PUT",
            path.clone(),
            Some(with(json!({ "version": null }))),
            unprocessable,
            version,
        ),
        (
            "PUT",
            path.clone(),
            Some(with(json!({ "version": null, "lines": [] }))),
            unprocessable,
            version,
        ),
        (
            "PUT",
            path.clone(),
            Some(with(json!({ "lines": null }))),
            unprocessable,
            lines,
        ),
        (
            "PUT",
            path.clone(),
            Some(with(
                json!({ "lines": [{ "id": other["lines"][0]["id"], "description": "他の親の行", "quantity": 1, "unitPrice": 1 }] }),
            )),
            unprocessable,
            lines,
        ),
        (
            "PUT",
            path.clone(),
            Some(with(json!({ "lines": [
                { "description": "ok", "quantity": 1, "unitPrice": 1 },
                { "description": "多すぎ", "quantity": 10000, "unitPrice": 1 },
            ] }))),
            unprocessable,
            Some("lines.1.quantity"),
        ),
        (
            "POST",
            "/api/quotes".to_string(),
            Some(with(json!({ "lines": null }))),
            unprocessable,
            lines,
        ),
        ("DELETE", path.clone(), None, unprocessable, version),
        (
            "DELETE",
            format!("{path}?version="),
            None,
            StatusCode::BAD_REQUEST,
            None,
        ),
        (
            "DELETE",
            format!("{path}?version=abc"),
            None,
            StatusCode::BAD_REQUEST,
            None,
        ),
    ];
    for (method, path, body, expected, field) in cases {
        let (status, answer) = send(&fixture, method, &path, editor, body.clone()).await;
        assert_eq!(status, expected, "{method} {path} {body:?}: {answer}");
        if let Some(field) = field {
            assert_eq!(answer["kind"], "validation", "{answer}");
            assert_eq!(answer["field_errors"][0]["field"], field, "{answer}");
        } else {
            assert_eq!(answer["kind"], "bad_request", "{answer}");
        }
    }
    // Not integers: axum refuses the body itself, before the service, so there
    // is no field error (`Value::Null` = the answer is not our JSON).
    let line = |quantity: Value, unit_price: Value| json!({ "lines": [{ "description": "d", "quantity": quantity, "unitPrice": unit_price }] });
    for patch in [
        json!({ "version": "abc" }),
        line(json!(1.5), json!(1)),
        line(json!(1), json!(1.5)),
        line(json!("abc"), json!(1)),
    ] {
        for (method, path) in [("PUT", path.as_str()), ("POST", "/api/quotes")] {
            let body = with(patch.clone());
            let (status, answer) = send(&fixture, method, path, editor, Some(body)).await;
            assert_eq!(status, unprocessable, "{method} {patch}: {answer}");
            assert_eq!(answer, Value::Null, "{method} {patch}");
        }
    }

    assert_eq!(stored(&fixture, id).await, created);
    assert_eq!(
        fixture
            .quotes
            .list(ListParams::default())
            .await
            .expect("list")
            .total_count,
        2,
        "the refused create left no row"
    );
    let actions: Vec<String> = audit_entries(&fixture.audit)
        .await
        .into_iter()
        .map(|entry| entry.0)
        .collect();
    assert_eq!(actions, vec!["create".to_string(), "create".to_string()]);
}

/// Machine tokens (`bmt_`) are not accepted here, whatever their role and
/// even where the app has them enabled for other routes: the routes are
/// behind `require_auth` alone.
#[tokio::test]
async fn a_machine_token_is_refused_on_every_route() {
    use crate::settings::SettingsService;

    let fixture = fixture().await;
    let created = create(&fixture).await;
    let id = created["id"].as_i64().expect("id");
    let settings = SettingsService::new(fixture.db.clone());
    let input =
        serde_json::from_value(json!({ "name": "writer", "role": "editor" })).expect("token input");
    let issued = settings.issue_machine_token(input).await.expect("issue");
    assert!(issued.token.starts_with("bmt_"));

    let mut update = sample_body();
    update["version"] = json!(1);
    for (method, path, body) in [
        ("POST", "/api/quotes/list".to_string(), Some(json!({}))),
        ("GET", format!("/api/quotes/{id}"), None),
        ("POST", "/api/quotes".to_string(), Some(sample_body())),
        ("PUT", format!("/api/quotes/{id}"), Some(update)),
        ("DELETE", format!("/api/quotes/{id}?version=1"), None),
    ] {
        let (status, _) = send(&fixture, method, &path, Some(&issued.token), body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
    assert_eq!(stored(&fixture, id).await, created);
    let actions: Vec<String> = audit_entries(&fixture.audit)
        .await
        .into_iter()
        .map(|entry| entry.0)
        .collect();
    assert_eq!(actions, vec!["create".to_string()]);
}
