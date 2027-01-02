//! The window and quit handling a tray-resident Tauri app needs (ADR-0047).
//!
//! What is here:
//!
//! - `show_window`, `hide_to_tray_on_close` (with a one-time OS notification)
//!   and `restore_window_on_left_click`;
//! - `ask_confirm`, a native confirmation dialog, and `register_dialog`, which
//!   must be used to register `tauri-plugin-dialog` (the plugin alone makes
//!   the page's `window.confirm` asynchronous);
//! - [`QuitGate`] and [`QuitAdmission`]: what to do when "Quit" is chosen
//!   while a confirmation or the shutdown is already going on, and how to keep
//!   new work from starting between the user's consent and the shutdown;
//! - [`ExitCleanupOnce`], re-exported from `banto-exit-once`.
//!
//! What is not: the tray itself (menu items, status text), what to shut down,
//! and single-instance handling. The app owns those.
//!
//! The default feature `tauri` holds everything that names Tauri; without it
//! only the decisions remain.

#![forbid(unsafe_code)]

mod once_flag;
mod quit;

#[cfg(feature = "tauri")]
mod native_dialogs;
#[cfg(feature = "tauri")]
mod shell;

pub use banto_exit_once::{ExitCleanupOnce, ExitCleanupOutcome, ExitCleanupReport};
pub use once_flag::claim_once_flag;
pub use quit::{
    decide_answer, decide_request, QuitAdmission, QuitAnswerDecision, QuitGate, QuitPhase,
    QuitRequestDecision,
};

#[cfg(feature = "tauri")]
pub use native_dialogs::register_dialog;
#[cfg(feature = "tauri")]
pub use shell::{
    ask_confirm, hide_to_tray_on_close, is_left_click_release, notify_first_hide_once,
    restore_window_on_left_click, show_window, ConfirmPrompt, TrayHint,
};
