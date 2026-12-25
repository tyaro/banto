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
//!
//! What ending the process can wait for (review of #1375):
//!
//! - [`flush`] returns within [`FLUSH_WAIT`] whatever the state of the pipe:
//!   its write to stderr runs on a thread of its own, so a pipe that is full
//!   and not read - or std's stderr lock held by a thread that waits in such
//!   a write - costs the wait and no more.
//! - A panic **on the thread that reads the pipe** does not write to the
//!   pipe (nobody else empties it) and does not take std's stderr lock: the
//!   hook points stderr away first and hands the panic's text to the writing
//!   thread directly. That thread then goes on emptying the pipe (the bytes
//!   are thrown away), so a thread that was waiting in a write gets out, with
//!   success - `eprintln!` panics on a failed write, so the reading end is
//!   not closed. From then on `eprintln!` goes nowhere again; a later panic's
//!   text and [`flush`] still reach the file.
//! - A panic on any other thread writes its message with std's default hook,
//!   as before. That write is not bounded by a timer: it relies on the
//!   reading thread, which only reads and queues (it never waits for the
//!   disk or for the writing thread) and, per the point above, keeps
//!   emptying the pipe even after a panic of its own.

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

/// Waits (at most [`FLUSH_WAIT`], the write to stderr included) until the
/// lines written so far are in the file. Call before `std::process::exit`.
/// No-op when nothing was redirected.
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

    use admin_template_core::log_file::{on_reading_thread, LogPump};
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
        redirect(!has_destination(STD_OUTPUT_HANDLE), |reader| reader);
    }

    /// Points stderr (and stdout, when asked) at a pipe read by a
    /// [`LogPump`]. `wrap` is the identity in the app (a test puts a reader
    /// that fails in between). `false` = nothing was changed.
    pub(super) fn redirect<R>(stdout_too: bool, wrap: impl FnOnce(std::io::PipeReader) -> R) -> bool
    where
        R: std::io::Read + Send + 'static,
    {
        let Ok((reader, writer)) = std::io::pipe() else {
            return false;
        };
        // When the reading thread stops taking lines, stderr must not stay
        // on the pipe: what is written from then on is thrown away.
        let Ok(pump) = LogPump::start(wrap(reader), move || undo(stdout_too)) else {
            return false;
        };
        // The write end lives as long as the process: it is the process's
        // stderr from here on, so it is never closed.
        let handle = writer.into_raw_handle();
        // SAFETY: `handle` is a valid, open pipe handle that is never closed.
        // std looks the standard handles up on every write, so `eprintln!`,
        // `println!` and the panic message of every crate follow.
        unsafe {
            if SetStdHandle(STD_ERROR_HANDLE, handle) == 0 {
                return false;
            }
            if stdout_too {
                SetStdHandle(STD_OUTPUT_HANDLE, handle);
            }
        }
        let _ = super::PUMP.set(pump);
        // A panic that ends the process: wait for its message to be written.
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // On the thread that reads the pipe nothing may be written to
            // it, and std's stderr lock may be held by a thread that waits
            // for this one (see `log_file::on_reading_thread`): stderr goes
            // back to "none" before anything else.
            let on_reader = on_reading_thread();
            if on_reader {
                undo(stdout_too);
            }
            match super::PUMP.get() {
                // The pipe is not read (any more): the default hook's
                // message would go nowhere. The text goes to the writing
                // thread directly.
                Some(pump) if on_reader || pump.stream_ended() => {
                    let thread = std::thread::current();
                    let name = thread.name().unwrap_or("<unnamed>");
                    pump.note(&format!("thread '{name}' {info}"));
                }
                _ => previous(info),
            }
            super::flush();
        }));
        true
    }
}

#[cfg(all(test, windows))]
mod tests;
