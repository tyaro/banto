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
const LANGUAGES: &str = "/api/message-overrides/languages";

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
    bench_with(true).await
}

/// `languages`: whether the service has `with_languages` (the app's does;
/// one without it must keep its old JSON and have no `languages` routes).
async fn bench_with(languages: bool) -> Bench {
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
    let service = if languages {
        crate::open_message_overrides(&pool).expect("open_message_overrides")
    } else {
        crate::message_overrides::MessageOverridesService::new(
            pool.clone(),
            crate::message_catalog().unwrap(),
        )
        .with_excluded_prefixes(crate::MESSAGE_OVERRIDE_EXCLUDED_PREFIXES.iter().copied())
    };
    assert_eq!(service.languages_enabled(), languages);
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
        self.audit_rows_of("message_overrides").await
    }

    /// The same for `resource: "message_languages"`.
    async fn language_audit_rows(
        &self,
    ) -> Vec<(
        banto_admin_services::audit::AuditLogEntry,
        serde_json::Value,
    )> {
        self.audit_rows_of("message_languages").await
    }

    async fn audit_rows_of(
        &self,
        resource: &str,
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
        rows.retain(|row| row.resource == resource);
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
        // This app's service has languages (none added yet).
        json!({ "fingerprint": bench.fingerprint, "overrides": {}, "languages": [] })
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

/// The four `languages` routes, as `(method, path, body)`.
fn language_requests() -> Vec<(&'static str, String, Option<serde_json::Value>)> {
    vec![
        ("GET", LANGUAGES.to_string(), None),
        (
            "POST",
            LANGUAGES.to_string(),
            Some(json!({ "code": "fr", "name": "Français", "fallbackLocale": "en" })),
        ),
        (
            "PUT",
            format!("{LANGUAGES}/fr"),
            Some(
                json!({ "revision": "r", "name": "x", "fallbackLocale": "en", "published": true }),
            ),
        ),
        (
            "DELETE",
            format!("{LANGUAGES}/fr?revision=r&textsRevision=t"),
            None,
        ),
    ]
}

fn add_body(code: &str) -> serde_json::Value {
    json!({ "code": code, "name": "Français", "fallbackLocale": "en" })
}

fn update_body(revision: &str, name: &str, published: bool) -> serde_json::Value {
    json!({ "revision": revision, "name": name, "fallbackLocale": "en", "published": published })
}

#[tokio::test]
async fn the_language_routes_need_an_admin_and_a_denial_is_recorded_on_message_languages() {
    let bench = bench().await;
    // No session: 401, not recorded.
    for (method, path, body) in language_requests() {
        let (status, answer) = bench.call(request(method, &path, None, body)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(answer["kind"], "unauthorized");
    }
    assert!(bench.language_audit_rows().await.is_empty());

    // A language an editor could try to touch.
    let (status, added) = bench
        .call(request(
            "POST",
            LANGUAGES,
            Some(&bench.admin),
            Some(add_body("fr")),
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{added}");

    let mut refused = 0;
    for (name, token) in [("editor", &bench.editor), ("viewer", &bench.viewer)] {
        for (method, path, body) in language_requests() {
            let (status, answer) = bench.call(request(method, &path, Some(token), body)).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{name} {method} {path}");
            assert_eq!(answer["kind"], "forbidden");
            refused += 1;
        }
    }
    let rows = bench.language_audit_rows().await;
    let denied: Vec<_> = rows
        .iter()
        .filter(|(row, _)| row.result == "denied")
        .collect();
    assert_eq!(denied.len(), refused, "one denied row per refusal");
    for (row, _) in &denied {
        assert_eq!(row.action, "denied");
        assert_eq!(row.resource, "message_languages");
        assert_eq!(row.origin, "rest");
    }
    assert_eq!(rows.len(), refused + 1, "and only the admin's addition");
    // The text routes' resource got none of it.
    assert!(bench.audit_rows().await.is_empty());

    let (_, listed) = bench
        .call(request("GET", LANGUAGES, Some(&bench.admin), None))
        .await;
    assert_eq!(listed["languages"][0]["name"], "Français");
    assert_eq!(listed["languages"][0]["published"], false);
}

#[tokio::test]
async fn an_added_language_is_served_only_once_published() {
    let bench = bench().await;
    let (_, added) = bench
        .call(request(
            "POST",
            LANGUAGES,
            Some(&bench.admin),
            Some(add_body("fr")),
        ))
        .await;
    // Not published: not in the public answer.
    let (_, served) = bench.call(request("GET", PUBLIC, None, None)).await;
    assert_eq!(served["languages"], json!([]));

    let (status, updated) = bench
        .call(request(
            "PUT",
            "/api/message-overrides/languages/fr",
            Some(&bench.admin),
            Some(update_body(
                added["revision"].as_str().unwrap(),
                "Français",
                true,
            )),
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let (status, served) = bench.call(request("GET", PUBLIC, None, None)).await;
    assert_eq!(status, StatusCode::OK);
    // Exactly code, name and fallback: no revision, no who, no when.
    assert_eq!(
        served["languages"],
        json!([{ "code": "fr", "name": "Français", "fallbackLocale": "en" }])
    );
}

#[tokio::test]
async fn the_life_of_a_language_is_answered_and_audited() {
    let bench = bench().await;
    let admin = Some(bench.admin.as_str());

    // Add: unpublished, by the admin.
    let (status, added) = bench
        .call(request("POST", LANGUAGES, admin, Some(add_body("fr-ca"))))
        .await;
    assert_eq!(status, StatusCode::OK, "{added}");
    assert_eq!(added["code"], "fr-CA", "the code is made canonical");
    assert_eq!(added["published"], false);
    assert_eq!(added["updatedBy"], "manager");
    let path = format!("{LANGUAGES}/fr-CA");

    // Update: published.
    let (status, updated) = bench
        .call(request(
            "PUT",
            &path,
            admin,
            Some(update_body(
                added["revision"].as_str().unwrap(),
                "Canadian French",
                true,
            )),
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["name"], "Canadian French");
    assert_eq!(updated["published"], true);
    assert_ne!(updated["revision"], added["revision"]);

    // An update that changes nothing is written too.
    let (status, same) = bench
        .call(request(
            "PUT",
            &path,
            admin,
            Some(update_body(
                updated["revision"].as_str().unwrap(),
                "Canadian French",
                true,
            )),
        ))
        .await;
    assert_eq!(status, StatusCode::OK, "{same}");
    assert_ne!(same["revision"], updated["revision"]);

    // A text of the language, to go with it.
    let (status, body) = bench
        .call(request(
            "PUT",
            PUBLIC,
            admin,
            Some(bench.save_body("fr-CA", "texte")),
        ))
        .await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "saved": 1 })));

    // List: one language, one text, the keys that can be translated.
    let (_, listed) = bench.call(request("GET", LANGUAGES, admin, None)).await;
    let languages = listed["languages"].as_array().unwrap();
    assert_eq!(languages.len(), 1);
    assert_eq!(languages[0]["code"], "fr-CA");
    assert_eq!(languages[0]["translated"], 1);
    assert!(languages[0]["translatable"].as_u64().unwrap() >= 1);
    assert!(languages[0].get("stored").is_none());
    assert!(languages[0].get("textsRevision").is_none());
    // What its texts are recognised by comes with the rows, per locale.
    let (_, seen_rows) = bench.call(request("GET", ROWS, admin, None)).await;
    assert_eq!(seen_rows["rows"].as_array().unwrap().len(), 1);
    let texts_revisions = seen_rows["textsRevisions"].as_object().unwrap();
    assert_eq!(texts_revisions.keys().collect::<Vec<_>>(), ["fr-CA"]);

    // Remove with its current revision and the texts as listed: the text
    // goes with it.
    let (status, body) = bench
        .call(request(
            "DELETE",
            &format!(
                "{path}?revision={}&textsRevision={}",
                same["revision"].as_str().unwrap(),
                texts_revisions["fr-CA"].as_str().unwrap()
            ),
            admin,
            None,
        ))
        .await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "removed": 1 })));
    let (_, listed) = bench.call(request("GET", LANGUAGES, admin, None)).await;
    assert_eq!(listed["languages"], json!([]));
    let (_, rows) = bench.call(request("GET", ROWS, admin, None)).await;
    assert_eq!(rows["rows"], json!([]));

    // The audit rows: create, update, update (no change), delete.
    let audit = bench.language_audit_rows().await;
    let shape: Vec<_> = audit
        .iter()
        .map(|(row, _)| {
            (
                row.action.as_str(),
                row.result.as_str(),
                row.origin.as_str(),
                row.entity_id.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            ("create", "ok", "rest", Some("fr-CA")),
            ("update", "ok", "rest", Some("fr-CA")),
            ("update", "ok", "rest", Some("fr-CA")),
            ("delete", "ok", "rest", Some("fr-CA")),
        ]
    );
    assert!(audit
        .iter()
        .all(|(row, _)| row.actor_username.as_deref() == Some("manager")));
    assert_eq!(
        audit[0].1,
        json!({ "changes": [
            { "field": "/fallbackLocale", "before": null, "after": "en" },
            { "field": "/name", "before": null, "after": "Français" },
            { "field": "/published", "before": null, "after": false },
        ] })
    );
    assert_eq!(
        audit[1].1,
        json!({ "changes": [
            { "field": "/name", "before": "Français", "after": "Canadian French" },
            { "field": "/published", "before": false, "after": true },
        ] })
    );
    assert_eq!(audit[2].1, json!({ "changes": [] }));
    assert_eq!(audit[3].1["removedOverrides"], 1);
    assert_eq!(audit[3].1["changes"].as_array().unwrap().len(), 3);
    let text = serde_json::to_string(&audit.iter().map(|(_, d)| d).collect::<Vec<_>>()).unwrap();
    assert!(
        !text.contains(added["revision"].as_str().unwrap()),
        "no revision in a detail"
    );
    // The text routes' audit rows are only the text save.
    assert_eq!(bench.audit_rows().await.len(), 1);
}

#[tokio::test]
async fn a_refused_language_change_writes_nothing_and_leaves_no_audit_row() {
    let bench = bench().await;
    let admin = Some(bench.admin.as_str());
    let (_, added) = bench
        .call(request("POST", LANGUAGES, admin, Some(add_body("fr"))))
        .await;
    let revision = added["revision"].as_str().unwrap().to_string();
    bench
        .call(request(
            "PUT",
            PUBLIC,
            admin,
            Some(bench.save_body("fr", "x")),
        ))
        .await;
    let audit_before = bench.language_audit_rows().await.len();
    assert_eq!(audit_before, 1);
    let (_, listed) = bench.call(request("GET", ROWS, admin, None)).await;
    let texts = listed["textsRevisions"]["fr"].as_str().unwrap().to_string();

    // An old revision: 409 with the language as it is, nothing changed.
    let (status, body) = bench
        .call(request(
            "PUT",
            &format!("{LANGUAGES}/fr"),
            admin,
            Some(update_body("old", "Changed", true)),
        ))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["kind"], "conflict");
    assert_eq!(body["current"]["revision"], revision);
    assert_eq!(body["current"]["name"], "Français");
    let (status, body) = bench
        .call(request(
            "DELETE",
            &format!("{LANGUAGES}/fr?revision=old&textsRevision={texts}"),
            admin,
            None,
        ))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // The texts changed after the removal was confirmed - reworded (as
    // many as before), then taken away: 409 with the language as it is,
    // nothing removed. (A text added: the service's own tests.)
    let seen = format!("{LANGUAGES}/fr?revision={revision}&textsRevision={texts}");
    bench
        .call(request(
            "PUT",
            PUBLIC,
            admin,
            Some(bench.save_body("fr", "y")),
        ))
        .await;
    let (status, body) = bench.call(request("DELETE", &seen, admin, None)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["kind"], "conflict");
    assert_eq!(body["current"]["revision"], revision);
    let (_, rows) = bench.call(request("GET", ROWS, admin, None)).await;
    assert_eq!(rows["rows"][0]["text"], "y");
    let (status, _) = bench
        .call(request(
            "DELETE",
            &bench.key_path("fr", &bench.plain),
            admin,
            None,
        ))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = bench.call(request("DELETE", &seen, admin, None)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    // The text as it was confirmed, for the checks below.
    bench
        .call(request(
            "PUT",
            PUBLIC,
            admin,
            Some(bench.save_body("fr", "x")),
        ))
        .await;

    // An empty `textsRevision` is a value ("there are no texts"), not a
    // missing one: with an old revision it is a conflict, not a 400.
    let (status, body) = bench
        .call(request(
            "DELETE",
            &format!("{LANGUAGES}/fr?revision=old&textsRevision="),
            admin,
            None,
        ))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // No revision at all, or only one of the two: refused, nothing removed.
    for path in [
        format!("{LANGUAGES}/fr"),
        format!("{LANGUAGES}/fr?x=1"),
        format!("{LANGUAGES}/fr?revision={revision}"),
        format!("{LANGUAGES}/fr?textsRevision={texts}"),
        format!("{LANGUAGES}/fr?revision={revision}&texts_revision={texts}"),
    ] {
        let (status, body) = bench.call(request("DELETE", &path, admin, None)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {body}");
        assert_eq!(body["kind"], "bad_request");
    }

    // No such language.
    let (status, body) = bench
        .call(request(
            "PUT",
            &format!("{LANGUAGES}/de"),
            admin,
            Some(update_body("r", "x", true)),
        ))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, _) = bench
        .call(request(
            "DELETE",
            &format!("{LANGUAGES}/de?revision=r&textsRevision=t"),
            admin,
            None,
        ))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Refused values name their fields: a catalog locale, an empty name and
    // a fallback that is not one; and the same code twice.
    let (status, body) = bench
        .call(request(
            "POST",
            LANGUAGES,
            admin,
            Some(json!({ "code": "en", "name": " ", "fallbackLocale": "zz" })),
        ))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["kind"], "validation");
    let fields: Vec<&str> = body["field_errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|error| error["field"].as_str().unwrap())
        .collect();
    for field in ["code", "name", "fallbackLocale"] {
        assert!(fields.contains(&field), "{field} in {fields:?}");
    }
    let (status, _) = bench
        .call(request("POST", LANGUAGES, admin, Some(add_body("fr"))))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = bench
        .call(request(
            "PUT",
            &format!("{LANGUAGES}/fr"),
            admin,
            Some(json!({ "revision": revision, "name": "x", "fallbackLocale": "zz", "published": true })),
        ))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["field_errors"][0]["field"], "fallbackLocale");

    // A body of another shape is refused before the service.
    for (method, path, body) in [
        (
            "POST",
            LANGUAGES.to_string(),
            json!({ "code": "de", "name": "x", "fallbackLocale": "en", "published": true }),
        ),
        (
            "PUT",
            format!("{LANGUAGES}/fr"),
            json!({ "revision": revision, "name": "x", "fallbackLocale": "en" }),
        ),
    ] {
        let (status, _) = bench.call(request(method, &path, admin, Some(body))).await;
        assert!(status.is_client_error(), "{method} {path}");
    }

    // Nothing changed: the language, its text and the audit log.
    let (_, listed) = bench.call(request("GET", LANGUAGES, admin, None)).await;
    assert_eq!(listed["languages"].as_array().unwrap().len(), 1);
    assert_eq!(listed["languages"][0]["revision"], revision);
    assert_eq!(listed["languages"][0]["translated"], 1);
    let (_, listed) = bench.call(request("GET", ROWS, admin, None)).await;
    assert_eq!(listed["textsRevisions"]["fr"], texts);
    assert_eq!(bench.language_audit_rows().await.len(), audit_before);
}

#[tokio::test]
async fn without_with_languages_there_are_no_language_routes_and_the_json_is_as_it_was() {
    let bench = bench_with(false).await;
    for (method, path, body) in language_requests() {
        // (Without a session an unknown path under the guarded router is
        // answered 401 by its layer, as it was before languages.)
        let (status, _) = bench
            .call(request(method, &path, Some(&bench.admin), body))
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    let (status, served) = bench.call(request("GET", PUBLIC, None, None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        served,
        json!({ "fingerprint": bench.fingerprint, "overrides": {} })
    );
    assert!(bench.language_audit_rows().await.is_empty());
}
