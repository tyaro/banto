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
    blank_url, check_open, http_spelling, is_document_url, reload_url, respond, reuse_steps,
    save_and_print_allowed, save_and_print_allowed_from_setting, LocalDocumentWindows,
    OpenDocument, ALLOW_SAVE_AND_PRINT_KEY, DOCUMENTS_DIR_KEY, SCHEME, WINDOW_LABEL_PREFIX,
};
use banto_core::local_document::LocalDocumentError;
use std::path::{Path, PathBuf};
use tauri::http::{header, Method, Response, StatusCode};

const PDF: &[u8] = b"%PDF-1.7\n%%EOF\n";

/// An `AppState` whose session is a fresh account of `role`. Its own helper
/// (not `tests.rs`'s `app_state_as`, which lives in the items section): this
/// file must compile in every scaffold preset, the ones without the items
/// demo included.
async fn state_as(role: Role) -> AppState {
    let state = app_state().await;
    let user = state
        .users
        .create_user("reader", "password123", "閲覧者", role)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
    state
}

/// What a window opened for `relative` right now would have recorded. A
/// name that does not open has no window; the placeholder path only lets the
/// tests show that the request is refused before the file is compared.
async fn opened_now(state: &AppState, relative: &str) -> OpenDocument {
    let path = match check_open(state, relative).await {
        Ok(Ok(resolved)) => resolved.path,
        _ => PathBuf::from("never-opened"),
    };
    OpenDocument {
        relative: relative.to_string(),
        path,
    }
}

/// A session of `role` and a documents folder `<tmp>/docs` holding `a.pdf`,
/// with `<tmp>/secret.pdf` outside it.
async fn state_with_documents(role: Role) -> (AppState, tempfile::TempDir) {
    let state = state_as(role).await;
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

/// One GET of the scheme from a window opened for `relative` just now
/// (`None` = a webview that is not a document window).
async fn get(state: &AppState, relative: Option<&str>) -> Response<Vec<u8>> {
    let open = match relative {
        Some(relative) => Some(opened_now(state, relative).await),
        None => None,
    };
    respond(state, &Method::GET, open).await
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
    // A window opened while the folder was `<tmp>/docs`.
    let window = opened_now(&state, "a.pdf").await;
    let reload = || respond(&state, &Method::GET, Some(window.clone()));
    assert_eq!(reload().await.status(), StatusCode::OK);

    // Moved to a folder without that file: the open window's reload fails.
    let other = tmp.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    state
        .settings
        .set(DOCUMENTS_DIR_KEY, other.to_str().unwrap())
        .await
        .unwrap();
    assert_refusal(&reload().await, StatusCode::NOT_FOUND, "not-found");

    // Blank = off.
    state.settings.set(DOCUMENTS_DIR_KEY, "  ").await.unwrap();
    assert_refusal(&reload().await, StatusCode::NOT_FOUND, "not-configured");

    // A folder that is gone.
    let gone = tmp.path().join("gone");
    state
        .settings
        .set(DOCUMENTS_DIR_KEY, gone.to_str().unwrap())
        .await
        .unwrap();
    assert_refusal(&reload().await, StatusCode::NOT_FOUND, "root-unavailable");
}

/// PR #1081 review: the documents folder moves to one that has a file of the
/// same relative name. The window opened before the move must not pass for
/// the new file - neither by being reused when the name is opened again, nor
/// by quietly serving the new file on a reload.
#[tokio::test]
async fn the_same_name_under_a_moved_folder_is_another_document() {
    let (state, tmp) = state_with_documents(Role::Viewer).await;
    let windows = LocalDocumentWindows::default();
    let old = check_open(&state, "a.pdf").await.unwrap().unwrap();
    let (old_label, _) = windows.register("a.pdf", &old.path);
    let old_window = windows.document_for(&old_label).unwrap();
    // Opening the same name again finds that window.
    assert_eq!(windows.label_showing(&old.path), Some(old_label.clone()));

    let moved = tmp.path().join("moved");
    std::fs::create_dir_all(&moved).unwrap();
    std::fs::write(moved.join("a.pdf"), b"%PDF-1.7\n% the new folder's\n").unwrap();
    state
        .settings
        .set(DOCUMENTS_DIR_KEY, moved.to_str().unwrap())
        .await
        .unwrap();

    // The command resolves the name in the new folder: another file, so the
    // old window is not the one to bring forward - a new window is made.
    let new = check_open(&state, "a.pdf").await.unwrap().unwrap();
    assert_ne!(new.path, old.path);
    assert_eq!(windows.label_showing(&new.path), None);
    let (new_label, _) = windows.register("a.pdf", &new.path);
    assert_ne!(new_label, old_label);

    // The new window reads the new folder's file ...
    let new_window = windows.document_for(&new_label).unwrap();
    let response = respond(&state, &Method::GET, Some(new_window)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.body().as_slice(),
        b"%PDF-1.7\n% the new folder's\n"
    );
    // ... and the old window does not turn into it on a reload.
    assert_refusal(
        &respond(&state, &Method::GET, Some(old_window.clone())).await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
    // Opening the name again now reuses the NEW window.
    assert_eq!(windows.label_showing(&new.path), Some(new_label));

    // Back to the first folder: the old window is that file's again.
    let root = tmp.path().join("docs");
    state
        .settings
        .set(DOCUMENTS_DIR_KEY, root.to_str().unwrap())
        .await
        .unwrap();
    let response = respond(&state, &Method::GET, Some(old_window)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.body().as_slice(), PDF);
}

#[test]
fn reuse_is_by_the_resolved_file_not_by_the_spelling() {
    let windows = LocalDocumentWindows::default();
    let file = Path::new("/docs/sub/a.pdf");
    let (label, _) = windows.register("sub/a.pdf", file);
    // `sub\\a.pdf` resolves to the same file: the same window.
    assert_eq!(windows.label_showing(file), Some(label.clone()));
    // The same spelling that resolved elsewhere: not this window.
    assert_eq!(windows.label_showing(Path::new("/other/sub/a.pdf")), None);
    windows.remove(&label);
    assert_eq!(windows.label_showing(file), None);
}

#[test]
fn a_reused_window_is_sent_to_a_url_it_is_answered_for() {
    let windows = LocalDocumentWindows::default();
    let (label, _) = windows.register("sub/a.pdf", Path::new("/docs/sub/a.pdf"));
    let url = reload_url(&label, "a.pdf").expect("a document label");
    assert!(is_document_url(&url));
    assert_eq!(
        windows
            .document_for_request(&label, url.path())
            .map(|open| open.relative)
            .as_deref(),
        Some("sub/a.pdf")
    );
    assert!(reload_url("main", "a.pdf").is_none());
    assert!(reload_url("doc-x", "a.pdf").is_none());
}

#[test]
fn a_reused_window_reads_through_the_name_checked_now() {
    let windows = LocalDocumentWindows::default();
    let file = Path::new("/docs/real.pdf");
    let (label, _) = windows.register("alias.pdf", file);
    windows.mark_ready(&label);
    windows.update_relative(&label, "real.pdf");
    let url = reload_url(&label, "real.pdf").expect("a document label");
    let shown = windows.document_for(&label).expect("registered");
    assert_eq!(shown.relative, "real.pdf");
    assert_eq!(shown.path, file);
    assert_eq!(
        windows
            .document_for_request(&label, url.path())
            .map(|open| open.relative)
            .as_deref(),
        Some("real.pdf")
    );
    // An unknown label changes nothing and does not panic.
    windows.update_relative("doc-999", "x.pdf");
    assert!(windows.document_for("doc-999").is_none());
}

#[test]
fn a_registration_still_being_built_is_not_a_leftover() {
    let windows = LocalDocumentWindows::default();
    let file = Path::new("/docs/a.pdf");
    let (label, _) = windows.register("a.pdf", file);
    // A second tap finds it while the first call is inside `build()`: it must
    // see "building" (and leave the registration alone), and the scheme still
    // answers the window's first request.
    assert_eq!(windows.label_showing(file), Some(label.clone()));
    assert!(windows.is_building(&label));
    assert!(windows.document_for(&label).is_some());
    // Built: from now on a missing window means a leftover.
    windows.mark_ready(&label);
    assert!(!windows.is_building(&label));
    assert!(windows.document_for(&label).is_some());
    // A failed build removes the registration along with the mark.
    let (failed, _) = windows.register("b.pdf", Path::new("/docs/b.pdf"));
    windows.remove(&failed);
    assert!(!windows.is_building(&failed));
    assert!(windows.document_for(&failed).is_none());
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
        let response = respond(&state, &method, Some(opened_now(&state, "a.pdf").await)).await;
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
    let state = state_as(Role::Admin).await;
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
    let state = state_as(Role::Admin).await;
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
    let relative_for = |label: &str| windows.document_for(label).map(|open| open.relative);
    assert_eq!(relative_for("main"), None);
    let (first, _) = windows.register("sub/a.pdf", Path::new("/docs/sub/a.pdf"));
    let (second, _) = windows.register("b.pdf", Path::new("/docs/b.pdf"));
    assert!(first.starts_with(WINDOW_LABEL_PREFIX));
    assert_ne!(first, second);
    assert_eq!(relative_for(&first).as_deref(), Some("sub/a.pdf"));
    assert_eq!(relative_for(&second).as_deref(), Some("b.pdf"));
    // The app's own windows have no document.
    for label in ["main", "panel-1", "doc-", "doc-999", ""] {
        assert_eq!(relative_for(label), None, "{label:?}");
    }
    windows.remove(&first);
    assert_eq!(relative_for(&first), None);
    // A closed window's label is not handed out again.
    let (third, _) = windows.register("sub/a.pdf", Path::new("/docs/sub/a.pdf"));
    assert_ne!(third, first);
}

#[test]
fn a_request_is_answered_only_for_the_windows_own_url() {
    let windows = LocalDocumentWindows::default();
    let (label, number) = windows.register("sub/a.pdf", Path::new("/docs/sub/a.pdf"));
    let (_other, other_number) = windows.register("b.pdf", Path::new("/docs/b.pdf"));
    let asked = |label: &str, path: &str| {
        windows
            .document_for_request(label, path)
            .map(|open| open.relative)
    };
    // Its own URL, as WebView2 asks for it: whatever the name part says, the
    // document is the recorded one - the URL never names the file.
    let own = crate::local_documents::document_url(number, "a.pdf");
    assert_eq!(asked(&label, own.path()).as_deref(), Some("sub/a.pdf"));
    for name in ["x.pdf", "..%2f..%2fsecret.pdf", "%2e%2e/secret.pdf", ""] {
        assert_eq!(
            asked(&label, &format!("/{number}/{name}")).as_deref(),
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
        assert_eq!(asked(&label, &path), None, "{path:?}");
    }
    // A webview that is not a document window gets nothing, whatever it asks.
    for asking in ["main", "panel-1", "doc-", "doc-999", "1", ""] {
        assert_eq!(asked(asking, own.path()), None, "{asking:?}");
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

// --- The viewer's save and print (ADR-0040 decision 9) ---

#[test]
fn save_and_print_are_hidden_unless_the_setting_says_true() {
    // Absent, blank, `false` and every value that is not exactly `true`
    // hide them: an unreadable value never opens what the default closes.
    for hidden in [
        None,
        Some(""),
        Some("   "),
        Some("false"),
        Some("TRUE"),
        Some("True"),
        Some("1"),
        Some("yes"),
        Some("on"),
        Some("true false"),
        Some("\"true\""),
    ] {
        assert!(
            !save_and_print_allowed_from_setting(hidden),
            "{hidden:?} must hide save and print"
        );
    }
    for shown in [Some("true"), Some(" true "), Some("true\n")] {
        assert!(
            save_and_print_allowed_from_setting(shown),
            "{shown:?} must show save and print"
        );
    }
}

#[tokio::test]
async fn save_and_print_follow_the_setting_of_now() {
    let state = state_as(Role::Viewer).await;
    assert!(
        !save_and_print_allowed(&state).await.unwrap(),
        "hidden until configured"
    );
    for (stored, allowed) in [("true", true), ("false", false), ("maybe", false)] {
        state
            .settings
            .set(ALLOW_SAVE_AND_PRINT_KEY, stored)
            .await
            .expect("save the setting");
        assert_eq!(
            save_and_print_allowed(&state).await.unwrap(),
            allowed,
            "{stored}"
        );
    }
}

#[tokio::test]
async fn save_and_print_are_allowed_with_the_admin_only_settings_command() {
    // An ordinary key of `settings_set`, like `documents.dir`: desktop,
    // admin, audited by key. The key follows the settings rule (conventions
    // §6: dotted, lower case, snake_case item) and is outside the `auth.` /
    // `server.` namespaces that `settings_set` refuses.
    assert_eq!(ALLOW_SAVE_AND_PRINT_KEY, "documents.allow_save_and_print");
    let state = state_as(Role::Admin).await;
    let admin = require_role(&state, Role::Admin, "settings").await.unwrap();
    settings_set_body(
        &state,
        &admin,
        ALLOW_SAVE_AND_PRINT_KEY.to_string(),
        "true".to_string(),
    )
    .await
    .expect("the key is writable through settings_set");
    assert!(save_and_print_allowed(&state).await.unwrap());
    let rows = settings_change_entries(&state).await;
    assert!(
        rows.iter()
            .any(|(_, detail)| *detail == serde_json::json!({ "key": ALLOW_SAVE_AND_PRINT_KEY })),
        "{rows:?}"
    );
}

#[tokio::test]
async fn the_url_a_window_waits_on_reads_nothing() {
    // The window is built on this URL while its viewer is set up. It is on
    // the document scheme (the window may go there) but is not the window's
    // own `/<n>/<name>`, so the scheme refuses it without touching the folder.
    let url = blank_url();
    assert!(is_document_url(&url));
    let windows = LocalDocumentWindows::default();
    let (label, _) = windows.register("a.pdf", Path::new("/docs/a.pdf"));
    assert_eq!(windows.document_for_request(&label, url.path()), None);

    let (state, _tmp) = state_with_documents(Role::Viewer).await;
    let response = respond(&state, &Method::GET, None).await;
    assert_refusal(&response, StatusCode::NOT_FOUND, "not-found");
}

#[test]
fn the_windows_spelling_of_a_document_url_is_the_same_document() {
    // `navigate` gets this spelling on Windows (WebView2 does not know
    // `banto-doc:`). Same path, so the scheme answers it for the same window,
    // and the window's own `on_navigation` lets it through.
    let url = crate::local_documents::document_url(7, "報告 #1?.pdf");
    let http = http_spelling(&url);
    assert_eq!(http.scheme(), "http");
    assert_eq!(http.host_str(), Some("banto-doc.localhost"));
    assert_eq!(http.path(), url.path());
    assert_eq!(http.query(), None);
    assert_eq!(http.fragment(), None);
    assert!(is_document_url(&http));
    let windows = LocalDocumentWindows::default();
    for _ in 0..6 {
        windows.register("x.pdf", Path::new("/docs/x.pdf"));
    }
    let (label, number) = windows.register("a.pdf", Path::new("/docs/a.pdf"));
    assert_eq!(number, 7);
    assert!(windows.document_for_request(&label, http.path()).is_some());
    assert!(is_document_url(&http_spelling(&blank_url())));
}

#[test]
fn a_reused_window_is_not_navigated_when_its_setup_failed() {
    let mut navigated = false;
    let out = reuse_steps(Err("no settings".into()), || {
        navigated = true;
        Ok(())
    });
    assert_eq!(out, Err("no settings".to_string()));
    assert!(!navigated, "navigation must wait for a successful setup");
}

#[test]
fn a_reused_window_is_brought_forward_only_when_setup_and_navigation_went_through() {
    assert_eq!(reuse_steps(Ok(()), || Ok(())), Ok(()));
    // Where the navigation follows the setup (Windows) its failure closes the
    // window; elsewhere it is ignored as before.
    let failed = reuse_steps(Ok(()), || Err("nav".into()));
    if cfg!(windows) {
        assert_eq!(failed, Err("nav".to_string()));
    } else {
        assert_eq!(failed, Ok(()));
    }
}
