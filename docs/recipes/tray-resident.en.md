# Recipe: Stay in the tray after the window is closed (`banto-desktop-tray`)

> The Japanese [`tray-resident.md`](tray-resident.md) is the source of truth; this English version follows it. If they diverge, the Japanese wins.

Created: 2027-01-02 (Track B: for app authors)

Make the desktop app hide to the tray on × and end only through the tray's "Quit" (with a confirmation). The template
app is not wired this way (opt-in). Decision: [ADR-0047](../adr/0047-desktop-tray.en.md). Only Windows is a checked
target.

## 1. Add the dependencies

`apps/admin-template/src-tauri/Cargo.toml` (an app in another repository uses a git tag:
[consume-as-git-dependency.md](consume-as-git-dependency.md)):

```toml
tauri = { version = "2", features = ["tray-icon"] }
banto-desktop-tray = { path = "../../../crates/banto-desktop-tray" }
tauri-plugin-notification = "2"
```

## 2. Keep the tray side in one file

`src-tauri/src/tray.rs`. Replace the menu items, texts, icon and cleanup with your app's own.

```rust
//! Tray-resident behaviour (docs/recipes/tray-resident.md).

use std::time::Duration;

use banto_desktop_tray::{
    ask_confirm, hide_to_tray_on_close, restore_window_on_left_click, show_window, ConfirmPrompt,
    ExitCleanupOnce, QuitAdmission, QuitAnswerDecision, QuitGate, QuitRequestDecision, TrayHint,
};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle, Manager, RunEvent};

const MAIN_WINDOW: &str = "main";
const EXIT_BUDGET: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Exit(ExitCleanupOnce<()>);

/// Replace with your own work: raise a mark that refuses new work and return
/// whether something is running, both under the lock that accepts work.
struct Work;

impl QuitAdmission for Work {
    fn begin_quit_confirm(&self) -> bool {
        false
    }
    fn cancel_quit_confirm(&self) {}
}

/// Call at the end of `setup`.
pub fn setup(app: &App) -> tauri::Result<()> {
    app.manage(QuitGate::new());
    app.manage(Exit::default());

    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => open_window(app),
            "quit" => confirm_quit(app),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let tray = restore_window_on_left_click(builder, open_window).build(app)?;
    // Dropping the last handle removes the icon.
    app.manage(tray);

    // Only now that there is a way back to the window.
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        hide_to_tray_on_close(&window, || TrayHint {
            flag_file_name: "tray-hint-shown".into(),
            title: "App name".into(),
            body: "Still running in the system tray.".into(),
        });
    }
    Ok(())
}

/// Pass to `App::run`.
pub fn on_run_event(app: &AppHandle, event: RunEvent) {
    // `AppHandle::exit` and OS sign-out / shutdown both end up here.
    if let RunEvent::Exit = event {
        clean_up(app);
    }
    // Clicking the Dock icon while the window is hidden.
    #[cfg(target_os = "macos")]
    if let RunEvent::Reopen { .. } = event {
        open_window(app);
    }
}

fn open_window(app: &AppHandle) {
    show_window(app, &[MAIN_WINDOW]);
}

fn confirm_quit(app: &AppHandle) {
    let Some(gate) = app.try_state::<QuitGate>() else {
        return;
    };
    if gate.request() == QuitRequestDecision::ShowPrompt {
        prompt_quit(app, false);
    }
}

fn prompt_quit(app: &AppHandle, busy: bool) {
    let handle = app.clone();
    let prompt = ConfirmPrompt {
        title: "Quit",
        message: if busy {
            "Work in progress will be stopped. Quit?"
        } else {
            "Quit?"
        },
        ok_label: "Quit",
        cancel_label: "Cancel",
    };
    ask_confirm(app, prompt, move |confirmed| {
        match handle.state::<QuitGate>().answer(confirmed, busy, &Work) {
            QuitAnswerDecision::Proceed => {
                clean_up(&handle);
                handle.exit(0);
            }
            QuitAnswerDecision::AskAgain => prompt_quit(&handle, true),
            QuitAnswerDecision::Cancelled | QuitAnswerDecision::Ignored => {}
        }
    });
}

/// Runs once per process; a second caller waits for the first.
fn clean_up(app: &AppHandle) {
    let Some(exit) = app.try_state::<Exit>() else {
        return;
    };
    exit.0.run_or_wait((), EXIT_BUDGET, |_deadline| {
        // Stop your work here, giving up at `_deadline`.
        // It runs on a thread of its own: `move` in a clone of what it needs (`app.clone()`).
    });
}
```

## 3. Wire it into `run()`

Add `mod tray;` to `lib.rs` and change these four places.

```rust
// (1) After the first two plugins, register the dialog through register_dialog.
let builder = tauri::Builder::default()
    .plugin(desktop_log::init())
    .plugin(instance_guard::init());
if let Err(err) = banto_desktop_tray::register_dialog(builder)
    .plugin(tauri_plugin_notification::init())
    // (2) The remaining .plugin(..) / .manage(..) calls stay.
    .setup(|app| {
        // ... as it is now ...
        tray::setup(app)?; // (3) Right before Ok(()).
        Ok(())
    })
    .invoke_handler(/* unchanged */)
    // (4) Build, then run, instead of .run(context), to receive RunEvent.
    .build(tauri::generate_context!())
    .map(|app| app.run(tray::on_run_event))
{
    exit_startup_refused(format_args!("アプリの実行中にエラーが起きました: {err}"));
}
```

**Do not register `tauri_plugin_dialog::init()` yourself.** Merely registering it makes the page's `window.confirm`
return a Promise, so `if (!confirm(...)) return;` always goes ahead (deletes and the like run without confirmation).
It does not happen in a browser, so E2E tests do not find it.

**Required**: no other plugin or init script may lock `window.confirm` first. `register_dialog` cannot replace it then.
As a safety net it aborts the load of the page and the window stays blank (the reason is in the developer tools
console). On Windows (WebView2) none of the page's scripts ran; the WebViews of other OSes have not been checked.

## 4. The close button

- Call `hide_to_tray_on_close` **after the tray has been built**, so that no window is hidden without a way back.
- If hiding fails, the window stays open and nothing is announced.
- The notice is shown once (the flag is `flag_file_name` in the app data dir). The text comes from a closure, so it
  can follow the language shown at that time. Without `tauri-plugin-notification` registered nothing is shown and no
  flag is written.
- While the main window is hidden the signed-in screen stays as it is. Keep that in mind on a shared PC.

## 5. Quitting

1. Tray "Quit" -> `QuitGate::request` (a second one while confirming or quitting does nothing)
2. `ask_confirm` -> the answer goes to `QuitGate::answer`
3. `Proceed` -> cleanup through `ExitCleanupOnce` -> `AppHandle::exit`
4. `RunEvent::Exit` (after `exit`, and on OS sign-out / shutdown) joins the **same** `ExitCleanupOnce`

An app with work to protect implements `QuitAdmission` so that "raise the mark that quit is being confirmed and read
whether it is busy" happens **under the same lock that accepts new work**. Also read whether it is busy when choosing
the wording, and pass it to `prompt_quit`. `cancel_quit_confirm` must be able to lower the temporary mark after a panic
too (open a poisoned `Mutex` with `PoisonError::into_inner`). The cleanup sets a separate mark that nothing clears (on OS exit it runs
while the dialog may still be open).

Do not wait inside the cleanup for anything that runs on the main thread (`RunEvent::Exit` is delivered there and
would block until the deadline).

If the confirmation has gone behind another window, choosing "Quit" again does not bring it to the front.

On macOS, Cmd+Q quits without the confirmation (the `RunEvent::Exit` cleanup still runs).

## 6. Other features

- **Panel windows** ([panel-windows.md](panel-windows.md)): `banto-tauri-panel` closes the panels when the main
  window is **destroyed**. Hiding it with × keeps them; the tray's "Quit" closes them.
- **LAN serving**: the server runs in the app's process, so it keeps serving while the window is hidden.
- **Second start**: the template's `instance_guard` also shows a hidden window. No change needed.
- **Capability**: nothing to add (dialog and notification are called from Rust only).
- **Linux**: Tauri reports no tray clicks, so a left click does not restore. Keep the "open" menu item.

## 7. How to check

With an installed build (a development build shows a different publisher name on the notification):

1. × -> the window disappears and the notice shows once. Not the second time.
2. Left click on the tray -> the window is back. Right click -> the menu.
3. Start the app again while it is hidden -> the window appears.
4. "Quit" -> confirmation. Cancel keeps running; "Quit" again while it is open shows no second dialog.
5. Confirmations in the page (`window.confirm`, before a delete, say) still appear as before.
6. Sign out of the OS while hidden -> on the next start, check that the cleanup ran.
