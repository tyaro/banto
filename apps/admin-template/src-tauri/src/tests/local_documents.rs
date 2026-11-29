//! Issue #1071 second half / ADR-0040: the `banto-doc` scheme and the check
//! behind `local_document_open` (`src/local_documents.rs`).
//!
//! The path rule itself (`..`, absolute paths, links, `docs` vs `docs2`,
//! percent-encoding, the magic bytes) is pinned in
//! `banto_core::local_document`'s own tests. Here: what the wiring adds -
//! the scheme answers only a registered document window, checks the session
//! and the folder setting on every request, and never answers with a type a
//! webview would run.

use super::*;
use crate::local_documents::{
    check_open, is_document_url, respond, LocalDocumentWindows, DOCUMENTS_DIR_KEY, SCHEME,
    WINDOW_LABEL_PREFIX,
};
use banto_core::local_document::LocalDocumentError;
use tauri::http::{header, Method, Response, StatusCode};

const PDF: &[u8] = b"%PDF-1.7\n%%EOF\n";

/// A session of `role` and a documents folder `<tmp>/docs` holding `a.pdf`,
/// with `<tmp>/secret.pdf` outside it.
async fn state_with_documents(role: Role) -> (AppState, tempfile::TempDir) {
    let state = app_state_as(role).await;
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("docs");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.pdf"), PDF).unwrap();
    std::fs::write(root.join("page.pdf"), b"<html><script>1</script></html>").unwrap();
    std::fs::write(tmp.path().join("secret.pdf"), PDF).unwrap();
    state
        .settings
        .set(DOCUMENTS_DIR_KEY, root.to_str().unwrap())
        .await
        .expect("save documents.dir");
    (state, tmp)
}

async fn get(state: &AppState, relative: Option<&str>) -> Response<Vec<u8>> {
    respond(state, &Method::GET, relative.map(str::to_string)).await
}

fn header_of(response: &Response<Vec<u8>>, name: header::HeaderName) -> &str {
    response
        .headers()
        .get(name)
        .map(|v| v.to_str().unwrap())
        .unwrap_or_default()
}

/// A refusal is plain text that no webview runs.
fn assert_refusal(response: &Response<Vec<u8>>, status: StatusCode, code: &str) {
    assert_eq!(response.status(), status, "{code}");
    assert_eq!(response.body().as_slice(), code.as_bytes());
    assert_eq!(
        header_of(response, header::CONTENT_TYPE),
        "text/plain; charset=utf-8"
    );
    assert_eq!(
        header_of(response, header::X_CONTENT_TYPE_OPTIONS),
        "nosniff"
    );
    assert_eq!(
        header_of(response, header::CONTENT_SECURITY_POLICY),
        "default-src 'none'; sandbox"
    );
}

#[tokio::test]
async fn the_scheme_serves_a_registered_document_as_a_pdf() {
    let (state, _tmp) = state_with_documents(Role::Viewer).await;
    let response = get(&state, Some("a.pdf")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.body().as_slice(), PDF);
    assert_eq!(
        header_of(&response, header::CONTENT_TYPE),
        "application/pdf"
    );
    assert_eq!(
        header_of(&response, header::X_CONTENT_TYPE_OPTIONS),
        "nosniff"
    );
    assert_eq!(header_of(&response, header::CONTENT_DISPOSITION), "inline");
    assert_eq!(header_of(&response, header::CACHE_CONTROL), "no-store");
}

#[tokio::test]
async fn the_scheme_answers_nothing_to_a_webview_that_is_not_a_document_window() {
    let (state, _tmp) = state_with_documents(Role::Admin).await;
    // The main window, a panel, anything the command did not open: there is
    // no document for its label, whatever URL it asked for.
    assert_refusal(&get(&state, None).await, StatusCode::NOT_FOUND, "not-found");
}

#[tokio::test]
async fn the_scheme_checks_the_path_again_on_every_request() {
    let (state, _tmp) = state_with_documents(Role::Viewer).await;
    // Even if a bad path were recorded for a window, the read refuses it.
    for (relative, status, code) in [
        ("../secret.pdf", StatusCode::BAD_REQUEST, "invalid-path"),
        ("..\\secret.pdf", StatusCode::BAD_REQUEST, "invalid-path"),
        ("C:\\secret.pdf", StatusCode::BAD_REQUEST, "invalid-path"),
        ("/secret.pdf", StatusCode::BAD_REQUEST, "invalid-path"),
        ("%2e%2e/secret.pdf", StatusCode::NOT_FOUND, "not-found"),
        ("nope.pdf", StatusCode::NOT_FOUND, "not-found"),
        ("a.txt", StatusCode::UNSUPPORTED_MEDIA_TYPE, "not-pdf"),
        // A `.pdf` name with a web page inside: never served as anything.
        ("page.pdf", StatusCode::UNSUPPORTED_MEDIA_TYPE, "not-pdf"),
    ] {
        assert_refusal(&get(&state, Some(relative)).await, status, code);
    }
}

#[tokio::test]
async fn the_scheme_follows_the_folder_setting_of_now() {
    let (state, tmp) = state_with_documents(Role::Viewer).await;
    assert_eq!(get(&state, Some("a.pdf")).await.status(), StatusCode::OK);

    // Moved to a folder without that file: the open window's reload fails.
    let other = tmp.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    state
        .settings
        .set(DOCUMENTS_DIR_KEY, other.to_str().unwrap())
        .await
        .unwrap();
    assert_refusal(
        &get(&state, Some("a.pdf")).await,
        StatusCode::NOT_FOUND,
        "not-found",
    );

    // Blank = off.
    state.settings.set(DOCUMENTS_DIR_KEY, "  ").await.unwrap();
    assert_refusal(
        &get(&state, Some("a.pdf")).await,
        StatusCode::NOT_FOUND,
        "not-configured",
    );

    // A folder that is gone.
    let gone = tmp.path().join("gone");
    state
        .settings
        .set(DOCUMENTS_DIR_KEY, gone.to_str().unwrap())
        .await
        .unwrap();
    assert_refusal(
        &get(&state, Some("a.pdf")).await,
        StatusCode::NOT_FOUND,
        "root-unavailable",
    );
}

#[tokio::test]
async fn the_scheme_needs_a_session_on_every_request() {
    let (state, _tmp) = state_with_documents(Role::Viewer).await;
    assert_eq!(get(&state, Some("a.pdf")).await.status(), StatusCode::OK);
    // Logged out: the window that is still open can no longer (re)load.
    state.set_session_for_test(None);
    assert_refusal(
        &get(&state, Some("a.pdf")).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
}

#[tokio::test]
async fn the_scheme_only_answers_get() {
    let (state, _tmp) = state_with_documents(Role::Admin).await;
    for method in [Method::POST, Method::PUT, Method::DELETE, Method::HEAD] {
        let response = respond(&state, &method, Some("a.pdf".to_string())).await;
        assert_refusal(
            &response,
            StatusCode::METHOD_NOT_ALLOWED,
            "method-not-allowed",
        );
    }
}

#[tokio::test]
async fn opening_needs_a_session_and_answers_refusals_by_code() {
    let (state, _tmp) = state_with_documents(Role::Viewer).await;
    // Any role opens a document inside the folder.
    let resolved = check_open(&state, "a.pdf")
        .await
        .expect("a session")
        .expect("inside the folder");
    assert_eq!(resolved.file_name, "a.pdf");

    for (relative, refusal) in [
        ("../secret.pdf", LocalDocumentError::InvalidPath),
        ("nope.pdf", LocalDocumentError::NotFound),
        ("a.txt", LocalDocumentError::NotPdf),
        ("page.pdf", LocalDocumentError::NotPdf),
    ] {
        assert_eq!(
            check_open(&state, relative).await.expect("a session"),
            Err(refusal),
            "{relative:?}"
        );
    }

    // Nothing was written or audited by any of it.
    let audit = state.audit.list(ListParams::default()).await.unwrap();
    assert!(
        audit.rows.iter().all(|r| r.resource != "documents"),
        "opening a document is a read: no audit row"
    );

    state.set_session_for_test(None);
    assert!(matches!(
        check_open(&state, "a.pdf").await,
        Err(BantoError::Unauthorized)
    ));
}

#[tokio::test]
async fn opening_is_off_until_a_folder_is_configured() {
    let state = app_state_as(Role::Admin).await;
    assert_eq!(
        check_open(&state, "a.pdf").await.expect("a session"),
        Err(LocalDocumentError::NotConfigured)
    );
    assert_refusal(
        &get(&state, Some("a.pdf")).await,
        StatusCode::NOT_FOUND,
        "not-configured",
    );
}

#[tokio::test]
async fn the_folder_is_set_with_the_admin_only_settings_command() {
    // `documents.dir` is an ordinary key of `settings_set` (desktop, admin,
    // audited by key only - the path is not in the audit row).
    let state = app_state_as(Role::Admin).await;
    let admin = require_role(&state, Role::Admin, "settings").await.unwrap();
    settings_set_body(
        &state,
        &admin,
        DOCUMENTS_DIR_KEY.to_string(),
        "C:\\docs".to_string(),
    )
    .await
    .expect("documents.dir is writable through settings_set");
    let rows = settings_change_entries(&state).await;
    assert!(
        rows.iter()
            .any(|(_, detail)| *detail == serde_json::json!({ "key": DOCUMENTS_DIR_KEY })),
        "{rows:?}"
    );
}

#[test]
fn only_the_document_scheme_counts_as_a_document_url() {
    for url in [
        "banto-doc://localhost/1/a.pdf",
        "http://banto-doc.localhost/1/a.pdf",
        "https://banto-doc.localhost/1/a.pdf",
    ] {
        assert!(is_document_url(&url.parse().unwrap()), "{url}");
    }
    for url in [
        "https://example.com/a.pdf",
        "http://banto-doc.localhost.example.com/a.pdf",
        "http://xbanto-doc.localhost/a.pdf",
        "http://banto-doc.example.com/a.pdf",
        "http://tauri.localhost/",
        "http://localhost:1420/",
        "banto-doc://example.com/a.pdf",
        "file:///C:/docs/a.pdf",
        "about:blank",
        "javascript:alert(1)",
        "data:text/html,x",
    ] {
        assert!(!is_document_url(&url.parse().unwrap()), "{url}");
    }
    assert_eq!(SCHEME, "banto-doc");
}

#[test]
fn a_document_window_reads_only_what_was_recorded_for_it() {
    let windows = LocalDocumentWindows::default();
    assert_eq!(windows.relative_for("main"), None);
    let (first, _) = windows.register("sub/a.pdf");
    let (second, _) = windows.register("b.pdf");
    assert!(first.starts_with(WINDOW_LABEL_PREFIX));
    assert_ne!(first, second);
    assert_eq!(windows.relative_for(&first).as_deref(), Some("sub/a.pdf"));
    assert_eq!(windows.relative_for(&second).as_deref(), Some("b.pdf"));
    // The app's own windows have no document.
    for label in ["main", "panel-1", "doc-", "doc-999", ""] {
        assert_eq!(windows.relative_for(label), None, "{label:?}");
    }
    windows.remove(&first);
    assert_eq!(windows.relative_for(&first), None);
    // A closed window's label is not handed out again.
    let (third, _) = windows.register("sub/a.pdf");
    assert_ne!(third, first);
}

#[test]
fn a_request_is_answered_only_for_the_windows_own_url() {
    let windows = LocalDocumentWindows::default();
    let (label, number) = windows.register("sub/a.pdf");
    let (_other, other_number) = windows.register("b.pdf");
    // Its own URL, as WebView2 asks for it: whatever the name part says, the
    // document is the recorded one - the URL never names the file.
    let own = crate::local_documents::document_url(number, "a.pdf");
    assert_eq!(
        windows.document_for_request(&label, own.path()).as_deref(),
        Some("sub/a.pdf")
    );
    for name in ["x.pdf", "..%2f..%2fsecret.pdf", "%2e%2e/secret.pdf", ""] {
        assert_eq!(
            windows
                .document_for_request(&label, &format!("/{number}/{name}"))
                .as_deref(),
            Some("sub/a.pdf"),
            "{name:?}"
        );
    }
    // Anything else it asks for (the webview's favicon request, another
    // window's number) is not answered with a document.
    for path in [
        "/favicon.ico".to_string(),
        "/".to_string(),
        String::new(),
        format!("/{number}"),
        format!("/{other_number}/b.pdf"),
        format!("//{number}/a.pdf"),
        format!("/0{number}/a.pdf"),
    ] {
        assert_eq!(
            windows.document_for_request(&label, &path),
            None,
            "{path:?}"
        );
    }
    // A webview that is not a document window gets nothing, whatever it asks.
    for asking in ["main", "panel-1", "doc-", "doc-999", "1", ""] {
        assert_eq!(
            windows.document_for_request(asking, own.path()),
            None,
            "{asking:?}"
        );
    }
}

#[test]
fn the_window_url_keeps_the_file_name_as_one_path_segment() {
    let url = crate::local_documents::document_url(7, "報告 #1?.pdf");
    assert!(is_document_url(&url));
    assert_eq!(url.query(), None);
    assert_eq!(url.fragment(), None);
    assert_eq!(url.path_segments().map(Iterator::count), Some(2));
    assert!(url.path().starts_with("/7/"));
}
