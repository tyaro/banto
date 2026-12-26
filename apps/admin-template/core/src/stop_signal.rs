//! The signals that stop the headless server (Issue #1329), in two steps:
//! [`StopSignals::register`] installs the handlers, [`StopSignals::wait`]
//! waits for one of them. `banto-serve` registers right before it opens the
//! listener, so a signal sent once the server listens is kept until the wait;
//! before that (startup, migrations) the OS default still ends the process.
//!
//! Every signal ends the same wait and leads to the same stop: the value only
//! says which one it was, for the message.
//!
//! - **Unix**: SIGINT and SIGTERM (`systemctl stop`, `docker stop`). **Not
//!   SIGHUP**: registering it with tokio replaces the "ignore" that `nohup`
//!   sets, and closing a terminal would then stop a server that was started
//!   to outlive it.
//! - **Windows**: Ctrl-C, Ctrl-Break, console close and system shutdown. For
//!   close and shutdown the OS ends the process as soon as the handler
//!   returns; tokio's handler never returns for these, so the stop runs until
//!   the process exits - or until the OS time limit (about 5 seconds for a
//!   closed console), which is shorter than the server's own wait for writes.
//!   **Not the logoff event**: Windows sends it only to services, when *any*
//!   user logs off, and a console app running as a service keeps running
//!   then - unless it installs a handler that exits. An interactive process
//!   never receives it. Nor the shutdown one, by Microsoft's documentation:
//!   that reaches services.
//!
//! A second signal while the stop is waiting is not handled here: on Windows
//! it ends the process at once (the listeners are gone, so the OS default
//! runs), on Unix it is ignored (tokio keeps its handler installed).

use std::future::Future;
use std::io;
use std::pin::Pin;

/// The signal that asked the server to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopSignal {
    /// SIGINT (Unix).
    Interrupt,
    /// SIGTERM (Unix).
    Terminate,
    /// Ctrl-C (Windows).
    CtrlC,
    /// Ctrl-Break (Windows).
    CtrlBreak,
    /// The console window was closed (Windows).
    ConsoleClose,
    /// The system is shutting down (Windows).
    Shutdown,
}

impl StopSignal {
    /// The name printed when the server stops.
    pub fn name(self) -> &'static str {
        match self {
            Self::Interrupt => "SIGINT",
            Self::Terminate => "SIGTERM",
            Self::CtrlC => "Ctrl-C",
            Self::CtrlBreak => "Ctrl-Break",
            Self::ConsoleClose => "console close",
            Self::Shutdown => "system shutdown",
        }
    }
}

type Source = Pin<Box<dyn Future<Output = StopSignal> + Send>>;

/// The registered handlers. A signal that arrives before [`Self::wait`] is
/// not lost.
pub struct StopSignals(Vec<Source>);

impl StopSignals {
    /// Installs the handlers. Call it inside a tokio runtime.
    #[cfg(unix)]
    pub fn register() -> io::Result<Self> {
        use tokio::signal::unix::{signal, SignalKind};

        let source = |kind: SignalKind, which: StopSignal| -> io::Result<Source> {
            let mut listener = signal(kind)?;
            Ok(Box::pin(async move {
                listener.recv().await;
                which
            }))
        };
        Ok(Self(vec![
            source(SignalKind::interrupt(), StopSignal::Interrupt)?,
            source(SignalKind::terminate(), StopSignal::Terminate)?,
        ]))
    }

    /// Installs the handlers. Call it inside a tokio runtime.
    #[cfg(windows)]
    pub fn register() -> io::Result<Self> {
        use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close, ctrl_shutdown};

        // The listeners are five different types with the same `recv`.
        macro_rules! source {
            ($listen:ident, $which:expr) => {{
                let mut listener = $listen()?;
                Box::pin(async move {
                    listener.recv().await;
                    $which
                }) as Source
            }};
        }
        Ok(Self(vec![
            source!(ctrl_c, StopSignal::CtrlC),
            source!(ctrl_break, StopSignal::CtrlBreak),
            source!(ctrl_close, StopSignal::ConsoleClose),
            source!(ctrl_shutdown, StopSignal::Shutdown),
        ]))
    }

    /// Waits for the first of the registered signals.
    pub async fn wait(self) -> StopSignal {
        futures_util::future::select_all(self.0).await.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn every_signal_ends_the_same_wait() {
        for which in [
            StopSignal::Interrupt,
            StopSignal::Terminate,
            StopSignal::CtrlC,
            StopSignal::CtrlBreak,
            StopSignal::ConsoleClose,
            StopSignal::Shutdown,
        ] {
            let silent = || Box::pin(std::future::pending()) as Source;
            let signals = StopSignals(vec![
                silent(),
                Box::pin(std::future::ready(which)),
                silent(),
            ]);
            assert_eq!(signals.wait().await, which);
        }
    }

    #[tokio::test]
    async fn the_handlers_can_be_registered() {
        StopSignals::register().expect("register");
    }
}
