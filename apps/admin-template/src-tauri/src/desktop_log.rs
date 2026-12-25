//! Gives the desktop build's diagnostic lines somewhere to go (Issue #1332).
//!
//! The release build on Windows uses `windows_subsystem = "windows"`: started
//! from the Start menu or Explorer it has no stderr, so every `eprintln!` of
//! every crate - and the `banto: internal error id=...` line an error id on
//! the screen points to (Issue #1328) - went nowhere. In that case, and only
//! then, the process's stderr (and stdout, when it has no destination either)
//! is pointed at a pipe whose other end
//! [`banto_admin_services::log_file::LogPump`] writes to
//! `{app data dir}/logs/app.log`. `eprintln!` stays the way to log (ADR-0004);
//! no call site changes, and a panic message arrives the same way.
//!
//! Nothing changes when stderr has a destination (started from a terminal
//! with a redirect, e.g. `app.exe 2> err.txt`), in a debug build, on macOS /
//! Linux, or in `banto-serve`: the lines go where they went, and no file is
//! written.
//!
//! Order in [`crate::run`]: [`install`] first (the directory is not known
//! yet, so the lines wait in memory), then [`init`]'s plugin ahead of every
//! other plugin, whose setup tells the pump the directory. [`flush`] is for
//! the places that end the process.

use std::io::Write;
use std::sync::OnceLock;
use std::time::Duration;

use admin_template_core::log_file::{LogFiles, LogPump};
use tauri::plugin::{Builder as PluginBuilder, TauriPlugin};
use tauri::{Manager, RunEvent, Runtime};

/// The folder under the app data dir (next to the database).
const LOG_DIR_NAME: &str = "logs";

/// How long a place that ends the process waits for the file.
const FLUSH_WAIT: Duration = Duration::from_secs(2);

/// Set once by [`install`] when stderr was redirected; never dropped.
static PUMP: OnceLock<LogPump> = OnceLock::new();

/// Call first thing in `run()`. Does nothing unless this is a release build
/// on Windows whose stderr has no destination.
pub(crate) fn install() {
    #[cfg(windows)]
    if !cfg!(debug_assertions) {
        windows::redirect_if_no_stderr();
    }
}

/// Waits (at most [`FLUSH_WAIT`]) until the lines written so far are in the
/// file. Call before `std::process::exit`. No-op when nothing was redirected.
pub(crate) fn flush() {
    if let Some(pump) = PUMP.get() {
        pump.flush(
            |marker| {
                let _ = std::io::stderr().write_all(marker.as_bytes());
            },
            FLUSH_WAIT,
        );
    }
}

/// The plugin that tells the pump where the app data dir is, and flushes
/// when the app exits. Register it before every other plugin, so the lines
/// of their setup (and of a start they refuse) reach the file.
pub(crate) fn init<R: Runtime>() -> TauriPlugin<R> {
    PluginBuilder::new("desktop-log")
        .setup(|app, _api| {
            if let Some(pump) = PUMP.get() {
                // No directory: `instance_guard` refuses the start right
                // after this, with a dialog.
                if let Ok(data_dir) = app.path().app_data_dir() {
                    pump.set_files(LogFiles::new(data_dir.join(LOG_DIR_NAME)));
                }
            }
            Ok(())
        })
        .on_event(|_app, event| {
            if matches!(event, RunEvent::Exit) {
                flush();
            }
        })
        .build()
}

#[cfg(windows)]
mod windows {
    use std::os::windows::io::IntoRawHandle;

    use admin_template_core::log_file::LogPump;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_UNKNOWN};
    use windows_sys::Win32::System::Console::{
        GetStdHandle, SetStdHandle, STD_ERROR_HANDLE, STD_HANDLE, STD_OUTPUT_HANDLE,
    };

    /// Whether a write to this standard handle goes anywhere: a console, a
    /// file or a pipe. A process of the windows subsystem started without a
    /// redirect has no handle (null), or one that names nothing.
    fn has_destination(which: STD_HANDLE) -> bool {
        // SAFETY: both calls only take a value; a handle that is not valid
        // makes `GetFileType` answer FILE_TYPE_UNKNOWN.
        unsafe {
            let handle = GetStdHandle(which);
            !handle.is_null()
                && handle != INVALID_HANDLE_VALUE
                && GetFileType(handle) != FILE_TYPE_UNKNOWN
        }
    }

    /// Takes the redirect back: writes to stderr / stdout are ignored again
    /// (std treats a missing handle as success), as before [`super::install`].
    fn undo(stdout_too: bool) {
        // SAFETY: setting a standard handle to null is the documented way to
        // say "none"; the pipe's handle itself is left open.
        unsafe {
            SetStdHandle(STD_ERROR_HANDLE, std::ptr::null_mut());
            if stdout_too {
                SetStdHandle(STD_OUTPUT_HANDLE, std::ptr::null_mut());
            }
        }
    }

    pub(super) fn redirect_if_no_stderr() {
        if has_destination(STD_ERROR_HANDLE) {
            return;
        }
        let stdout_too = !has_destination(STD_OUTPUT_HANDLE);
        let Ok((reader, writer)) = std::io::pipe() else {
            return;
        };
        // If the reading thread ever stops, stderr must not stay on a pipe
        // nobody reads (`eprintln!` would fail or block).
        let Ok(pump) = LogPump::start(reader, move || undo(stdout_too)) else {
            return;
        };
        // The write end lives as long as the process: it is the process's
        // stderr from here on, so it is never closed.
        let handle = writer.into_raw_handle();
        // SAFETY: `handle` is a valid, open pipe handle that is never closed.
        // std looks the standard handles up on every write, so `eprintln!`,
        // `println!` and the panic message of every crate follow.
        unsafe {
            if SetStdHandle(STD_ERROR_HANDLE, handle) == 0 {
                return;
            }
            if stdout_too {
                SetStdHandle(STD_OUTPUT_HANDLE, handle);
            }
        }
        let _ = super::PUMP.set(pump);
        // A panic that ends the process: wait for its message to be written.
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            previous(info);
            super::flush();
        }));
    }
}
