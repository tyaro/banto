# ADR-0039: External URLs are opened by one scheme-limited function and a narrowly scoped opener plugin

> 日本語: [0039-external-url-opener.md](0039-external-url-opener.md)

- Status: Proposed
- Date: 2026-11-29
- Related: Issue #1071 (first half; opening a local PDF is a separate PR and a separate decision) /
  [conventions.md](../conventions.en.md) §3, §5, §6, §10 / [ADR-0002](0002-minimal-dependencies.en.md),
  [ADR-0037](0037-tauri-panel-plugin.en.md) / [recipe](../recipes/open-external-url.md) (Japanese)

## Context

Business screens of the desktop app (Tauri) need to **open an external URL in the default browser** - a parts
supplier's site, for example. The template's `src-tauri` has no opener / shell plugin and no capability for one. If
each downstream app adds an opener by itself, each one also has to build **the limit on what may be opened** (no
arbitrary scheme, no arbitrary path). The opener plugin's default permission (`opener:default`) allows `http:`,
`mailto:`, `tel:` and "reveal a file in its folder", which is broad when copied as is.

The same screen also runs in a browser (LAN serving). There is one call, and the difference between the two paths
does not leak into the screen (conventions §10).

## Decision

### 1. The rule and the switch between the paths live in `@banto/admin-core`'s `openExternalUrl`

`packages/admin-core/src/externalUrl.ts`: `checkExternalUrl` (the check alone) and `openExternalUrl` (check, then open).

- Absolute URLs only (`new URL(value)` with no base). A relative URL and `//host/path` are refused instead of being
  resolved against the app's origin.
- The scheme must be in `allowedSchemes`. **The default is `https:` only.**
- `javascript:`, `vbscript:`, `data:`, `blob:` and `file:` are refused even when `allowedSchemes` names them.
- What is opened is the parsed `href`, not the string that came in, so what was checked is what is opened
  (surrounding whitespace, tabs / newlines inside and an upper-case scheme are normalised by the URL rules).
- **Nothing throws; the answer is `{ ok: true, url }` or `{ ok: false, reason }`.** The app owns the text per reason
  (`invalid-url`, `forbidden-scheme`, `scheme-not-allowed`, `unavailable`, `open-failed`; conventions §13).
- In Tauri (the injected `isTauri()` is true) it calls `invoke('plugin:opener|open_url', { url })`; otherwise
  `window.open(url, '_blank', 'noopener,noreferrer')`.

### 2. `isTauri` / `invoke` are injected, and the npm package `@tauri-apps/plugin-opener` is not added

admin-core may import nothing but `svelte` (conventions §5, rule `package-bare-imports`). Like `panelWindow.ts` it
takes `isTauri` / `invoke` and holds the command name as a constant (`OPEN_URL_COMMAND`). The template's
`src/lib/banto/openExternal.ts` passes the app's `isTauri` and `invoke` from `@tauri-apps/api/core`.

All `@tauri-apps/plugin-opener`'s `openUrl(url)` does is that one `invoke`. An npm dependency would have to be kept
in step with the Rust crate, and followed by the external-consumer fixture and dependabot. The command name and
argument (`open_url`, `url`) are the public shape that pairs with the permission `allow-open-url`; we assume they
stay put within v2.

### 3. On the Rust side: the official `tauri-plugin-opener`, and a capability with a scoped `allow-open-url` only

```json
{ "identifier": "opener:allow-open-url", "allow": [{ "url": "https://*" }] }
```

- Not added: `opener:default`, `opener:allow-open-path`, `opener:allow-reveal-item-in-dir`,
  `opener:allow-default-urls`, or a bare `"opener:allow-open-url"` with no scope.
- Scope entries are `url` only (no `app`, so a call that names the program to open with is refused; no `path` entry,
  which is the file side).
- The scope is a case-sensitive glob. The frontend sends the normalised `href` (lower-case scheme), so it matches.
- The template's `src/lib/banto/openExternal.test.ts` pins that the frontend's `EXTERNAL_URL_SCHEMES` and the scope
  name the same schemes (`src-tauri` is not compiled in the frontend job, so the JSON is read), and that the opener
  permission above is the only one.
- The plugin's own script that sends every clicked `<a target="_blank">` to the opener is turned off
  (`Builder::open_js_links_on_click(false)`): one checked way in, and existing links (the grid's `renderer: 'link'`)
  behave as before.

### 4. The CSP does not change

The desktop uses the existing Tauri IPC (`ipc:` in `connect-src`); a browser navigates a new tab. Both are inside
today's CSP.

### 5. A dependency exception (the eighth under conventions §3)

`apps/admin-template/src-tauri` depends on `tauri-plugin-opener` (2.x) directly. `Cargo.lock` grows by 33 crates:
besides `tauri-plugin-opener` and `open` (with `is-wsl` / `is-docker` for Linux and WSL), the rest is the `zbus`
family (about 30) that the plugin uses on Linux for "reveal in folder". **A Windows build gains two crates,
`tauri-plugin-opener` and `open`** (`glob`, `dunce` and `windows` are already there). It is a dependency of
`src-tauri` only, so headless crates (`banto-serve` etc.) do not get it.

Against the criteria of conventions §3: it is on a security boundary (handing a URL to the OS; a home-made version
would have to follow each OS's argument handling), it is mature (an official Tauri plugin), and it comes with a
ready-made second line (the capability scope). The cost is the `zbus` family in Linux builds, for a command we do
not allow (`reveal_item_in_dir`; no feature turns it off).

## Alternatives considered

- **A (chosen)**: a function in admin-core + the official opener plugin with a scope.
- **B (rejected)**: our own Tauri command (`ShellExecuteW` on Windows, `xdg-open` / `open` elsewhere). No new
  dependency, but we would own the place where a string goes to the OS (argument injection, per-OS differences) and
  the Rust-side check, with no declarative second line like a capability scope. This is the "prefer a dependency on a
  security boundary" case of conventions §3.
- **C (rejected)**: `tauri-plugin-shell`'s `open`. The older entry the opener plugin replaced, bundled with process
  spawning.
- **D (rejected)**: leave it to `window.open` / `<a target="_blank">` on the desktop too (the plugin's automatic
  script). It makes a way in that skips the app's check, and changes how existing links behave.
- **Using the npm package `@tauri-apps/plugin-opener`**: rejected in Decision §2. If the command's shape changes (a
  major update), `OPEN_URL_COMMAND` and its argument are fixed.
- **`http:`, `mailto:`, `tel:` in the default**: rejected. Start narrow; an app that needs one adds it in two places
  (the function and the scope).
- **Throwing**: rejected. The main use is turning the reason into the screen's text; screens should not each write
  `try` / `catch` and tell the reasons apart.

## Consequences

- An app copied from the template gets the feature by taking three places of `src-tauri` (`Cargo.toml`, the
  `.plugin(...)` in `lib.rs`, the capability) and `src/lib/banto/openExternal.ts`. Apps that do not take them are
  unaffected.
- Adding a scheme touches two places: `EXTERNAL_URL_SCHEMES` and the capability scope (a test compares them).
- In a browser a blocked pop-up still answers `ok: true` (`window.open` with `noopener` reports nothing).
- To check on a real machine (CI only compiles): an https URL opens in the default browser on the desktop; a direct
  `invoke` outside the scope (`http:`) is refused; `<a target="_blank">` behaves as before.
- Hosts are not limited. Whether a destination is acceptable is decided where the URL is made (the app).
- Opening a local file (the second half of Issue #1071) is not added to this function (`file:` is always refused);
  it gets its own entry and its own way of limiting the range.
