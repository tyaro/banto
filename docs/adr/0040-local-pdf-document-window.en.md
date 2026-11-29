# ADR-0040: A local PDF is opened in a window of the app, inside the documents folder only

> 日本語: [0040-local-pdf-document-window.md](0040-local-pdf-document-window.md)

- Status: Accepted
- Date: 2026-11-29
- Related: Issue #1071 (second half; the first half is [ADR-0039](0039-external-url-opener.en.md)) /
  [conventions.md](../conventions.en.md) §1, §3, §5, §6, §10, §13 / [ADR-0037](0037-tauri-panel-plugin.en.md) /
  [recipe](../recipes/open-local-pdf.md) (Japanese)

## Context

Business screens of the desktop app (Tauri) need to **open a local PDF from the app** - a countermeasure sheet, a
procedure (the downstream equipment-monitoring screen opens and closes them on a touch panel). The template has no
way to show a local file. If each downstream app adds one, each also has to build **the limit on what may be
opened** (no arbitrary path, no leaving through `..` or a symbolic link). Conventions §6 says "no user input in a
file path"; this is the one entry where a path does come from a caller, so the boundary is put in one place and
pinned by tests.

[ADR-0039](0039-external-url-opener.en.md) decided "`file:` is always refused; local files get a separate entry
and a separate way of limiting the range". This ADR is that entry.

## Decision

### 1. A window of the app shows it: a custom URI scheme `banto-doc` answers the PDF, the webview's built-in viewer draws it

- The screen calls the `local_document_open` command with a relative path. The command authorizes the session and,
  when the checks pass, creates a window labelled `doc-<n>`. Its top-level URL is
  `banto-doc://localhost/<n>/<file name>` (WebView2 on Windows maps it to `http://banto-doc.localhost/...`).
- The scheme's handler (`register_asynchronous_uri_scheme_protocol`) answers the bytes as
  `Content-Type: application/pdf`, and WebView2's built-in PDF viewer shows them. **It closes with the window's own
  close button** (an OS control, so it works by touch).
- The window is owned by the window that asked. It cannot be buried behind a fullscreen / kiosk main window and it
  closes with the main window. Opening the same document again brings the open window forward (and loads its document again) instead of making a
  second one. "The same" is compared by **the canonical file it resolved to**, not by the relative text (the same
  name after the folder setting changed is another document and gets a new window). A window shows the file it was
  opened for only: a reload after its name resolves elsewhere answers `not-found` instead of switching files.
- No new crate (Tauri's own features and `std`; for the save / print setting of decision 9, `webview2-com` and
  `windows-core`, both already in the build, become direct Windows-only dependencies). **The app's CSP (`tauri.conf.json`, `security_headers.rs`)
  does not change**: the PDF is the top-level document of another window; the main screen neither frames nor
  fetches this scheme.

### 2. The URL carries no path: the scheme answers "a window the command opened" with "that window's document" only

The first plan was "resolve the URL's path under the documents folder on every request". After looking into it,
the shape became:

- The command records label -> relative path in a table on the Rust side (`LocalDocumentWindows`).
- The handler looks the table up by **the label of the webview that asked** (`UriSchemeContext::webview_label`)
  and reads that window's relative path only. **No file path is made from the request's URL.** The URL is
  `/<n>/<file name>`: `<n>` is only compared with that window's number (so the `/favicon.ico` request the webview
  sends from the same window is not answered with the PDF again), and `<file name>` is decoration for the viewer's
  title and its "save as" name - it is not read.
- So URL decoding (`%2e%2e`, `%5c`) has no road to a path. Whatever the main window or a panel window asks of this
  scheme is a 404. A document window cannot ask for another document. There is no road from the scheme to a file
  that skips the command's authorization (`require_role`).

### 3. Two checks; the one that counts is in Rust, on every request

**Rust (the gate)**: `banto-core`'s `local_document` (pure functions that know nothing of Tauri; run by
`cargo test -p banto-core`, also in the CI jobs that do not compile `src-tauri`). On every request the handler
redoes the session, the folder setting and all four steps below. The check at command time exists only to give
the screen a reason.

1. **The text** (before a file is touched): not empty, at most 1024 bytes, no control character (NUL included), no
   `:` (a drive, drive-relative `C:a.pdf`, an NTFS stream), no `* ? " < > |`, not starting with `/` or `\`
   (absolute, UNC, `\\?\`). The separators are **both `/` and `\` on every OS**. A segment is not empty, not `.` /
   `..`, does not end in `.` or a space (Windows drops those, so `.. ` would become `..`), and is not a Windows
   device name (`NUL.pdf`). The last segment ends in `.pdf` (ASCII case-insensitive). **Nothing is
   percent-decoded.**
2. **The folder**: the setting is an absolute path that `canonicalize`s to a directory.
3. **The file**: the checked segments are pushed onto the canonical folder one by one and the result is
   `canonicalize`d (the OS resolves symbolic links, junctions and case). It must be under the canonical folder,
   compared **by path components** (`Path::starts_with`, not a text prefix - a sibling `docs2` is outside `docs`).
   The real name after links must still end in `.pdf`.
4. **The content**: a regular file, at most 256 MiB, starting with `%PDF-` (magic bytes, the same idea as
   attachments in conventions §6).

**Frontend (the early answer)**: `@banto/admin-core`'s `checkLocalDocumentPath` holds the same rule as step 1 and
answers a reason without calling the command. The two rules are kept together by one fixture
(`crates/banto-core/testdata/local-document-paths.json`) that both test suites read. Calling the command directly,
past the frontend check, gains nothing.

A link that points outside the folder is reported as `not-found`, the same as a missing file (telling them apart
would say whether a file exists outside the folder).

### 4. The scheme never answers with something a webview runs (giving the window no capability is not enough)

The document windows' label `doc-*` is in no capability (`capabilities/default.json` lists `main` and `panel-*`).
That refuses plugin commands (panel windows, the opener, `core:*`).

**It does not protect the app's own commands.** Tauri 2 treats a page on a registered custom scheme as "local",
like the app's own origin, and app commands (those of `invoke_handler`) are not gated by capabilities unless the
app builds an ACL manifest for them (checked in `tauri` 2.12's `webview/mod.rs`). So a script running on this
origin could call commands with the logged-in session's rights. The boundary is therefore: **no response on this
origin runs script.**

- The only 200 is `Content-Type: application/pdf`, `X-Content-Type-Options: nosniff`,
  `Content-Disposition: inline`, with a body that starts with `%PDF-`.
- Every refusal is `text/plain` (the reason code only) with `Content-Security-Policy: default-src 'none'; sandbox`.
- A document window does not navigate off this scheme (`on_navigation`) and opens no new window (`on_new_window`
  answers `Deny`). A link inside a PDF does nothing.
- The command refuses a call that comes from a document window (belt and braces).
- The PDF response has no CSP (`sandbox` / `object-src` stops Chromium's PDF viewer itself).

### 5. The documents folder is the setting `documents.dir`; not set = the feature is off

- An absolute path under the key `documents.dir` of the `settings` table (the key rule of conventions §6). Absent
  or blank = off, answered as `not-configured`. A folder that is missing, not a directory or an unreachable share
  is `root-unavailable`.
- It is written by an admin on the desktop only (`settings_set`, or `documents_dir_set` of the settings screen;
  both are audited by key only - the path is not in the audit row). **No REST route writes `settings`**, so a LAN client cannot move the folder.
- It is read on every request: a change takes effect on the next request, without a restart.
- The settings screen (Settings > Data > "Documents folder") is shown to an admin on the desktop only. Before it
  saves, `banto_core::local_document::check_document_root` checks that the path is absolute and an existing folder;
  otherwise nothing is saved and the reason is returned (blank = off). A folder-picker dialog would be a new
  dependency (`tauri-plugin-dialog`), so the path is typed by hand. The check is guidance for the admin; the
  protection stays the check on every request (a value written straight with `settings_set` is checked again when a
  document is opened).

### 6. Authorization and audit

- `local_document_open` is open to every role (`require_role(Viewer)`; no session = `Unauthorized`). It is a
  read, so it is not audited (conventions §1). Desktop only, no REST twin (classified desktop-only for rule 8 of
  `verify:architecture`).
- The handler also checks **the session of now** on every request. After a logout or a deleted account, loading
  or reloading a window that is still open answers 401 (what is already on screen stays until the window is
  closed).

### 7. The frontend entry is `@banto/admin-core`'s `openLocalDocument`; `unavailable` in a browser

`packages/admin-core/src/localDocument.ts`: `checkLocalDocumentPath` (the check alone) and `openLocalDocument`
(check, then open). Same style as [ADR-0039](0039-external-url-opener.en.md): **nothing throws** -
`{ ok: true, path }` or `{ ok: false, reason }`; `isTauri` / `invoke` are injected (conventions §5); the text is
the app's (§13). The template's `src/lib/banto/openLocalDocument.ts` wires it. It stays a separate entry from
`openExternalUrl` (which always refuses `file:`).

In a browser (LAN serving, the demo) the answer is `unavailable`. **Serving the server's local files to LAN
viewers is outside this PR** (a different boundary: a REST route, authorization, audit, streaming, CSP - a
separate decision if it is ever needed).

### 8. TOCTOU and what is not closed

- Between step 3's `canonicalize` and the read, **someone who can write inside the documents folder** can swap a
  path component for a link and reach outside the folder. `std` has no "open this path following no links";
  closing it takes per-OS handle APIs (`windows-sys` / `libc`, `unsafe`). Not added now. Even with the swap, step
  4's `%PDF-` check runs on **the bytes actually read**, so the most it shows is "another PDF the same OS user can
  read". The size is read from the open handle and the read is cut at the limit.
- A hard link inside the folder cannot be told from a file outside it. Making one needs write access to the folder.
- So the premise is: **whoever can write to the documents folder decides which PDFs the app's users see.** Write
  access to the folder is limited by operation (the recipe says so). Reconsider when someone asks to use a
  user-writable folder as the documents folder.
- **Approved by the owner (2026-11-29)**: this premise (write access to the folder is limited by operation) is
  accepted. The per-OS APIs that would close the TOCTOU gap are not added. The reconsideration signal stays as above.

### 9. The viewer's save and print are hidden by default; the setting `documents.allow_save_and_print` shows them (revision of 2026-11-29)

The owner's decision (2026-11-29): a document window's save and print are **hidden by default**, and a setting
switches them on. Windows (WebView2) only; on macOS and Linux nothing is done (the setting is not even read).

- **The setting**: the `settings` key `documents.allow_save_and_print` (the key rule of conventions §6). Only the
  value `true` shows them. Absent, blank, `false` and any other value hide them (an unreadable value never loosens
  the default). Written with the same `settings_set` as `documents.dir` (admin only, desktop only).
- **Hiding sets three things on the document window's WebView2** (from the controller `with_webview` hands out):
  1. `ICoreWebView2Settings7::put_HiddenPdfToolbarItems` with `SAVE | SAVE_AS | PRINT`. The save, save-as and print
     buttons leave the toolbar. Zoom, page, rotate, search and full screen stay.
  2. `ICoreWebView2Settings3::put_AreBrowserAcceleratorKeysEnabled(false)`. Ctrl+S and Ctrl+P (and Ctrl+Shift+P) do
     nothing. The browser's other shortcuts go with them (Ctrl+F, F5, Ctrl+R, F12, Ctrl with `+`/`-`). Search and
     zoom remain as toolbar buttons; scrolling, the arrow keys and PageUp / PageDown still work.
  3. `ICoreWebView2Settings::put_AreDefaultContextMenusEnabled(false)`. No right-click menu (it has "Print" and
     "Save as").

  Showing (`true`) puts all three back to their defaults (`NONE`, `true`, `true`).

- **Only the document window gets them.** The keys and the right-click menu of the main window and of panel
  windows do not change.
- **They are set before the document loads.** The toolbar setting applies "from the next navigation", and Tauri
  hands out the WebView2 only once the window exists. So on Windows the window is built **hidden**, on a URL the
  scheme refuses - `banto-doc://localhost/blank` (a 404 `text/plain`; the folder is not read) - then the settings
  are applied, then it is sent to the document and shown. The document never appears with the default toolbar,
  not even for a moment, and the file is not read twice. Elsewhere the window is built on the document's URL as
  before.
- **If the settings cannot be applied, the document is not opened** (a WebView2 runtime too old to have
  `ICoreWebView2Settings7`, for one). The window is destroyed and the command answers an error (`open-failed` in
  the frontend). The default is "hidden", so a failure fails closed.
- **A window brought forward is held to the same rule.** The settings are applied first, then the document is loaded again, and only when both went through is the window unminimized and focused. If either fails (on Windows), the window is destroyed and its registration removed, and the command answers the same error; a window with the previous setting is never left in front.
- **The setting is read each time a document is opened** (a new window, or an open window brought forward and
  loaded again). A change shows from the next document opened. An open window keeps the keys and the right-click
  menu it was opened with until that document is opened again. The toolbar buttons alone are passed by WebView2
  to the other webviews of the same profile "from their next load" (see "Checked" below), so a window reloaded
  after another document was opened shows the buttons of the new setting.
- **This is not a guarantee that no copy is made.** The screen can be photographed, and the file itself is in the
  documents folder (whoever can read the folder can copy it). It is a default that keeps a document that may be
  viewed from being saved or printed by accident.
- **Dependencies** (an exception on the "add" side of conventions §3, the 9th): `webview2-com` 0.39 and
  `windows-core` 0.62 become direct, Windows-only (`cfg(windows)`) dependencies of
  `apps/admin-template/src-tauri`. The controller Tauri's `with_webview` hands out is a `webview2-com` type, and
  `ICoreWebView2Settings3` / `7` are reached with `windows_core::Interface::cast`. Both are pinned to the versions
  tauri and wry already pull in (0.39.1 / 0.62.2), so **`Cargo.lock` gains no crate** (still 558; two dependency
  edges from `admin-template` are added). The `windows` crate is not added (`windows-core` is enough). The `unsafe`
  is one block of COM calls (`apply_viewer_settings` in `local_documents.rs`).
- Capabilities and the CSP do not change.

## Alternatives considered

- **A (chosen)**: a window of the app + a custom scheme + the built-in PDF viewer. It stays inside the app, closes
  by touch, adds no dependency, and keeps the range check in one place of our own. Drawbacks: nothing is shown
  where the webview has no PDF viewer (WebKitGTK on Linux), and the scheme's origin counts as local, which has to
  be guarded by the kinds of responses (decision §4).
- **B (rejected)**: the OS's default application (`open_path` of the already-present `tauri-plugin-opener`). The
  capability's path scope is a static glob that does not fit a folder decided by a setting, so it ends up as our
  own command doing the same checks and then opening from Rust. On top of that: it leaves the app (out of kiosk /
  fullscreen), operating and closing it by touch depends on the external application, and the default application
  need not be a PDF viewer (a swap between the check and the launch can hand the OS something that is not a PDF,
  whereas A checks the bytes it read and draws them itself).
- **Reusing `banto-tauri-panel`'s pop-out windows (rejected)**: a panel window draws a route of the app
  (`panel/{id}`) and has the default capability (IPC). Showing a PDF there means framing it (`<iframe>` /
  `<embed>`), which adds `frame-src` / `object-src` to the CSP (the desktop and LAN definitions must match except
  connect-src, so the LAN response loosens too) and puts a page with IPC and the PDF in one window. The panel's
  features (remembered geometry, the "closed" notice) are not needed for a document.
- **Path in the URL, resolved per request (the first plan, rejected)**: decision §2. It adds the decoding attack
  surface and leaves a road to other PDFs of the folder that skips authorization.
- **Tauri's asset protocol (`convertFileSrc`) (rejected)**: its scope is a static glob in the config; a folder
  decided at run time means widening it with `allow_directory`, with no extension / content check and no session
  check per request. The CSP would also need `asset:`.
- **A fixed folder (`<data folder>/documents`) (rejected)**: simple and needs no setting, but documents usually
  live on a share or another drive, and the issue asks for "the folder decided in the settings".
- **The folder from an environment variable (rejected)**: users start the desktop app from its icon; environment
  variables do not fit (`banto-serve`'s `BANTO_*` are for headless use).
- **Bundling PDF.js and drawing it ourselves (rejected)**: the same look in every webview, but a large dependency
  (conventions §3) and a page where script and the PDF live together.
- **Throwing (rejected)**: for the same reason as ADR-0039.

Ways to hide save and print (decision 9):

- **Option 1 (chosen)**: WebView2's settings (`HiddenPdfToolbarItems`, `AreBrowserAcceleratorKeysEnabled`,
  `AreDefaultContextMenusEnabled`) on the document window only. Hides save and print alone; zoom, page and search
  stay. The keys and the right-click menu are closed too. Cost: `webview2-com` and `windows-core` as direct
  dependencies (no new crate), one `unsafe` block, and the other shortcuts (Ctrl+F, ...) go off with them. Tauri
  2's `WebviewWindow::with_webview` was enough to do it.
- **Option 2 (rejected)**: the URL fragment `#toolbar=0`. No dependency, but the whole toolbar goes (zoom, page
  navigation and search too) - on a touch panel there is then no way to zoom or pick a page. The keys and the
  right-click menu stay, so Ctrl+P, Ctrl+S and a right click still save and print (nothing is really hidden).
- **Blocking the keys one by one (rejected)**: stop only Ctrl+S and Ctrl+P in the controller's
  `AcceleratorKeyPressed`. The other shortcuts would stay, but it adds handler registration code and a list of
  keys to keep (print is also Ctrl+Shift+P; a key WebView2 adds later would slip through).
- **Removing only the save / print items from the right-click menu (rejected)**: pick items in
  `ContextMenuRequested`. The items change with the WebView2 version, and a miss cannot be pinned by a test. The
  menu is not shown at all.
- **Leaving them shown, no setting (rejected)**: the shape as of #1081. The owner decided the default is hidden.

## Consequences

- An app copied from the template gets it by taking three places of `src-tauri` (`src/local_documents.rs`, the
  command in `lib.rs` and the registration in `run()`) and `src/lib/banto/openLocalDocument.ts`. The rule itself
  comes with the versions of `banto-core` and `@banto/admin-core`. An app that sets no folder opens nothing.
- Nothing but PDF is opened (no images, no Office documents). Adding a kind means deciding, per kind, whether it is
  "a response a webview does not run" against decision §4 (HTML and SVG are not).
- A PDF over 256 MiB cannot be opened (the whole file is read into memory for the response).
- On Linux (WebKitGTK) the PDF is not shown. macOS (WKWebView) is expected to show it but is unverified.
- The viewer's save and print are hidden by default (decision 9; Windows). Set `documents.allow_save_and_print`
  to `true` to show them. While they are hidden, the browser shortcuts (Ctrl+F, F5, ...) and the right-click menu
  are also off in the document window. Nothing is hidden on macOS or Linux.
- **Fixed along the way**: as of #1081, loading an open window again when it is brought forward did nothing on
  Windows. `WebviewWindow::navigate` hands the URL to WebView2 as it is (unlike the URL a window is built with,
  which wry rewrites), and WebView2 does not know `banto-doc:`, so no navigation happened. On Windows the URL is
  now given as `http://banto-doc.localhost/<n>/<name>` (the "settings, then the document" step of decision 9
  goes the same way).
- **Checked** (2026-11-29, WebView2 on the development machine's Windows 11, with a throwaway probe that opens only
  a window built the same way): a PDF answered by the custom scheme as `application/pdf`, `nosniff`, `inline` is
  drawn by the built-in viewer as the top-level page of an owned window. The first navigation is
  `http://banto-doc.localhost/<n>/<name>` and passes `on_navigation`. The handler receives two requests, both
  with that window's label: `banto-doc://localhost/<n>/<name>` and `/favicon.ico`.
- **Checked for decision 9** (2026-11-29, the same machine; a throwaway probe that opens only a window in the same
  order as the app - built hidden, settings, navigation, shown - capturing that window alone, with keys and clicks
  sent from the OS):
  - Hidden: no save or print button on the toolbar (search, full screen and the gear stay; the gear holds only
    "pin the toolbar" and "document properties"). Ctrl+P opens no print screen and Ctrl+Shift+P no system print dialog.
    Ctrl+S and a right click open neither a dialog nor a menu.
  - Shown: the save and print buttons are there. Ctrl+P opens the print screen and Ctrl+Shift+P the system
    print dialog. A right click opens the menu.
  - A window built without the settings has the default (shown). After a hidden window A, opening a window B that
    shows them and then reloading A without setting it again puts the buttons on A too (the toolbar setting
    reaches the profile).
  - `navigate` with `banto-doc://localhost/<n>/<name>` goes nowhere (no request reaches the handler);
    `http://banto-doc.localhost/<n>/<name>` loads. A window built on `/blank` asks for `/blank`, the document and
    `/favicon.ico`, in that order.
- **Not yet checked on a real machine** (CI goes as far as compiling and unit tests): the whole flow from a button
  of the app itself; the window closes by touching its close button; from the main window's devtools neither
  `fetch('http://banto-doc.localhost/1/x.pdf')` nor rewriting `location` reads anything; a link inside a PDF does
  not move the window; reloading a document window after logging out answers 401; a PDF with a Japanese name.
  For decision 9: the whole flow in the app itself with the setting switched; the reload of a window brought
  forward (in the app); that a touch long-press opens no menu; that an old runtime without
  `ICoreWebView2Settings7` answers an error instead of opening.
