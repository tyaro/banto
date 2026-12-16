//! Issue #1266 (ADR-0044 decision 6): `/api/message-overrides*` as THIS app
//! mounts it ([`message_overrides_api_router`]) - who may call what, the
//! audit rows, the CSRF layer, the catalog of `messages/*.json` and the table
//! of the real migration (`0018_message_overrides.sql`). The Tauri twins are
//! tested in `src-tauri`'s `tests/message_overrides.rs`.
//!
//! Its own helpers only, and keys picked from the catalog: this file must
//! compile and pass in every `pnpm scaffold` preset.

use super::*;
use crate::message_overrides_tests::{sample_keys, sample_text};
// Named here too: a preset's import pruning of `rest/mod.rs` must not matter.
use axum::http::StatusCode;
use banto_core::ListParams;

const PUBLIC: &str = "/api/message-overrides";
const ROWS: &str = "/api/message-overrides/rows";

struct Bench {
    router: Router,
    admin: String,
    editor: String,
    viewer: String,
    audit: AuditLogService,
    /// A key without placeholders and one with (if the app has one).
    plain: String,
    with_placeholders: Option<String>,
    fingerprint: String,
}

async fn bench() -> Bench {
    let pool = migrate_memory().await.expect("migrate_memory");
    let users = reserved_users(&pool);
    let audit = AuditLogService::new(pool.clone());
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
    let service = crate::open_message_overrides(&pool).expect("open_message_overrides");
    let (plain, with_placeholders) = sample_keys(service.catalog());
    Bench {
        fingerprint: service.catalog().fingerprint().to_string(),
        router: message_overrides_api_router(service, audit.clone(), auth),
        admin: tokens.remove(0),
        editor: tokens.remove(0),
        viewer: tokens.remove(0),
        audit,
        plain,
        with_placeholders,
    }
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
        // `Null` for an empty body and for one that is not JSON (axum's own
        // refusal of a malformed body is plain text).
        let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
        (status, body)
    }

    /// The audit rows of `resource: "message_overrides"`, oldest first, with
    /// the detail parsed.
    async fn audit_rows(
        &self,
    ) -> Vec<(
        banto_admin_services::audit::AuditLogEntry,
        serde_json::Value,
    )> {
        let mut rows = self
            .audit
            .list(ListParams::default())
            .await
            .expect("audit list")
            .rows;
        rows.retain(|row| row.resource == "message_overrides");
        rows.sort_by_key(|row| row.id);
        rows.into_iter()
            .map(|row| {
                let detail = row
                    .detail
                    .as_deref()
                    .map(|detail| serde_json::from_str(detail).unwrap())
                    .unwrap_or(serde_json::Value::Null);
                (row, detail)
            })
            .collect()
    }

    fn save_body(&self, locale: &str, text: &str) -> serde_json::Value {
        json!({ "entries": [{ "locale": locale, "key": self.plain, "text": text }] })
    }

    fn key_path(&self, locale: &str, key: &str) -> String {
        format!("/api/message-overrides/locales/{locale}/keys/{key}")
    }

    /// The four admin routes, as `(method, path, body)`.
    fn admin_requests(&self) -> Vec<(&'static str, String, Option<serde_json::Value>)> {
        vec![
            ("GET", ROWS.to_string(), None),
            (
                "PUT",
                PUBLIC.to_string(),
                Some(self.save_body("ja", "denied")),
            ),
            ("DELETE", self.key_path("ja", &self.plain), None),
            (
                "DELETE",
                "/api/message-overrides/locales/ja".to_string(),
                None,
            ),
        ]
    }
}

#[tokio::test]
async fn the_read_is_public_and_never_cached() {
    let bench = bench().await;
    let response = bench
        .router
        .clone()
        .oneshot(request("GET", PUBLIC, None, None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get("cache-control")
            .map(|v| v.to_str().unwrap()),
        Some("no-store")
    );
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        body,
        json!({ "fingerprint": bench.fingerprint, "overrides": {} })
    );

    // Every role reads it too, and it is not audited.
    for token in [&bench.admin, &bench.editor, &bench.viewer] {
        let (status, _) = bench.call(request("GET", PUBLIC, Some(token), None)).await;
        assert_eq!(status, StatusCode::OK);
    }
    assert!(bench.audit_rows().await.is_empty());

    // The CSRF header check is in front of this router too.
    let bare = HttpRequest::get(PUBLIC).body(Body::empty()).unwrap();
    let response = bench.router.clone().oneshot(bare).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn without_a_session_only_the_read_answers() {
    let bench = bench().await;
    for (method, path, body) in bench.admin_requests() {
        let (status, answer) = bench.call(request(method, &path, None, body)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(answer["kind"], "unauthorized");
    }
    // No session is not recorded (conventions §1), and nothing was written.
    assert!(bench.audit_rows().await.is_empty());
    let (_, body) = bench.call(request("GET", PUBLIC, None, None)).await;
    assert_eq!(body["overrides"], json!({}));
}

#[tokio::test]
async fn editors_and_viewers_cannot_list_save_or_reset() {
    let bench = bench().await;
    // Something an editor could try to remove.
    let (status, _) = bench
        .call(request(
            "PUT",
            PUBLIC,
            Some(&bench.admin),
            Some(bench.save_body("ja", "kept")),
        ))
        .await;
    assert_eq!(status, StatusCode::OK);

    let mut refused = 0;
    for (name, token) in [("editor", &bench.editor), ("viewer", &bench.viewer)] {
        for (method, path, body) in bench.admin_requests() {
            let (status, answer) = bench.call(request(method, &path, Some(token), body)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{name} {method} {path}");
            assert_eq!(answer["kind"], "forbidden");
            refused += 1;
        }
    }

    let rows = bench.audit_rows().await;
    let denied: Vec<_> = rows
        .iter()
        .filter(|(row, _)| row.result == "denied")
        .collect();
    assert_eq!(denied.len(), refused, "one denied row per refusal");
    for (row, _) in &denied {
        assert_eq!(row.action, "denied");
        assert_eq!(row.origin, "rest");
        assert!(matches!(
            row.actor_username.as_deref(),
            Some("editor") | Some("viewer")
        ));
    }
    assert_eq!(rows.len(), refused + 1, "and only the admin's save besides");

    let (_, body) = bench.call(request("GET", PUBLIC, None, None)).await;
    assert_eq!(body["overrides"]["ja"][&bench.plain], "kept");
}

#[tokio::test]
async fn an_admin_saves_lists_and_resets_and_each_write_is_audited() {
    let bench = bench().await;
    let catalog = crate::message_catalog().unwrap();
    let mut entries = vec![
        json!({ "locale": "ja", "key": bench.plain, "text": "上書き" }),
        json!({ "locale": "en", "key": bench.plain, "text": "Replaced" }),
    ];
    if let Some(key) = &bench.with_placeholders {
        entries.push(json!({ "locale": "ja", "key": key, "text": sample_text(&catalog, key) }));
    }
    let saved = entries.len();
    let (status, body) = bench
        .call(request(
            "PUT",
            PUBLIC,
            Some(&bench.admin),
            Some(json!({ "entries": entries })),
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "saved": saved }));

    // Served to anyone.
    let (_, served) = bench.call(request("GET", PUBLIC, None, None)).await;
    assert_eq!(served["fingerprint"], bench.fingerprint);
    assert_eq!(served["overrides"]["ja"][&bench.plain], "上書き");
    assert_eq!(served["overrides"]["en"][&bench.plain], "Replaced");

    // Listed with the state and who saved it.
    let (status, list) = bench
        .call(request("GET", ROWS, Some(&bench.admin), None))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["fingerprint"], bench.fingerprint);
    let rows = list["rows"].as_array().unwrap();
    assert_eq!(rows.len(), saved);
    for row in rows {
        assert_eq!(row["status"], "active");
        assert_eq!(row["updatedBy"], "manager");
        assert_eq!(row["sourceText"], row["standardText"]);
    }

    let audit = bench.audit_rows().await;
    assert_eq!(audit.len(), 1);
    let (row, detail) = &audit[0];
    assert_eq!(
        (
            row.action.as_str(),
            row.result.as_str(),
            row.origin.as_str()
        ),
        ("update", "ok", "rest")
    );
    assert_eq!(row.actor_username.as_deref(), Some("manager"));
    assert_eq!(row.entity_id, None);
    assert_eq!(detail["count"], saved);
    let changes = detail["changes"].as_array().unwrap();
    assert_eq!(changes.len(), saved);
    let ja = changes
        .iter()
        .find(|change| change["field"] == format!("/ja/{}", bench.plain))
        .expect("locale and key are in the field");
    assert_eq!(ja["before"], serde_json::Value::Null);
    assert_eq!(ja["after"], "上書き");

    // A second save records the text before.
    bench
        .call(request(
            "PUT",
            PUBLIC,
            Some(&bench.admin),
            Some(bench.save_body("ja", "二度目")),
        ))
        .await;
    let audit = bench.audit_rows().await;
    assert_eq!(
        audit[1].1["changes"],
        json!([{ "field": format!("/ja/{}", bench.plain), "before": "上書き", "after": "二度目" }])
    );

    // Reset one text: `removed`, an audit row with the text that was removed,
    // and nothing when there is nothing to reset.
    let path = bench.key_path("en", &bench.plain);
    let (status, body) = bench
        .call(request("DELETE", &path, Some(&bench.admin), None))
        .await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "removed": 1 })));
    let (status, body) = bench
        .call(request("DELETE", &path, Some(&bench.admin), None))
        .await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "removed": 0 })));
    let audit = bench.audit_rows().await;
    assert_eq!(audit.len(), 3, "the second reset removed nothing");
    let (row, detail) = &audit[2];
    assert_eq!((row.action.as_str(), row.result.as_str()), ("delete", "ok"));
    assert_eq!(
        row.entity_id.as_deref(),
        Some(format!("en/{}", bench.plain).as_str())
    );
    assert_eq!(
        detail,
        &json!({
            "count": 1,
            "changes": [{ "field": format!("/en/{}", bench.plain), "before": "Replaced", "after": null }],
        })
    );

    // Reset the locale.
    let (status, body) = bench
        .call(request(
            "DELETE",
            "/api/message-overrides/locales/ja",
            Some(&bench.admin),
            None,
        ))
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::OK, json!({ "removed": saved - 1 }))
    );
    let audit = bench.audit_rows().await;
    let (row, detail) = &audit[3];
    assert_eq!(row.action, "delete");
    assert_eq!(row.entity_id.as_deref(), Some("ja"));
    assert_eq!(detail["count"], saved - 1);
    assert_eq!(detail["changes"].as_array().unwrap().len(), saved - 1);

    let (_, served) = bench.call(request("GET", PUBLIC, None, None)).await;
    assert_eq!(served["overrides"], json!({}));
}

/// The largest save the service takes fits in a REST body, and one over the
/// HTTP limit answers like the service does (Tauri has no body limit).
#[tokio::test]
async fn a_save_is_limited_by_the_service_not_by_the_http_body() {
    use crate::message_overrides::{MAX_OVERRIDE_TEXT_CHARS, MAX_SAVE_BYTES};

    let bench = bench().await;
    let catalog = crate::message_catalog().unwrap();
    let text = "あ".repeat(MAX_OVERRIDE_TEXT_CHARS);
    let mut entries = Vec::new();
    let mut bytes = 2;
    for key in catalog.keys().filter(|key| {
        catalog.placeholders(key) == Some(&[])
            && !crate::MESSAGE_OVERRIDE_EXCLUDED_PREFIXES
                .iter()
                .any(|prefix| key.starts_with(prefix))
    }) {
        let entry = json!({ "locale": "ja", "key": key, "text": text });
        bytes += entry.to_string().len() + 1;
        if bytes > MAX_SAVE_BYTES {
            break;
        }
        entries.push(entry);
    }
    assert!(bytes > MAX_SAVE_BYTES, "the catalog fills the limit");
    let count = entries.len();
    let (status, body) = bench
        .call(request(
            "PUT",
            PUBLIC,
            Some(&bench.admin),
            Some(json!({ "entries": entries })),
        ))
        .await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "saved": count })));

    // 1.5 MB to 2 MiB is refused by the service, more by the HTTP layer.
    let each = json!({ "locale": "ja", "key": bench.plain, "text": text });
    let size = each.to_string().len() + 1;
    let mut answers = Vec::new();
    for total in [1_800_000, 2_400_000] {
        answers.push(
            bench
                .call(request(
                    "PUT",
                    PUBLIC,
                    Some(&bench.admin),
                    Some(json!({ "entries": vec![each.clone(); total / size] })),
                ))
                .await,
        );
    }
    assert_eq!(answers[0].0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answers[0].1["field_errors"][0]["field"], "entries");
    assert_eq!(answers[0], answers[1]);
}

/// A tab left open while the server was updated: its save names the old
/// catalog and is refused before anything is written or audited.
#[tokio::test]
async fn a_save_prepared_against_another_catalog_is_refused() {
    let bench = bench().await;
    let put = |fingerprint: &str| {
        let mut body = bench.save_body("ja", "書きたい文言");
        body["fingerprint"] = json!(fingerprint);
        request("PUT", PUBLIC, Some(&bench.admin), Some(body))
    };
    let (status, body) = bench.call(put(&"0".repeat(64))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["kind"], "conflict");
    let (_, list) = bench
        .call(request("GET", ROWS, Some(&bench.admin), None))
        .await;
    assert_eq!(list["rows"], json!([]));
    assert!(bench.audit_rows().await.is_empty());

    let (status, body) = bench.call(put(&bench.fingerprint)).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "saved": 1 })));
}

#[tokio::test]
async fn a_save_of_shown_texts_is_refused_when_one_has_changed_since() {
    let bench = bench().await;
    let put = |text: &str, replaces: serde_json::Value| {
        let mut body = bench.save_body("ja", text);
        body["replaces"] = replaces;
        request("PUT", PUBLIC, Some(&bench.admin), Some(body))
    };
    let (status, _) = bench.call(put("見せた文言", json!([null]))).await;
    assert_eq!(status, StatusCode::OK);
    let (_, list) = bench
        .call(request("GET", ROWS, Some(&bench.admin), None))
        .await;
    let shown = list["rows"][0]["revision"].clone();

    let (status, _) = bench
        .call(put("別の人の文言", json!([shown.clone()])))
        .await;
    assert_eq!(status, StatusCode::OK);
    let audited = bench.audit_rows().await.len();
    let (status, body) = bench.call(put("書かれない", json!([shown]))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["kind"], "conflict");
    let (_, list) = bench
        .call(request("GET", ROWS, Some(&bench.admin), None))
        .await;
    assert_eq!(list["rows"][0]["text"], "別の人の文言");
    assert_eq!(bench.audit_rows().await.len(), audited);
}

#[tokio::test]
async fn a_refused_save_writes_nothing_and_names_the_entry() {
    let bench = bench().await;
    let (status, body) = bench
        .call(request(
            "PUT",
            PUBLIC,
            Some(&bench.admin),
            Some(json!({ "entries": [
                { "locale": "ja", "key": bench.plain, "text": "書かれない" },
                { "locale": "ja", "key": "no.such.key.of.this.app", "text": "x" },
                { "locale": "fr", "key": bench.plain, "text": "x" },
                { "locale": "ja", "key": bench.plain, "text": "x {extra}" },
            ] })),
        ))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["kind"], "validation");
    let fields: Vec<&str> = body["field_errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|error| error["field"].as_str().unwrap())
        .collect();
    assert_eq!(
        fields,
        [
            "ja/no.such.key.of.this.app".to_string(),
            format!("fr/{}", bench.plain),
            format!("ja/{}", bench.plain),
        ]
    );

    // A body that is not the documented shape is refused before the service.
    let (status, _) = bench
        .call(request(
            "PUT",
            PUBLIC,
            Some(&bench.admin),
            Some(json!({ "entries": [{ "locale": "ja", "key": bench.plain }] })),
        ))
        .await;
    assert!(status.is_client_error());
    // A malformed locale in a reset.
    let (status, body) = bench
        .call(request(
            "DELETE",
            "/api/message-overrides/locales/j",
            Some(&bench.admin),
            None,
        ))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["field_errors"][0]["field"], "locale");

    assert!(bench.audit_rows().await.is_empty(), "nothing was written");
    let (_, served) = bench.call(request("GET", PUBLIC, None, None)).await;
    assert_eq!(served["overrides"], json!({}));
}
