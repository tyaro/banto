//! The Tauri half (ADR-0037): the plugin, its commands (`open`, `list`, `close`) and
//! its event handling. Wiring only - every rule (which id is valid, which label is a
//! panel's, where the window goes, what the file holds) is decided by the
//! pure modules, which is where the tests are. CI's headless job does not
//! build this file; `tauri-check.yml` compiles and lints it, and the
//! behaviour is checked on a real desktop (the PR's checklist).

use std::fmt;
use std::sync::{Arc, Mutex};

use tauri::plugin::{Builder as PluginBuilder, TauriPlugin};
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, Listener, Manager, PhysicalPosition, PhysicalSize, RunEvent, Runtime,
    State, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use crate::config::{
    parse_background, validate_fragment, validate_panel_id, PanelConfig, DEFAULT_STORE_FILE,
};
use crate::geometry::{restorable, MonitorRect, PanelGeometry};
use crate::store::GeometryStore;
use crate::title::document_title_script;
use crate::tracked::{Stage, TrackedWindows};
use crate::PANEL_CLOSED_EVENT;

/// The plugin's name: the frontend invokes `plugin:banto-tauri-panel|open`
/// (and `|list`, `|close`) and the capability file allows
/// `banto-tauri-panel:allow-open` (and `allow-list`, `allow-close`). Must equal
/// `links` in Cargo.toml (Tauri derives the ACL's plugin name from it).
pub const PLUGIN_NAME: &str = "banto-tauri-panel";

/// Decides the URL of a panel window: (app, panel id, route). See [`Builder::url`].
type UrlHook<R> =
    Arc<dyn Fn(&AppHandle<R>, &str, &str) -> Result<WebviewUrl, String> + Send + Sync + 'static>;

/// Where a panel window's URL comes from. The main window's label is looked
/// up when the panel opens, so the order of the `Builder` calls does not matter.
enum UrlSource<R: Runtime> {
    /// [`Builder::url`].
    Custom(UrlHook<R>),
    /// [`Builder::url_on_main_origin`].
    MainOrigin,
}

// By hand: the derive would ask `R: Clone`.
impl<R: Runtime> Clone for UrlSource<R> {
    fn clone(&self) -> Self {
        match self {
            Self::Custom(hook) => Self::Custom(hook.clone()),
            Self::MainOrigin => Self::MainOrigin,
        }
    }
}

impl<R: Runtime> fmt::Debug for UrlSource<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Custom(_) => f.write_str("<fn>"),
            Self::MainOrigin => f.write_str("MainOrigin"),
        }
    }
}

/// Runs on a panel window before its first load. See [`Builder::on_window_created`].
type CreatedHook<R> = Arc<dyn Fn(&WebviewWindow<R>) -> Result<(), String> + Send + Sync + 'static>;

struct PanelState<R: Runtime> {
    wait_for_ready: bool,
    config: PanelConfig,
    url: Option<UrlSource<R>>,
    on_created: Option<CreatedHook<R>>,
    /// `None` when the memory is off, or no place to keep it was found.
    store: Mutex<Option<GeometryStore>>,
    /// Windows this plugin built: label -> panel id. Only these are focused,
    /// remembered, announced and closed with the main window; a window of
    /// the app that merely shares the prefix is not ours.
    windows: TrackedWindows,
}

impl<R: Runtime> PanelState<R> {
    fn saved(&self, id: &str) -> Option<PanelGeometry> {
        let guard = self.store.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().and_then(|store| store.get(id))
    }

    fn remember(&self, id: &str, geometry: PanelGeometry) {
        let mut guard = self.store.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(store) = guard.as_mut() {
            store.set(id, geometry);
        }
    }

    /// Best effort: a failed write only loses this session's memory.
    fn persist(&self) {
        let mut guard = self.store.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(store) = guard.as_mut() {
            if let Err(err) = store.save() {
                eprintln!(
                    "banto-tauri-panel: could not save {}: {err}",
                    store.path().display()
                );
            }
        }
    }
}

/// `about:blank`, the page a window sits on while `on_window_created` runs.
fn about_blank() -> WebviewUrl {
    WebviewUrl::External("about:blank".parse().expect("about:blank is a valid URL"))
}

/// The main window's URL with its path set to `/` + `route`, and its query
/// and fragment dropped: the origin the panel windows share with it.
fn main_origin_url<R: Runtime>(
    app: &AppHandle<R>,
    main_label: &str,
    route: &str,
) -> Result<Url, String> {
    let main = app
        .get_webview_window(main_label)
        .ok_or_else(|| format!("main window {main_label} not found"))?;
    let mut url = main
        .url()
        .map_err(|err| format!("main window url unavailable: {err}"))?;
    if url.cannot_be_a_base() {
        return Err(format!("main window url {url} cannot be a base"));
    }
    url.set_path(&format!("/{}", route.trim_start_matches('/')));
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

/// A [`WebviewUrl`] as the plain URL `navigate` takes. An app path (the
/// default route) has no URL of its own before the window exists, so it is
/// taken on the main window's origin.
fn navigable_url<R: Runtime>(
    app: &AppHandle<R>,
    main_label: &str,
    url: &WebviewUrl,
) -> Result<Url, String> {
    match url {
        WebviewUrl::External(url) | WebviewUrl::CustomProtocol(url) => Ok(url.clone()),
        WebviewUrl::App(path) => {
            main_origin_url(app, main_label, &path.to_string_lossy().replace('\\', "/"))
        }
        _ => Err("unsupported WebviewUrl".to_string()),
    }
}

/// `url` with its fragment set to `fragment` (already validated: it needs no
/// escaping and cannot be anything but a fragment). An app path gets it
/// appended - Tauri joins the path onto the app's URL, which reads the `#`.
fn with_fragment(url: WebviewUrl, fragment: &str) -> WebviewUrl {
    match url {
        WebviewUrl::External(mut url) => {
            url.set_fragment(Some(fragment));
            WebviewUrl::External(url)
        }
        WebviewUrl::CustomProtocol(mut url) => {
            url.set_fragment(Some(fragment));
            WebviewUrl::CustomProtocol(url)
        }
        WebviewUrl::App(path) => {
            let path = path.to_string_lossy().replace('\\', "/");
            let path = path.split('#').next().unwrap_or_default();
            WebviewUrl::App(format!("{path}#{fragment}").into())
        }
        other => other,
    }
}

/// Opens panel `id` in its own window, or brings the window to the front if
/// it is already open. `async` on purpose: creating a window from a
/// synchronous command deadlocks on Windows.
///
/// Not a mutating operation in the sense of conventions §1 (no data is
/// written, nothing is audited): it is desktop integration, with no REST
/// twin - the same class as the template's former `panel_open`.
///
/// `background` (`"#rrggbb"`, optional) is the window's background colour
/// while its page is still loading; without it the configured default
/// ([`PanelConfig::background`]) is used, and without that the webview's own.
/// A malformed value is an error, like a bad id. It only applies to a window
/// that is built here: one already open keeps its colour. Always opaque -
/// WebView2 only knows an alpha of 0 or 255 (Issue #1015).
///
/// `fragment` (optional, [`validate_fragment`]) is put on the URL a window
/// is built with, replacing a fragment that URL had (Issue #1128: the one
/// thing the frontend can hand a window per opening - `@banto/admin-core`
/// passes the ticket of the login session). A malformed value is an error.
/// Like `background` it only applies to a window that is built here.
#[tauri::command]
async fn open<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, PanelState<R>>,
    id: String,
    title: String,
    background: Option<String>,
    fragment: Option<String>,
) -> Result<(), String> {
    validate_panel_id(&id).map_err(|err| err.to_string())?;
    if let Some(fragment) = fragment.as_deref() {
        validate_fragment(fragment).map_err(|err| err.to_string())?;
    }
    let background = match background.as_deref().or(state.config.background.as_deref()) {
        Some(value) => Some(parse_background(value).map_err(|err| err.to_string())?),
        None => None,
    };
    let config = &state.config;
    let label = config.label_for(&id);

    if let Some(window) = app.get_webview_window(&label) {
        match state.windows.stage_of(&label) {
            // A window of the app's own with this label: not ours to focus.
            None => return Err(format!("window label {label} is already in use")),
            // Another `open` of this panel is between the build and the end
            // of its hook and navigation. That one may still fail and destroy
            // the window without a `panel-closed`, so this call must not
            // answer `Ok` for it - and it does not wait either.
            Some(Stage::Preparing) => return Err(format!("panel {id} is still opening")),
            Some(Stage::Ready) => {}
        }
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }

    let restore = if config.remember_geometry {
        let monitors: Vec<MonitorRect> = app
            .available_monitors()
            .map(|monitors| {
                monitors
                    .iter()
                    .map(|m| MonitorRect {
                        x: m.position().x,
                        y: m.position().y,
                        width: m.size().width,
                        height: m.size().height,
                    })
                    .collect()
            })
            .unwrap_or_default();
        restorable(state.saved(&id), &monitors)
    } else {
        None
    };

    // The document is named after the panel before the page's own scripts
    // run (Issue #1024; the script and its reason are in `title.rs`). An
    // initialization script needs no permission of its own.
    let title_script = document_title_script(&title);
    let route = config.route_for(&id);
    let url = match &state.url {
        Some(UrlSource::Custom(hook)) => hook(&app, &id, &route)?,
        Some(UrlSource::MainOrigin) => {
            main_origin_url(&app, &config.main_label, &route).map(WebviewUrl::External)?
        }
        None => WebviewUrl::App(route.clone().into()),
    };
    // With an `on_window_created` hook the window is built on `about:blank`
    // and sent to its real URL once the hook has run (the hook's work is in
    // place before the first load). Without one, the URL is used directly,
    // as before.
    let hooked = state.on_created.is_some();
    let (initial_url, target) = if hooked {
        let mut target = navigable_url(&app, &config.main_label, &url)?;
        if let Some(fragment) = fragment.as_deref() {
            target.set_fragment(Some(fragment));
        }
        (about_blank(), Some(target))
    } else {
        let url = match fragment.as_deref() {
            Some(fragment) => with_fragment(url, fragment),
            None => url,
        };
        (url, None)
    };
    let window = {
        let mut builder = WebviewWindowBuilder::new(&app, &label, initial_url)
            .title(title)
            .initialization_script(title_script)
            .inner_size(config.default_size.0, config.default_size.1)
            .min_inner_size(config.min_size.0, config.min_size.1);
        if let Some((r, g, b)) = background {
            builder = builder.background_color(Color(r, g, b, 255));
        }
        if state.wait_for_ready {
            builder = builder.focused(false);
        }
        if restore.is_some() || state.wait_for_ready {
            // Built hidden, moved, then shown: the window never flashes at the
            // default place first. Position before size, so the size is applied
            // on the monitor (and scale factor) the window ends up on.
            builder = builder.visible(false);
        }
        builder.build().map_err(|err| err.to_string())?
    };
    // Tracked before the hook and the navigation (Issue #1122): from here on
    // a `Destroyed` of this window - the app may destroy it as soon as it has
    // the handle, e.g. when its first load is refused - finds the id, takes
    // it out of `list` and sends `panel-closed`. Tracked after them, such a
    // `Destroyed` could be handled first and the id would stay in `list` for
    // a window that is gone. Tracked as "preparing": until the hook and the
    // navigation are through, a second `open` of this panel is refused
    // instead of being handed a window that may still be destroyed below.
    //
    // The tracking has a generation, and what follows names it: while the
    // hook runs the app may destroy this window (`Destroyed` untracks it) and
    // open the panel again, and then the label is tracked for that new
    // window - which this call must neither untrack nor mark ready.
    //
    // `Destroyed` itself knows the label alone and untracks whatever is
    // there. That is always the destroyed window's own tracking: Tauri frees
    // a label inside the very main-thread callback that then hands
    // `Destroyed` to this plugin, and a new window is created by a later
    // message to that thread, so the next `track_preparing` of the label
    // (after its `build` has returned) comes after the old `Destroyed` is
    // through.
    let generation = state.windows.track_preparing(&label, &id);
    let ready = state.wait_for_ready.then(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        let listener = window.once("banto://panel-ready", move |_| {
            let _ = tx.send(());
        });
        (listener, rx)
    });
    if let (Some(hook), Some(target)) = (&state.on_created, target) {
        let prepared =
            hook(&window).and_then(|()| window.navigate(target).map_err(|e| e.to_string()));
        if let Err(err) = prepared {
            // Untracked before it is destroyed: the panel counts as never
            // opened, so `Destroyed` finds no id and sends no `panel-closed`.
            // Only this call's own tracking: if the window was destroyed
            // during the hook and the panel opened again, the label is
            // tracked for the new window (and `destroy` below, which goes by
            // the window and not by the label, finds nothing left to do).
            state.windows.untrack_if(&label, generation);
            if let Some((listener, _)) = ready {
                window.unlisten(listener);
            }
            let _ = window.destroy();
            return Err(err);
        }
    }
    // Nothing can fail from here on: the window is the panel's, and a later
    // `open` of it shows this window. (`false` - the app destroyed the window
    // meanwhile - needs nothing: `Destroyed` has announced it, and a window
    // opened since under the same label is marked by its own `open`.)
    if let Some(geometry) = restore {
        let _ = window.set_position(PhysicalPosition::new(geometry.x, geometry.y));
        let _ = window.set_size(PhysicalSize::new(geometry.width, geometry.height));
    }
    // A hidden window can miss the event or fail to start. Never leave it
    // unreachable, and never block the UI or the async executor waiting for IPC.
    if let Some((listener, rx)) = ready {
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
        })
        .await;
        window.unlisten(listener);
    }
    if state.windows.mark_ready(&label, generation) && (restore.is_some() || state.wait_for_ready) {
        let _ = window.show();
        let _ = window.set_focus();
    }
    Ok(())
}

/// The ids of the panels whose window is open right now - the windows this
/// plugin built and has not yet seen destroyed. The frontend asks when the
/// main window starts (or is reloaded) to tell a panel that is still out in
/// its window from one whose window went away with the last run
/// (`@banto/admin-core`'s `createPanelPopOut`, Issue #1013).
///
/// Read-only, like `open` outside conventions §1: no data is written, there
/// is no REST twin.
#[tauri::command]
fn list<R: Runtime>(_app: AppHandle<R>, state: State<'_, PanelState<R>>) -> Vec<String> {
    state.windows.ids()
}

/// Closes the window of panel `id`, if this plugin has one open. Answers
/// `true` when a window was closed and `false` when there was none (never
/// opened, or already gone) - an unknown id is not an error, the caller only
/// wants the window not to be there. Only windows this plugin built are
/// closed; an app window that merely has the label is left alone (`false`).
///
/// For the frontend that puts the panel back into the dock by itself (a
/// layout reset: `@banto/admin-core`'s `createPanelPopOut(...).closeWindows`,
/// Issue #1021). The window goes the usual way from there: its geometry is
/// kept and the main window still gets `banto://panel-closed` - `true` tells
/// the caller that this notice is on its way, so it can tell it from one of a
/// window the user closed.
///
/// `destroy`, not `close`: nothing in a panel can veto it (the same as when
/// the main window closes). `async` like `open`: window work from a
/// synchronous command can deadlock on Windows.
///
/// Like `open` outside conventions §1: no data is written, there is no REST
/// twin.
#[tauri::command]
async fn close<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, PanelState<R>>,
    id: String,
) -> Result<bool, String> {
    validate_panel_id(&id).map_err(|err| err.to_string())?;
    let label = state.config.label_for(&id);
    if !state.windows.is_tracked(&label) {
        return Ok(false);
    }
    let Some(window) = app.get_webview_window(&label) else {
        return Ok(false);
    };
    window.destroy().map_err(|err| err.to_string())?;
    Ok(true)
}

/// Takes the window's current place into the memory. Skipped while the
/// window is hidden (the restore above is still moving it), minimised,
/// maximised or fullscreen - none of those is a place to reopen at.
fn record<R: Runtime>(app: &AppHandle<R>, state: &PanelState<R>, label: &str, id: &str) {
    if !state.config.remember_geometry {
        return;
    }
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    if !window.is_visible().unwrap_or(true)
        || window.is_minimized().unwrap_or(false)
        || window.is_maximized().unwrap_or(false)
        || window.is_fullscreen().unwrap_or(false)
    {
        return;
    }
    let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) else {
        return;
    };
    state.remember(
        id,
        PanelGeometry {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
        },
    );
}

fn on_window_event<R: Runtime>(app: &AppHandle<R>, label: &str, event: &WindowEvent) {
    let Some(state) = app.try_state::<PanelState<R>>() else {
        return;
    };
    let config = &state.config;

    // Only windows this plugin built (`validate` keeps the main label out
    // of that set).
    if let Some(id) = state.windows.id_of(label) {
        match event {
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => record(app, &state, label, &id),
            WindowEvent::Destroyed => {
                // The id is taken out in one step: an `open` that failed may
                // have untracked the window since the look-up above, and
                // then there is nothing to announce (Issue #1122).
                if let Some(id) = state.windows.untrack(label) {
                    state.persist();
                    // Best effort: the main window may already be gone (the
                    // app is closing) - then nobody needs the notice.
                    let _ = app.emit_to(config.main_label.as_str(), PANEL_CLOSED_EVENT, id);
                }
            }
            _ => {}
        }
        return;
    }

    if label == config.main_label
        && config.close_with_main
        && matches!(event, WindowEvent::Destroyed)
    {
        // Written here as well: the app may exit before the panels'
        // own `Destroyed` events are delivered.
        state.persist();
        for other in state.windows.labels() {
            if let Some(window) = app.get_webview_window(&other) {
                // `destroy`, not `close`: nothing in a panel can veto it.
                let _ = window.destroy();
            }
        }
    }
}

/// Configures the plugin. Every setter has the template's behaviour as its
/// default ([`PanelConfig::default`]).
///
/// `R` is the runtime the hooks ([`Builder::url`], [`Builder::on_window_created`])
/// work with. `Builder::new()...build()` handed to `.plugin(...)` infers it;
/// name the type as `Builder<tauri::Wry>` where it is written out.
pub struct Builder<R: Runtime> {
    wait_for_ready: bool,
    config: PanelConfig,
    url: Option<UrlSource<R>>,
    on_created: Option<CreatedHook<R>>,
}

// By hand: the derives would ask `R: Default` / `R: Clone` / `R: Debug`.
impl<R: Runtime> Default for Builder<R> {
    fn default() -> Self {
        Self {
            wait_for_ready: false,
            config: PanelConfig::default(),
            url: None,
            on_created: None,
        }
    }
}

impl<R: Runtime> Clone for Builder<R> {
    fn clone(&self) -> Self {
        Self {
            wait_for_ready: self.wait_for_ready,
            config: self.config.clone(),
            url: self.url.clone(),
            on_created: self.on_created.clone(),
        }
    }
}

impl<R: Runtime> fmt::Debug for Builder<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hook = |set: bool| if set { "<fn>" } else { "None" };
        f.debug_struct("Builder")
            .field("wait_for_ready", &self.wait_for_ready)
            .field("config", &self.config)
            .field("url", &self.url)
            .field(
                "on_created",
                &format_args!("{}", hook(self.on_created.is_some())),
            )
            .finish()
    }
}

impl<R: Runtime> Builder<R> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Decides the URL a panel window loads. `f` gets the app, the panel id
    /// (already checked) and the route ([`PanelConfig::route_for`], no
    /// leading `/`), and answers the [`WebviewUrl`]; an `Err` is returned
    /// from `open` and no window is built. Without it the window loads
    /// `WebviewUrl::App(route)`, as before. The last of `url` and
    /// [`Builder::url_on_main_origin`] wins.
    pub fn url<F>(mut self, f: F) -> Self
    where
        F: Fn(&AppHandle<R>, &str, &str) -> Result<WebviewUrl, String> + Send + Sync + 'static,
    {
        self.url = Some(UrlSource::Custom(Arc::new(f)));
        self
    }

    /// The usual [`Builder::url`] for a shell whose main window was sent to a
    /// URL at run time (no `frontendDist` of its own): the main window's
    /// current URL, its path set to `/` + the route, its query and fragment
    /// dropped. An `Err` when the main window is missing, has no URL, or the
    /// URL cannot be a base. The main window's label is the one set when the
    /// panel opens ([`PanelConfig::main_label`]), not when this is called, so
    /// the order of the `Builder` calls does not matter.
    pub fn url_on_main_origin(mut self) -> Self {
        self.url = Some(UrlSource::MainOrigin);
        self
    }

    /// Runs `f` on a panel window after it is built and before it loads its
    /// page. Only when this is set, the window is built on `about:blank`,
    /// `f` runs, and on `Ok` the window navigates to its real URL; on `Err`
    /// (from `f` or the navigation) the window is destroyed and `open`
    /// returns the error - no `panel-closed` notice, the panel never opened.
    /// Unset, the window is built on its URL directly.
    ///
    /// The window is tracked before `f` runs (Issue #1122), and `open`
    /// answers `Ok` once the navigation has started - it does not wait for
    /// the load. An app that finds the first load refused or failed later
    /// (a navigation filter, a certificate pin) can `destroy` the window it
    /// got in `f`, at any time: the panel then leaves `list` and the main
    /// window gets `panel-closed`, like any closed panel. Only if the app
    /// destroys the window while `f` or the navigation is failing anyway
    /// can `open` answer `Err` with the notice already sent.
    ///
    /// Until `f` and the navigation are through, the window is only being
    /// prepared: a second `open` of the same panel in that time answers
    /// `Err` (`panel <id> is still opening`) instead of showing a window
    /// that may still be destroyed. `list` has the panel from the build on.
    ///
    /// Work `f` hands to the main thread (`with_webview`) is queued in order
    /// and so runs before the navigation: a handler registered there (e.g.
    /// WebView2's `ServerCertificateErrorDetected`) is in place for the first
    /// load. With an app-path URL (the default route) the navigation target is
    /// taken on the main window's origin.
    pub fn on_window_created<F>(mut self, f: F) -> Self
    where
        F: Fn(&WebviewWindow<R>) -> Result<(), String> + Send + Sync + 'static,
    {
        self.on_created = Some(Arc::new(f));
        self
    }

    /// Starts from a whole [`PanelConfig`].
    pub fn config(mut self, config: PanelConfig) -> Self {
        self.config = config;
        self
    }

    /// Route of a panel window, `{id}` replaced by the panel id (default
    /// `panel/{id}`).
    pub fn route(mut self, route: impl Into<String>) -> Self {
        self.config.route = route.into();
        self
    }

    /// Label of the main window (default `main`).
    pub fn main_label(mut self, label: impl Into<String>) -> Self {
        self.config.main_label = label.into();
        self
    }

    /// Prefix of the panel windows' labels (default `panel-`).
    pub fn label_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.config.label_prefix = prefix.into();
        self
    }

    /// Default inner size in logical pixels (default 560x420).
    pub fn default_size(mut self, width: f64, height: f64) -> Self {
        self.config.default_size = (width, height);
        self
    }

    /// Minimum inner size in logical pixels (default 320x240).
    pub fn min_size(mut self, width: f64, height: f64) -> Self {
        self.config.min_size = (width, height);
        self
    }

    /// Remember position and size per panel id (default on).
    pub fn remember_geometry(mut self, on: bool) -> Self {
        self.config.remember_geometry = on;
        self
    }

    /// Close the panel windows with the main window (default on).
    pub fn close_with_main(mut self, on: bool) -> Self {
        self.config.close_with_main = on;
        self
    }

    /// Where the geometry memory is kept (default: `panel-windows.json` in
    /// the app's data dir).
    pub fn store_path(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.config.store_path = Some(path.into());
        self
    }

    /// Default background colour (`"#rrggbb"`) of a panel window until its
    /// page is drawn, for an `open` call that passes none. A bad value makes
    /// the plugin's `setup` fail ([`PanelConfig::validate`]).
    pub fn background(mut self, color: impl Into<String>) -> Self {
        self.config.background = Some(color.into());
        self
    }

    /// Keep a new panel hidden until its webview window receives
    /// `banto://panel-ready` or two seconds elapse. Off by default.
    pub fn wait_for_ready(mut self, on: bool) -> Self {
        self.wait_for_ready = on;
        self
    }

    pub fn build(self) -> TauriPlugin<R> {
        let Self {
            wait_for_ready,
            config,
            url,
            on_created,
        } = self;
        PluginBuilder::new(PLUGIN_NAME)
            .invoke_handler(tauri::generate_handler![open, list, close])
            .setup(move |app, _api| {
                // A bad configuration stops the app at start-up with the
                // reason (an `Err`, not a panic).
                config.validate()?;
                let store = if config.remember_geometry {
                    config
                        .store_path
                        .clone()
                        .or_else(|| {
                            app.path()
                                .app_data_dir()
                                .ok()
                                .map(|dir| dir.join(DEFAULT_STORE_FILE))
                        })
                        .map(GeometryStore::load)
                } else {
                    None
                };
                app.manage(PanelState::<R> {
                    wait_for_ready,
                    config,
                    url,
                    on_created,
                    store: Mutex::new(store),
                    windows: TrackedWindows::default(),
                });
                Ok(())
            })
            .on_event(|app, event| {
                if let RunEvent::WindowEvent { label, event, .. } = event {
                    on_window_event(app, label, event);
                }
            })
            .build()
    }
}

/// The plugin with the default settings.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::<R>::new().build()
}
