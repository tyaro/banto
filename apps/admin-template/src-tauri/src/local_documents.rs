//! Opening a local PDF in a window of the app, inside the documents folder
//! only (Issue #1071 second half, ADR-0040, docs/recipes/open-local-pdf.md).
//!
//! The shape:
//!
//! - The screen calls the `local_document_open` command with a **relative**
//!   path. The command authorizes the session (any role), reads the documents
//!   folder from the settings (`documents.dir`), checks the path with
//!   `banto_core::local_document` and opens a window labelled `doc-<n>`.
//! - That window's top-level page is `banto-doc://localhost/<n>/<name>` (on
//!   Windows WebView2 shows it as `http://banto-doc.localhost/...`), answered
//!   by [`handle_request`] with `Content-Type: application/pdf`, so the
//!   webview's built-in PDF viewer draws it. The window closes with its own
//!   close button. Opening a document that already has a window brings it
//!   forward and loads its URL again (so a refusal left on screen by an
//!   earlier reload is replaced by the document).
//!
//! What keeps this narrow:
//!
//! - **The URL carries no file path.** The scheme answers a request only for
//!   a webview that the command opened ([`LocalDocumentWindows`], keyed by
//!   the webview's label), and what it reads is the relative path the command
//!   recorded for that window. The URL is `/<n>/<name>`: `<n>` is compared
//!   with the window's own number (so the webview's `/favicon.ico` request is
//!   not answered with the PDF again) and `<name>` is for the viewer's title
//!   only - neither is ever turned into a path. So nothing is percent-decoded
//!   into a path, and the main window (or a panel) asking this scheme for
//!   anything gets 404.
//! - **Every request is checked again**: session, folder setting, and the
//!   full path rule (`read_local_document`: lexical check, `canonicalize`,
//!   "under the canonical folder", `.pdf`, size, `%PDF-`). The check at open
//!   time is only there to answer the screen with a reason.
//! - **The scheme never answers with anything a webview would run.** A page
//!   on a registered custom scheme counts as the app's own origin, and app
//!   commands (unlike plugin commands) are not gated by capabilities here -
//!   so "the document window has no capability" is NOT what protects the
//!   commands. What does: the only 200 is `application/pdf` + `nosniff`
//!   whose bytes start with `%PDF-`; every refusal is `text/plain` with a
//!   `sandbox` CSP. The window also refuses to navigate anywhere else and to
//!   open new windows (links inside a PDF do nothing).
//! - **The viewer's save and print are hidden unless the setting allows
//!   them** (`documents.allow_save_and_print`, ADR-0040 decision 9; Windows /
//!   WebView2 only): the toolbar's save, save-as and print buttons, the
//!   browser's accelerator keys (Ctrl+S, Ctrl+P, ...) and the right-click
//!   menu. The setting is read each time a document is opened, and applied
//!   BEFORE the window loads the PDF (the window is built on a URL the scheme
//!   refuses, then sent to the document). This keeps a copy from being made
//!   by accident - it is not a guarantee: the screen can be photographed and
//!   the file itself is still in the folder.
//! - The label `doc-*` is in no capability (`capabilities/default.json` lists
//!   `main` and `panel-*`), so plugin commands (panel windows, the opener,
//!   `core:*`) are refused there. `openLocalDocument.test.ts` pins it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use admin_template_core::users::Role;
use banto_core::local_document::{
    document_root_from_setting, probe_local_document, read_local_document, LocalDocument,
    LocalDocumentError, ResolvedDocument, DEFAULT_MAX_DOCUMENT_BYTES,
};
use banto_core::BantoError;
use serde::Serialize;
use tauri::http::{header, Method, Request, Response, StatusCode};
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, Manager, Runtime, UriSchemeContext, UriSchemeResponder, Url, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use super::{require_role, AppState};

/// The custom URI scheme the document windows load from.
pub(crate) const SCHEME: &str = "banto-doc";

/// The settings key of the documents folder: an absolute path. Absent or
/// blank = the feature is off. Written with the admin-only `settings_set`
/// (desktop only - there is no REST route that writes `settings`, so a LAN
/// client cannot move the folder).
pub(crate) const DOCUMENTS_DIR_KEY: &str = "documents.dir";

/// The settings key that lets the viewer save and print: `"true"` shows the
/// viewer's save / save-as / print buttons and leaves its keys and
/// right-click menu alone. Absent or anything else = hidden (the default,
/// ADR-0040 decision 9). Written like [`DOCUMENTS_DIR_KEY`], read each time a
/// document is opened. Windows (WebView2) only - elsewhere nothing reads it.
pub(crate) const ALLOW_SAVE_AND_PRINT_KEY: &str = "documents.allow_save_and_print";

/// Document windows are labelled `doc-<n>`. No capability names this prefix.
pub(crate) const WINDOW_LABEL_PREFIX: &str = "doc-";

/// The audit resource a refusal would be recorded under. Every role may
/// open documents, so in practice nothing is recorded (conventions §1: no
/// session is not a `denied` row).
const RESOURCE: &str = "documents";

/// The command's answer. `result` is `"opened"` or a refusal code
/// (`LocalDocumentError::code`); the text per code is the frontend's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LocalDocumentOpenResult {
    result: &'static str,
}

impl LocalDocumentOpenResult {
    const OPENED: Self = Self { result: "opened" };

    fn refused(error: LocalDocumentError) -> Self {
        Self {
            result: error.code(),
        }
    }
}

/// What one document window shows, as the command checked it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenDocument {
    /// The relative path asked for - what every request resolves again.
    pub(crate) relative: String,
    /// The canonical file it resolved to when the window was opened. A
    /// window shows THIS file only: once `relative` resolves elsewhere (the
    /// folder setting moved, a link was repointed) its requests are refused,
    /// and opening `relative` again makes a new window for the new file.
    pub(crate) path: PathBuf,
}

/// Which document each open document window shows: label -> what the
/// command checked. The scheme reads from here, never from a URL.
#[derive(Default)]
pub(crate) struct LocalDocumentWindows {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    next: u64,
    open: HashMap<String, OpenDocument>,
    /// Labels whose window is still being built (registered, `build()` not
    /// returned yet). Their first request may already be in flight.
    building: std::collections::HashSet<String>,
}

impl LocalDocumentWindows {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // A panic while holding this lock cannot leave the map half-written
        // (single inserts / removes), so a poisoned lock is still usable.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The window already showing the file at the canonical `path`, if any.
    /// By the resolved file, not by the relative name: the same name under a
    /// documents folder that has since moved is a different document (and
    /// `sub/a.pdf` / `sub\a.pdf` are the same one).
    pub(crate) fn label_showing(&self, path: &Path) -> Option<String> {
        self.lock()
            .open
            .iter()
            .find(|(_, shown)| shown.path == path)
            .map(|(label, _)| label.clone())
    }

    /// Records a new window for `relative`, which resolved to the canonical
    /// `path`: its label and its number.
    pub(crate) fn register(&self, relative: &str, path: &Path) -> (String, u64) {
        let mut inner = self.lock();
        inner.next += 1;
        let number = inner.next;
        let label = format!("{WINDOW_LABEL_PREFIX}{number}");
        inner.building.insert(label.clone());
        inner.open.insert(
            label.clone(),
            OpenDocument {
                relative: relative.to_string(),
                path: path.to_path_buf(),
            },
        );
        (label, number)
    }

    /// Points the registration `label` at the relative path just checked for
    /// the same file (`path` stays). A link inside the folder can be gone or
    /// repointed while another name of the same file still resolves; the
    /// window must read through the name that works now.
    pub(crate) fn update_relative(&self, label: &str, relative: &str) {
        if let Some(open) = self.lock().open.get_mut(label) {
            open.relative = relative.to_string();
        }
    }

    /// The window for `label` finished building (`build()` returned Ok).
    pub(crate) fn mark_ready(&self, label: &str) {
        self.lock().building.remove(label);
    }

    /// Whether the registration `label` is still being built into a window.
    /// A still-building registration is not a leftover: ask this BEFORE
    /// looking up the window, or a build finishing in between reads as one.
    pub(crate) fn is_building(&self, label: &str) -> bool {
        self.lock().building.contains(label)
    }

    /// What the webview `label` may read; `None` for every webview that is
    /// not an open document window.
    pub(crate) fn document_for(&self, label: &str) -> Option<OpenDocument> {
        self.lock().open.get(label).cloned()
    }

    pub(crate) fn remove(&self, label: &str) {
        let mut inner = self.lock();
        inner.open.remove(label);
        inner.building.remove(label);
    }

    /// What one request of the scheme may read: the document recorded for
    /// the asking webview, and only when it asks for its own URL
    /// (`/<n>/...` of the window `doc-<n>`). The path is compared, never
    /// turned into a file path. Anything else a document window asks for -
    /// the webview's own `/favicon.ico` request, say - gets nothing instead
    /// of a second read of the PDF.
    pub(crate) fn document_for_request(&self, label: &str, uri_path: &str) -> Option<OpenDocument> {
        let number = label.strip_prefix(WINDOW_LABEL_PREFIX)?;
        let (first, _name) = uri_path.strip_prefix('/')?.split_once('/')?;
        if first != number {
            return None;
        }
        self.document_for(label)
    }
}

/// The documents folder as configured now. Read on every use, so a change of
/// the setting takes effect on the next request without a restart.
async fn documents_root(state: &AppState) -> Result<Option<PathBuf>, BantoError> {
    let value = state.settings.get(DOCUMENTS_DIR_KEY).await?;
    Ok(document_root_from_setting(value.as_deref()))
}

/// Whether the stored value of [`ALLOW_SAVE_AND_PRINT_KEY`] allows the
/// viewer's save and print. Only `true` does (the spelling the other boolean
/// settings store); absent, blank, `false` and anything unreadable hide them.
pub(crate) fn save_and_print_allowed_from_setting(value: Option<&str>) -> bool {
    value.is_some_and(|value| value.trim() == "true")
}

/// The viewer's save and print as configured now.
pub(crate) async fn save_and_print_allowed(state: &AppState) -> Result<bool, BantoError> {
    let value = state.settings.get(ALLOW_SAVE_AND_PRINT_KEY).await?;
    Ok(save_and_print_allowed_from_setting(value.as_deref()))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, LocalDocumentError> + Send + 'static,
) -> Result<T, LocalDocumentError> {
    // A panicked or cancelled read is "nothing readable".
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or(Err(LocalDocumentError::NotFound))
}

/// The command's check, without the window: session, folder, path, content
/// head. `Err` = no session (or the settings could not be read); the inner
/// `Err` = a refusal the screen shows by its code.
pub(crate) async fn check_open(
    state: &AppState,
    relative: &str,
) -> Result<Result<ResolvedDocument, LocalDocumentError>, BantoError> {
    require_role(state, Role::Viewer, RESOURCE).await?;
    let root = documents_root(state).await?;
    let relative = relative.to_string();
    Ok(blocking(move || {
        probe_local_document(root.as_deref(), &relative, DEFAULT_MAX_DOCUMENT_BYTES)
    })
    .await)
}

/// `banto-doc://localhost/<n>/<name>`. The path is decoration (the viewer's
/// title and "save as" name); [`handle_request`] only compares `<n>`.
pub(crate) fn document_url(number: u64, file_name: &str) -> Url {
    let mut url = Url::parse(&format!("{SCHEME}://localhost/")).expect("a constant URL");
    if let Ok(mut segments) = url.path_segments_mut() {
        segments
            .pop_if_empty()
            .push(&number.to_string())
            .push(file_name);
    }
    url
}

/// The URL a reused window `label` is sent to again: its own `/<n>/<name>`,
/// which [`LocalDocumentWindows::document_for_request`] answers.
pub(crate) fn reload_url(label: &str, file_name: &str) -> Option<Url> {
    let number = label.strip_prefix(WINDOW_LABEL_PREFIX)?.parse().ok()?;
    Some(document_url(number, file_name))
}

/// Where a window waits while its viewer is being set up: on the document
/// scheme (so `on_navigation` lets it through), but not a URL
/// [`LocalDocumentWindows::document_for_request`] answers - the scheme refuses
/// it with a few bytes of text, and nothing is read from the folder.
pub(crate) fn blank_url() -> Url {
    Url::parse(&format!("{SCHEME}://localhost/blank")).expect("a constant URL")
}

/// The Windows spelling of a document URL: `http://banto-doc.localhost/...`
/// for `banto-doc://localhost/...` (same path).
pub(crate) fn http_spelling(url: &Url) -> Url {
    Url::parse(&format!("http://{SCHEME}.localhost{}", url.path())).unwrap_or_else(|_| url.clone())
}

/// `url` as `WebviewWindow::navigate` needs it. The URL a window is BUILT
/// with is rewritten for WebView2 by wry (`banto-doc://localhost/` becomes
/// `http://banto-doc.localhost/`); the one given to `navigate` is handed to
/// the webview as it is, and WebView2 does not know the `banto-doc:` scheme -
/// the navigation would silently go nowhere. So on Windows the rewrite is
/// done here.
fn navigable(url: &Url) -> Url {
    if cfg!(windows) {
        http_spelling(url)
    } else {
        url.clone()
    }
}

/// Whether the document is loaded in a second step, after the viewer's
/// settings are in place. WebView2 applies the PDF toolbar's setting from the
/// next navigation on, and Tauri hands out the webview only once the window
/// exists - so there the window is built hidden on [`blank_url`] and sent to
/// the document afterwards. Elsewhere there is nothing to set up, and the
/// window is built on the document itself.
const LOADS_AFTER_SETUP: bool = cfg!(windows);

/// Applies the setting to the WebView2 of one document window. `Err` = the
/// viewer could not be set up; the caller then does not load the document.
///
/// The three settings, with `allow` false:
/// - `HiddenPdfToolbarItems`: save, save-as and print leave the toolbar (zoom,
///   page, search, rotate stay). WebView2 keeps this one per profile, not per
///   webview, and applies it from the next navigation - which is why it is
///   set again on every open, with the value of now.
/// - `AreBrowserAcceleratorKeysEnabled`: Ctrl+S and Ctrl+P do nothing. This
///   also turns off the browser's other shortcuts (Ctrl+F, F5, Ctrl+R, F12,
///   Ctrl +/-); the toolbar's own search and zoom buttons still work, and so
///   do scrolling and the arrow / page keys.
/// - `AreDefaultContextMenusEnabled`: no right-click menu (it has "print" and
///   "save as").
#[cfg(windows)]
fn apply_viewer_settings(
    webview: &tauri::webview::PlatformWebview,
    allow: bool,
) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Settings3, ICoreWebView2Settings7, COREWEBVIEW2_PDF_TOOLBAR_ITEMS_NONE,
        COREWEBVIEW2_PDF_TOOLBAR_ITEMS_PRINT, COREWEBVIEW2_PDF_TOOLBAR_ITEMS_SAVE,
        COREWEBVIEW2_PDF_TOOLBAR_ITEMS_SAVE_AS,
    };
    use windows_core::Interface;

    let hidden = if allow {
        COREWEBVIEW2_PDF_TOOLBAR_ITEMS_NONE
    } else {
        COREWEBVIEW2_PDF_TOOLBAR_ITEMS_SAVE
            | COREWEBVIEW2_PDF_TOOLBAR_ITEMS_SAVE_AS
            | COREWEBVIEW2_PDF_TOOLBAR_ITEMS_PRINT
    };
    // SAFETY: plain COM calls on live interfaces. `with_webview` runs this on
    // the thread that owns the webview (the event loop), the controller is
    // the one Tauri holds for this window, and every call takes values only.
    unsafe {
        let settings = webview.controller().CoreWebView2()?.Settings()?;
        settings
            .cast::<ICoreWebView2Settings7>()?
            .SetHiddenPdfToolbarItems(hidden)?;
        settings
            .cast::<ICoreWebView2Settings3>()?
            .SetAreBrowserAcceleratorKeysEnabled(allow)?;
        settings.SetAreDefaultContextMenusEnabled(allow)?;
    }
    Ok(())
}

/// Sets the viewer of `window` up for `allow` (save and print shown or
/// hidden) and waits until that is done. `Err` = it could not be done - a
/// WebView2 runtime too old for these settings, or the window went away -
/// and the caller must not load the document into it (hidden is the
/// default, so failing here is failing closed).
#[cfg(windows)]
async fn set_up_viewer<R: Runtime>(window: &WebviewWindow<R>, allow: bool) -> Result<(), String> {
    let (done, applied) = tokio::sync::oneshot::channel();
    window
        .with_webview(move |webview| {
            let _ = done.send(apply_viewer_settings(&webview, allow));
        })
        .map_err(|err| err.to_string())?;
    match applied.await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(err.to_string()),
        // The closure was dropped without running: the window is gone.
        Err(_) => Err("the window closed".to_string()),
    }
}

/// Not Windows: no viewer whose buttons this could hide (macOS and Linux are
/// out of scope for the setting, ADR-0040 decision 9).
#[cfg(not(windows))]
async fn set_up_viewer<R: Runtime>(_window: &WebviewWindow<R>, _allow: bool) -> Result<(), String> {
    Ok(())
}

fn viewer_failure(err: impl std::fmt::Display) -> BantoError {
    BantoError::Other(format!("資料のウィンドウを開けませんでした: {err}"))
}

/// Is `url` on the document scheme? Both spellings: `banto-doc://localhost/`
/// (macOS, Linux) and `http(s)://banto-doc.localhost/` (Windows, Android).
pub(crate) fn is_document_url(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    match url.scheme() {
        s if s == SCHEME => host == "localhost",
        "http" | "https" => host
            .strip_suffix(".localhost")
            .is_some_and(|name| name == SCHEME),
        _ => false,
    }
}

/// Body of the `local_document_open` command.
pub(crate) async fn open<R: Runtime>(
    caller: &WebviewWindow<R>,
    state: &AppState,
    windows: &LocalDocumentWindows,
    relative: String,
) -> Result<LocalDocumentOpenResult, BantoError> {
    // A document window shows a PDF and nothing else; it has no business
    // calling this (nothing there runs script - belt and braces).
    if caller.label().starts_with(WINDOW_LABEL_PREFIX) {
        return Err(BantoError::Forbidden);
    }
    let resolved = match check_open(state, &relative).await? {
        Ok(resolved) => resolved,
        Err(refusal) => return Ok(LocalDocumentOpenResult::refused(refusal)),
    };
    // Read at every open: a change shows from the next document opened.
    let allow_save_and_print = save_and_print_allowed(state).await?;
    let app = caller.app_handle();

    // Already open: bring that window forward instead of a second one. The
    // key is the file `relative` resolves to NOW - after the folder setting
    // changed, the same name is another file and gets its own window (the
    // old window does not show the new file: `respond`).
    if let Some(label) = windows.label_showing(&resolved.path) {
        // A double tap: the first call is still building this window. Let it
        // open - removing its registration would make its requests not-found.
        let building = windows.is_building(&label);
        let existing = app.get_webview_window(&label);
        // A registration still being built is left alone: its viewer is
        // being set up and its first load is about to start.
        if building {
            return Ok(LocalDocumentOpenResult::OPENED);
        }
        if let Some(existing) = existing {
            // Read through the name checked just now: the one registered may
            // be a link that is gone.
            windows.update_relative(&label, &relative);
            // The viewer follows the setting of now, then the document is
            // loaded again: a reload while logged out (or while the share was
            // down) left the refusal text on screen. Only when both went
            // through is the window brought forward; if not, it is closed
            // (never left in front with the previous setting) - fail closed.
            let setup = set_up_viewer(&existing, allow_save_and_print).await;
            let reused = reuse_steps(setup, || match reload_url(&label, &resolved.file_name) {
                Some(url) => existing
                    .navigate(navigable(&url))
                    .map_err(|err| err.to_string()),
                None => Ok(()),
            });
            return match reused {
                Ok(()) => {
                    let _ = existing.unminimize();
                    let _ = existing.set_focus();
                    Ok(LocalDocumentOpenResult::OPENED)
                }
                Err(err) => {
                    let _ = existing.destroy();
                    windows.remove(&label);
                    Err(viewer_failure(err))
                }
            };
        }
        windows.remove(&label);
    }

    // Registered BEFORE the window exists: its first request arrives while
    // `build()` is still running.
    let (label, number) = windows.register(&relative, &resolved.path);
    let url = document_url(number, &resolved.file_name);
    let first_url = if LOADS_AFTER_SETUP {
        blank_url()
    } else {
        url.clone()
    };
    let window = match build_window(caller, &label, &resolved.file_name, first_url) {
        Ok(window) => window,
        Err(err) => {
            windows.remove(&label);
            return Err(viewer_failure(err));
        }
    };
    {
        let app = app.clone();
        let label = label.clone();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                if let Some(windows) = app.try_state::<LocalDocumentWindows>() {
                    windows.remove(&label);
                }
            }
        });
    }
    // Still "building" until the viewer is set up and the document is on its
    // way: a second call for the same file in between leaves this one alone.
    let loaded = load_new_window(&window, allow_save_and_print, url).await;
    windows.mark_ready(&label);
    match loaded {
        Ok(()) => Ok(LocalDocumentOpenResult::OPENED),
        Err(err) => {
            // Never shown with a viewer that was not set up.
            let _ = window.destroy();
            windows.remove(&label);
            Err(viewer_failure(err))
        }
    }
}

/// The steps that make a reused window ready: the viewer's settings, then (only
/// if they went through) the navigation to the document. An `Err` means the
/// window must not be shown: the caller closes it. Where the navigation does
/// not wait on the settings (not Windows) its failure changes nothing the user
/// can act on and is ignored, as before.
pub(crate) fn reuse_steps(
    setup: Result<(), String>,
    navigate: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    setup?;
    match navigate() {
        Err(err) if LOADS_AFTER_SETUP => Err(err),
        _ => Ok(()),
    }
}

/// The second half of opening a new window: the viewer's settings, then (where
/// the window was built hidden on [`blank_url`]) the document and the window.
async fn load_new_window<R: Runtime>(
    window: &WebviewWindow<R>,
    allow_save_and_print: bool,
    url: Url,
) -> Result<(), String> {
    set_up_viewer(window, allow_save_and_print).await?;
    if LOADS_AFTER_SETUP {
        window
            .navigate(navigable(&url))
            .map_err(|err| err.to_string())?;
        window.show().map_err(|err| err.to_string())?;
        let _ = window.set_focus();
    }
    Ok(())
}

fn build_window<R: Runtime>(
    caller: &WebviewWindow<R>,
    label: &str,
    file_name: &str,
    first_url: Url,
) -> tauri::Result<WebviewWindow<R>> {
    WebviewWindowBuilder::new(
        caller.app_handle(),
        label,
        WebviewUrl::CustomProtocol(first_url),
    )
    .title(file_name)
    // Shown once the document is on its way (`load_new_window`).
    .visible(!LOADS_AFTER_SETUP)
    .inner_size(1000.0, 800.0)
    .min_inner_size(480.0, 360.0)
    // Owned by the window that asked: stays above it (a fullscreen /
    // kiosk main window cannot bury the document) and closes with it.
    .parent(caller)?
    // Stays on the document scheme: a link inside the PDF, a redirect or
    // a script-less `location` change goes nowhere.
    .on_navigation(is_document_url)
    .on_new_window(|_, _| NewWindowResponse::Deny)
    .build()
}

fn base_response(status: StatusCode, content_type: &'static str) -> tauri::http::response::Builder {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        // Never let the webview guess a type other than the declared one.
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
}

/// A refusal: plain text (the code), which no webview runs. The `sandbox`
/// CSP is a second line on a response that is already not a document.
fn refusal(status: StatusCode, code: &'static str) -> Response<Vec<u8>> {
    base_response(status, "text/plain; charset=utf-8")
        .header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; sandbox",
        )
        .body(code.as_bytes().to_vec())
        .expect("constant headers")
}

fn status_for(error: LocalDocumentError) -> StatusCode {
    match error {
        LocalDocumentError::InvalidPath => StatusCode::BAD_REQUEST,
        LocalDocumentError::NotPdf => StatusCode::UNSUPPORTED_MEDIA_TYPE,
        LocalDocumentError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        LocalDocumentError::NotConfigured
        | LocalDocumentError::RootUnavailable
        | LocalDocumentError::NotFound
        | LocalDocumentError::OutsideRoot => StatusCode::NOT_FOUND,
    }
}

/// The scheme's only 200: the PDF, declared as one. No CSP here on purpose -
/// a `sandbox` / `object-src` policy on the response stops Chromium's PDF
/// viewer itself; `%PDF-` + `application/pdf` + `nosniff` is what makes the
/// body inert.
fn document_response(document: LocalDocument) -> Response<Vec<u8>> {
    base_response(StatusCode::OK, "application/pdf")
        .header(header::CONTENT_DISPOSITION, "inline")
        .body(document.bytes)
        .expect("constant headers")
}

/// What the scheme answers to one request: `open` is what the asking
/// webview may read (`None` = not a document window). Everything is checked
/// again here - this, not the command, is the gate.
pub(crate) async fn respond(
    state: &AppState,
    method: &Method,
    open: Option<OpenDocument>,
) -> Response<Vec<u8>> {
    if method != Method::GET {
        return refusal(StatusCode::METHOD_NOT_ALLOWED, "method-not-allowed");
    }
    let Some(OpenDocument {
        relative,
        path: opened_path,
    }) = open
    else {
        return refusal(StatusCode::NOT_FOUND, "not-found");
    };
    // The session of NOW: after a logout (or a deleted account) an open
    // document window can no longer load or reload.
    if require_role(state, Role::Viewer, RESOURCE).await.is_err() {
        return refusal(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let Ok(root) = documents_root(state).await else {
        return refusal(StatusCode::SERVICE_UNAVAILABLE, "unavailable");
    };
    let read = blocking(move || {
        read_local_document(root.as_deref(), &relative, DEFAULT_MAX_DOCUMENT_BYTES)
    })
    .await;
    match read {
        // The window was opened for one file. If its name now resolves to
        // another one (the folder setting moved, a link was repointed), this
        // window does not quietly switch documents: the name is opened again
        // from the screen, which makes a window for the new file.
        Ok(document) if document.path != opened_path => refusal(StatusCode::NOT_FOUND, "not-found"),
        Ok(document) => document_response(document),
        Err(error) => refusal(status_for(error), error.code()),
    }
}

/// The handler of the `banto-doc` scheme, registered in `run()`.
pub(crate) fn handle_request<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app: AppHandle<R> = context.app_handle().clone();
    let label = context.webview_label().to_string();
    let method = request.method().clone();
    // The URI's path only says WHETHER this is the window's own URL; which
    // file is read comes from the table (module doc).
    let uri_path = request.uri().path().to_string();
    tauri::async_runtime::spawn(async move {
        let relative = app
            .try_state::<LocalDocumentWindows>()
            .and_then(|windows| windows.document_for_request(&label, &uri_path));
        let response = match app.try_state::<AppState>() {
            Some(state) => respond(&state, &method, relative).await,
            // Before `setup` has finished there is no state and no document.
            None => refusal(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
        };
        responder.respond(response);
    });
}
