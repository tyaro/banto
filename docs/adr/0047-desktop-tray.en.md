# ADR-0047: Tray-resident parts live in an opt-in crate, `banto-desktop-tray`

> 日本語: [0047-desktop-tray.md](0047-desktop-tray.md) (the source of truth; if they diverge, the Japanese wins)

- Status: Accepted
- Date: 2027-01-02 (owner decision)
- Related: [conventions.en.md](../conventions.en.md) §3, §4 / [ADR-0002](0002-minimal-dependencies.en.md),
  [ADR-0011](0011-git-tag-distribution.en.md), [ADR-0037](0037-tauri-panel-plugin.en.md) /
  [recipe](../recipes/tray-resident.en.md)

## Context

A Tauri app that keeps working after its window is closed (tray-resident) needs the same handling in every app:
restore the window; hide on close instead of exiting and say so once; restore on a left click of the tray icon; a
quit confirmation; what to do when "Quit" is chosen again while confirming or shutting down; and keeping new work
from starting between the user's consent and the shutdown. A downstream app had an implementation, and banto now
holds it in reusable form. Running the exit cleanup once was already split out as `banto-exit-once` (`std` only).

The template app is not tray-resident. The default is to add no dependency (conventions §3, ADR-0002), so only the
apps that use this take it in.

## Decision

### 1. A separate, opt-in crate

A new `crates/banto-desktop-tray`, not wired into the template app. It does not enter the template app's build
(`cargo tree -p admin-template` shows neither this crate, nor the two plugins below, nor `tauri`'s `tray-icon`
feature). It is not part of `banto-tauri-panel`, so that an app without the dock can use it and an app without a tray
does not get the notification and dialog dependencies.

The tray itself (menu items, status text), what to shut down and the handling of a second start differ per app and
are not included.

### 2. Decisions are kept free of Tauri, behind a feature

`default = ["tauri"]`, as in ADR-0037. `QuitGate`, `decide_*`, `QuitAdmission`, `claim_once_flag` and the
`banto-exit-once` re-export build and test with `--no-default-features` (CI's headless job).

### 3. Dependencies (conventions §3)

| Dependency                    | Used for                       | Alternative, and why not                                                                                                                                                                                                            |
| ----------------------------- | ------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `tauri` (feature `tray-icon`) | window operations, tray clicks | The tray crate directly: we would own the bridge to Tauri's windows and events                                                                                                                                                      |
| `tauri-plugin-dialog`         | quit confirmation              | Our own Win32 dialog: `MessageBoxW` cannot rename its buttons, `TaskDialogIndirect` needs `unsafe` and a manifest, and it is Windows only. An in-page dialog: invisible while the window is hidden, and needs the page to be loaded |
| `tauri-plugin-notification`   | the notice on the first hide   | Our own WinRT toast: one implementation per OS. No notice: the user who pressed × thinks the app has quit                                                                                                                           |

All are called from Rust only, so no capability entry is needed.

Besides this crate, `Cargo.lock` gains **8** crates (`tauri-plugin-dialog`, `tauri-plugin-notification`,
`tauri-plugin-fs`, `rfd`, `notify-rust`, `tauri-winrt-notification`, `mac-notification-sys`,
`objc2-uniform-type-identifiers`). The first 6 enter a Windows build. `tauri-plugin-fs` is a dependency of the dialog
plugin and is not registered as a plugin.

### 4. Register `tauri-plugin-dialog` through `register_dialog`

Merely registering the plugin replaces `window.confirm` in every window with a function returning a Promise. A
page's `if (!window.confirm(...)) return;` then always goes ahead, and deletes and the like run without
confirmation. `register_dialog` registers a plugin that pins the WebView's own `confirm` / `alert` **first**, and the
dialog plugin after it. The pinned `confirm` returns `true` only when the original returns the boolean `true`; a
missing or broken one is replaced by one that returns `false`. Using it requires that no other code locks
`confirm` first. If that is broken, the load of the page is aborted as a safety net (a blank window, with the reason in
the console; on Windows with WebView2 none of the page's scripts ran, other WebViews have not been checked). The
crate's tests check the order and the behaviour by running the real init scripts in node.

### 5. Second starts

The template's `instance_guard.rs` (`raise_main_window`) calls `unminimize`, `show` and `set_focus`, so a window
hidden to the tray is shown. No change is needed (checked on a Windows machine: the hidden window comes back to
the foreground. OS restrictions can still keep it from doing so).

## Consequences

- A tray-resident app adds the crate and `tauri-plugin-notification`, and wires them as in the
  [recipe](../recipes/tray-resident.en.md).
- Registering `tauri-plugin-notification` replaces `window.Notification` in the page. No capability is added, so the
  page is not allowed to notify.
- Tauri emits no tray click events on Linux, so the menu needs an "open" item.
- Only Windows is a checked target. The code is meant to build on macOS and Linux, but its behaviour there is not
  verified.
