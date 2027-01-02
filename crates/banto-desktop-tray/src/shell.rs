//! The half that names Tauri: window, tray click, dialog and notification.

use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_notification::{Notification, NotificationExt};

use crate::claim_once_flag;

/// Looks for a window in the order of `labels`; the first one found is
/// unminimized, shown and focused. `true` if a window was found, `false` if
/// none of the labels has one.
///
/// Several labels let an app fall back to another window (an error window
/// shown instead of the main one, say). The result of each window operation is
/// ignored: the others are still worth trying, and a tray click has nothing to
/// report a failure to.
pub fn show_window<R: Runtime>(app: &AppHandle<R>, labels: &[&str]) -> bool {
    for label in labels {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
            return true;
        }
    }
    false
}

/// Whether the tray event is "the left button was released" on the icon.
pub fn is_left_click_release(event: &TrayIconEvent) -> bool {
    matches!(
        event,
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        }
    )
}

/// Left click on the tray icon calls `restore` (usually [`show_window`]); the
/// menu stays on the right click.
///
/// Tauri does not emit tray click events on Linux, so the menu needs an "open"
/// item of its own there.
pub fn restore_window_on_left_click<R, F>(
    builder: TrayIconBuilder<R>,
    restore: F,
) -> TrayIconBuilder<R>
where
    R: Runtime,
    F: Fn(&AppHandle<R>) + Send + Sync + 'static,
{
    builder
        .show_menu_on_left_click(false)
        .on_tray_icon_event(move |tray, event| {
            if is_left_click_release(&event) {
                restore(tray.app_handle());
            }
        })
}

/// The OS notification shown the first time the window is hidden to the tray.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayHint {
    /// Name of the "already shown" flag file under the app data dir.
    pub flag_file_name: String,
    pub title: String,
    pub body: String,
}

/// Makes the window's close button hide it instead of closing it, and tells
/// the user once ([`notify_first_hide_once`]).
///
/// `hint` is called when the window is hidden, so the text can follow the
/// language the app is showing at that time.
///
/// If hiding fails, the window stays open and nothing is announced. The app
/// then ends only through `AppHandle::exit` (the tray's "Quit") or the OS, so
/// call this only once the tray icon has been built.
pub fn hide_to_tray_on_close<R, F>(window: &WebviewWindow<R>, hint: F)
where
    R: Runtime,
    F: Fn() -> TrayHint + Send + 'static,
{
    let window_to_hide = window.clone();
    let app = window.app_handle().clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            hide_then_notify(
                || window_to_hide.hide(),
                || notify_first_hide_once(&app, &hint()),
            );
        }
    });
}

fn hide_then_notify<E>(hide: impl FnOnce() -> Result<(), E>, notify: impl FnOnce()) {
    if hide().is_ok() {
        notify();
    }
}

/// Shows `hint` as an OS notification, the first time only.
///
/// Nothing is shown when `tauri-plugin-notification` is not registered (the
/// flag is then left unclaimed), or when the app data dir cannot be resolved or
/// the flag cannot be written (better silent than repeated). A failure of the
/// notification itself is ignored.
pub fn notify_first_hide_once<R: Runtime>(app: &AppHandle<R>, hint: &TrayHint) {
    // `app.notification()` would panic without the plugin.
    if app.try_state::<Notification<R>>().is_none() {
        return;
    }
    let Ok(dir) = app.path().app_data_dir() else {
        return;
    };
    if !claim_once_flag(&dir.join(&hint.flag_file_name)) {
        return;
    }
    let _ = app
        .notification()
        .builder()
        .title(&hint.title)
        .body(&hint.body)
        .show();
}

/// The text of a confirmation dialog.
#[derive(Debug, Clone, Copy)]
pub struct ConfirmPrompt<'a> {
    pub title: &'a str,
    pub message: &'a str,
    pub ok_label: &'a str,
    pub cancel_label: &'a str,
}

/// Opens a native confirmation dialog and passes the answer (`true` for OK;
/// closing the dialog is `false`) to `on_answer`.
///
/// Does not block: the answer comes later, on another thread, so this is safe
/// to call from a tray menu handler on any thread. The app must have
/// registered the dialog plugin with [`crate::register_dialog`] (this panics
/// otherwise).
pub fn ask_confirm<R: Runtime, F>(app: &AppHandle<R>, prompt: ConfirmPrompt<'_>, on_answer: F)
where
    F: FnOnce(bool) + Send + 'static,
{
    app.dialog()
        .message(prompt.message)
        .title(prompt.title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            prompt.ok_label.to_string(),
            prompt.cancel_label.to_string(),
        ))
        .show(on_answer);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> tauri::Rect {
        tauri::Rect {
            position: tauri::PhysicalPosition::new(0, 0).into(),
            size: tauri::PhysicalSize::new(16, 16).into(),
        }
    }

    fn click(button: MouseButton, button_state: MouseButtonState) -> TrayIconEvent {
        TrayIconEvent::Click {
            id: tauri::tray::TrayIconId::new("t"),
            position: tauri::PhysicalPosition::new(0.0, 0.0),
            rect: rect(),
            button,
            button_state,
        }
    }

    #[test]
    fn only_left_button_release_restores() {
        use MouseButton::*;
        use MouseButtonState::*;
        assert!(is_left_click_release(&click(Left, Up)));
        assert!(!is_left_click_release(&click(Left, Down)));
        assert!(!is_left_click_release(&click(Right, Up)));
        assert!(!is_left_click_release(&click(Middle, Up)));
        assert!(!is_left_click_release(&TrayIconEvent::Enter {
            id: tauri::tray::TrayIconId::new("t"),
            position: tauri::PhysicalPosition::new(0.0, 0.0),
            rect: rect(),
        }));
    }

    #[test]
    fn announces_only_after_the_window_was_hidden() {
        let mut announced = 0;
        hide_then_notify(|| Err(()), || announced += 1);
        assert_eq!(announced, 0);
        hide_then_notify(|| Ok::<(), ()>(()), || announced += 1);
        assert_eq!(announced, 1);
    }
}
