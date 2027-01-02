//! Server lifecycle: bind, run, graceful-stop (spec §11.1, §11.4).

use crate::detach::{detach_writes, DetachedWrites, RemainingWrites, StopOutcome, WriteBudget};
use crate::ledger::WriteLedger;
use axum::serve::{Listener, ListenerExt};
use axum::Router;
use banto_core::BantoError;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Bind address + port for the embedded server (spec §11.2: bind address
/// and port are both configurable; default is localhost-only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    pub bind: String,
    pub port: u16,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1".to_string(),
            port: 8721,
        }
    }
}

/// How long [`RunningServer::stop`] waits for graceful shutdown before it
/// aborts the server task (Issue #283). Graceful shutdown waits for every open
/// connection to finish; long-lived ones (SSE, slow downloads) must not be
/// able to hold a settings change or app exit hostage.
pub(crate) const STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// How long [`RunningServer::stop`] waits for the writes the listener
/// accepted ([`crate::detach`]) to finish, counted from the stop signal
/// (Issue #793, ADR-0035). Unlike a connection, a detached write is never
/// aborted: after this the stop reports [`StopOutcome::WritesRemaining`] and
/// the caller decides. Runs alongside [`STOP_TIMEOUT`], not after it.
pub const DETACHED_WRITES_STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// Server-wide stop signal, injected into every request as an `Extension` by
/// [`start`]. Long-lived handlers (every SSE stream - `/api/events` and an
/// app's own, all served by [`crate::sse`]) watch it and end on their own
/// when the server is asked to stop - hyper's graceful shutdown otherwise
/// waits for them forever (Issue #283). A stream sees it when it is polled;
/// for one that is not (its client does not read), [`RunningServer::stop`]
/// only stops waiting at its cap. Absent when a
/// router is served some other way (e.g. `oneshot` in tests); handlers treat
/// that as "never signalled".
#[derive(Clone)]
pub(crate) struct ShutdownSignal(watch::Receiver<bool>);

impl ShutdownSignal {
    /// Resolves once the server has been asked to stop (or its handle was
    /// dropped, which also stops it). Cancel-safe.
    pub(crate) async fn triggered(&mut self) {
        // `wait_for` checks the current value first, so a signal sent before
        // this call is not missed. `Err` = sender dropped = shutting down.
        let _ = self.0.wait_for(|stopped| *stopped).await;
    }
}

/// How many counted SSE streams are open on one listener (Issue #558: the
/// desktop header's "LAN 共有中・接続 n 台"): every `GET /api/events`
/// ([`crate::events`]), and an app's own stream only when it asked for it
/// ([`crate::sse::SseContext::counted_as_client`], Issue #935).
/// Injected into every request as an `Extension` by [`BoundServer::serve`],
/// like [`ShutdownSignal`]; absent when a router is served some other way, and
/// then nothing is counted.
///
/// Each open stream holds one [`SseConnectionGuard`] and the count goes down
/// when the connection has actually closed and the guard is dropped (not when
/// something merely asks it to end) - whichever way the stream ends: the client
/// disconnects (axum drops the stream), the session re-check ends it, the
/// event channel closes, the server stops ([`ShutdownSignal`]) or the server
/// task is aborted (the stream is dropped with its connection). So the count
/// never relies on a stream reaching some last line of code.
#[derive(Clone, Default)]
pub(crate) struct SseConnections(Arc<AtomicUsize>);

impl SseConnections {
    /// Counts one more open stream until the returned guard is dropped.
    pub(crate) fn open(&self) -> SseConnectionGuard {
        self.0.fetch_add(1, Ordering::Relaxed);
        SseConnectionGuard(Arc::clone(&self.0))
    }

    /// The streams open now.
    pub(crate) fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

/// One open SSE stream in [`SseConnections`]; dropping it uncounts it.
pub(crate) struct SseConnectionGuard(Arc<AtomicUsize>);

impl Drop for SseConnectionGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Asks one listener to stop, from anywhere: cloneable, and
/// [`Self::request_stop`] is a plain (non-async) call that does not wait -
/// for a caller that cannot own or await the [`RunningServer`], such as a
/// watcher thread that learns a TLS certificate was revoked (Issue #947,
/// ADR-0035 §9). Get it from [`RunningServer::stop_handle`].
///
/// It only REQUESTS the stop. The owner of the [`RunningServer`] still calls
/// [`RunningServer::stop`] (or [`RunningServer::stop_all`]) afterwards: that
/// is what waits for the writes the listener had accepted and reports the
/// ones still running.
#[derive(Clone)]
pub struct StopHandle {
    detached_writes: DetachedWrites,
    /// Weak: holding a `StopHandle` must not keep a listener serving whose
    /// [`RunningServer`] was dropped (dropping it stops the listener).
    shutdown_tx: Weak<watch::Sender<bool>>,
}

impl StopHandle {
    /// Starts the stop of the listener, exactly as the first step of
    /// [`RunningServer::stop`] does, and returns at once:
    ///
    /// - the gate for writes is closed before this returns: a write that
    ///   arrives from now on - also on a connection that is already open - is
    ///   answered 503 and does not start;
    /// - the listener is told to stop accepting (it is closed as soon as the
    ///   serve task runs next, not necessarily before this returns) and the
    ///   open connections are told to end: SSE streams close, the others
    ///   finish the response they are in;
    /// - writes that were already accepted are NOT stopped. They run to the
    ///   end; wait for them with [`RunningServer::stop`].
    ///
    /// Open connections are not cut here. A listener that must cut them at
    /// once (a revoked certificate) does that itself, in its `Io`.
    ///
    /// May be called any number of times, from any thread, and also after
    /// the listener has stopped. There is no way to undo it.
    pub fn request_stop(&self) {
        self.detached_writes.close();
        if let Some(shutdown_tx) = self.shutdown_tx.upgrade() {
            let _ = shutdown_tx.send(true);
        }
    }

    /// Whether a stop of the listener has begun (through this handle, any of
    /// its clones, or [`RunningServer::stop`]): it starts no more writes.
    pub fn is_stop_requested(&self) -> bool {
        self.detached_writes.is_closed()
    }

    /// Whether the [`RunningServer`] this came from is gone (stopped or
    /// dropped): no stop of it can report anything any more.
    pub(crate) fn listener_gone(&self) -> bool {
        self.shutdown_tx.strong_count() == 0
    }

    /// The writes of the listener (for [`crate::WriteLedger`]).
    pub(crate) fn writes(&self) -> &DetachedWrites {
        &self.detached_writes
    }
}

impl std::fmt::Debug for StopHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StopHandle")
            .field("stop_requested", &self.is_stop_requested())
            .finish()
    }
}

/// A handle to a running server: its bound address, and a way to stop it.
pub struct RunningServer {
    local_addr: SocketAddr,
    shutdown_tx: Arc<watch::Sender<bool>>,
    join_handle: JoinHandle<()>,
    sse_connections: SseConnections,
    detached_writes: DetachedWrites,
}

impl RunningServer {
    /// The actual bound address (useful when `port: 0` asked the OS to pick
    /// a free port).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// How many event streams (`GET /api/events`) are open on this listener
    /// right now (Issue #558). One per open browser tab or window - two tabs
    /// on the same device count twice. A window that receives events some
    /// other way (the desktop app's own webview gets them over IPC) is not
    /// counted. An app's own SSE stream ([`crate::sse`]) is counted only when
    /// its handler called [`crate::sse::SseContext::counted_as_client`] -
    /// meant for the one stream of a screen that does not open
    /// `/api/events` - so a screen that opens both is still one. A snapshot:
    /// it can change right after it is read.
    pub fn sse_connections(&self) -> usize {
        self.sse_connections.count()
    }

    /// The budget this listener's writes count against (ADR-0035 §7). Keep it
    /// and hand it to the listener that replaces this one
    /// ([`BoundServer::with_write_budget`]).
    pub fn write_budget(&self) -> WriteBudget {
        self.detached_writes.budget()
    }

    /// Whether this listener is serving right now: no stop was requested
    /// ([`StopHandle::request_stop`]) AND the task that accepts its
    /// connections is still running. Read-only; a snapshot.
    ///
    /// `false` without a requested stop means the accept task ended on its
    /// own - which a listener from [`bind`] does not do, but a listener of the
    /// app's own ([`BoundServer::from_listener`]) can cause, e.g. by a panic
    /// in its `accept`. For an app that changes something inside its listener
    /// while it keeps serving (a renewed certificate, swapped in behind the
    /// same socket) and must not report that as done on a listener that has
    /// stopped or is being stopped (Issue #947). After a requested stop this
    /// is `false` at once, also while the task is still winding down.
    pub fn is_serving(&self) -> bool {
        !self.detached_writes.is_closed() && !self.join_handle.is_finished()
    }

    /// A cloneable handle that can ask this listener to stop without owning
    /// or awaiting it ([`StopHandle::request_stop`]; Issue #947). The stop is
    /// still finished - the accepted writes waited for and reported - by
    /// [`Self::stop`] on this value.
    pub fn stop_handle(&self) -> StopHandle {
        StopHandle {
            detached_writes: self.detached_writes.clone(),
            shutdown_tx: Arc::downgrade(&self.shutdown_tx),
        }
    }

    /// Signal graceful shutdown and wait for the server task to finish.
    ///
    /// Open SSE streams - `/api/events` and every app stream served through
    /// [`crate::sse::sse_response`] - are told to end ([`ShutdownSignal`]).
    /// Two separate guarantees:
    ///
    /// - a stream that is being polled ends on the signal, also while one of
    ///   its session re-checks is waiting for the store (Issue #935): this
    ///   never waits for a check;
    /// - everything else is covered only by the cap, which is a cap on this
    ///   WAIT. A connection that does not finish - any other long response,
    ///   and also an SSE stream whose body is not polled because its client
    ///   does not read (the send is held by backpressure, so the stream
    ///   never gets to see the signal) - makes this wait up to
    ///   [`STOP_TIMEOUT`]; then the wait is given up and the task that runs
    ///   the server is aborted (Issue #283). That task is the one around
    ///   `axum::serve`: axum runs each connection on a task of its own, so
    ///   closing the socket of a connection that did not finish within the
    ///   cap is NOT guaranteed.
    ///
    /// Writes (Issue #793, ADR-0035, [`crate::detach`]): from the first
    /// moment of the stop, a write that arrives - also on a connection that
    /// was already open - is answered 503 and does not start. The writes
    /// accepted before that are waited for, for at most
    /// [`DETACHED_WRITES_STOP_TIMEOUT`]. They are never aborted, so when some
    /// are still running the result says so
    /// ([`StopOutcome::WritesRemaining`]) instead of reporting a clean stop:
    /// such a write may still change state after this returns. A caller that
    /// starts another listener afterwards must look at the result.
    ///
    /// When the stop was already requested through a [`StopHandle`], this is
    /// the second half: it waits (the bound counts from this call) and
    /// reports.
    pub async fn stop(self) -> StopOutcome {
        self.stop_waiting_writes_for(DETACHED_WRITES_STOP_TIMEOUT)
            .await
    }

    /// [`Self::stop`] with another upper bound for the wait on running
    /// writes (e.g. a shorter one when the process is about to exit anyway).
    pub async fn stop_waiting_writes_for(self, writes_limit: Duration) -> StopOutcome {
        self.stop_within(STOP_TIMEOUT, writes_limit).await
    }

    /// [`Self::stop`] with both bounds chosen by the caller (Issue #980).
    ///
    /// - `connections`: how long the wait for the open connections to finish
    ///   may last. When it is exceeded, the wait is given up and the task
    ///   that runs the server is aborted (Issue #283); a connection that did
    ///   not finish is then not guaranteed to be closed.
    /// - `writes`: how long the writes the listener accepted
    ///   ([`crate::detach`]) are waited for, from the stop signal. It is a
    ///   bound of its own and runs alongside `connections`, not after it.
    ///   Writes are never aborted: past it the result is
    ///   [`StopOutcome::WritesRemaining`].
    ///
    /// `stop()` is `stop_within(5 seconds, DETACHED_WRITES_STOP_TIMEOUT)`.
    ///
    /// The "the task of a server that does not finish is aborted" guarantee
    /// can be checked from outside this crate: send a raw request to a
    /// handler that never answers, then stop with a short `connections`.
    ///
    /// ```no_run
    /// # async fn demo(server: banto_server::RunningServer) {
    /// use std::time::Duration;
    /// let outcome = server
    ///     .stop_within(Duration::from_millis(300), Duration::from_secs(10))
    ///     .await;
    /// # let _ = outcome;
    /// # }
    /// ```
    pub async fn stop_within(self, connections: Duration, writes: Duration) -> StopOutcome {
        self.stop_until(deadline_after(connections), deadline_after(writes))
            .await
    }

    /// [`Self::stop_within`] with absolute deadlines. The relative form
    /// counts from its call; a caller that has other work before the stop
    /// (collecting listeners, closing gates) must not lose that time, so
    /// [`crate::WriteLedger::stop_all_until`] comes in here.
    pub(crate) async fn stop_until(
        mut self,
        connections_deadline: tokio::time::Instant,
        writes_deadline: tokio::time::Instant,
    ) -> StopOutcome {
        let started = tokio::time::Instant::now();
        // Order: refuse new writes first, then tell the connections to end.
        self.detached_writes.close();
        let _ = self.shutdown_tx.send(true);
        let gate = self.detached_writes.clone();
        let connections = async {
            if tokio::time::timeout_at(connections_deadline, &mut self.join_handle)
                .await
                .is_err()
            {
                eprintln!(
                    "banto-server: 停止が{:?}以内に完了しなかったためサーバタスクを中断します",
                    connections_deadline.saturating_duration_since(started)
                );
                self.join_handle.abort();
                let _ = self.join_handle.await;
            }
        };
        let (idle, ()) = tokio::join!(gate.wait_idle_until(writes_deadline), connections);
        if idle {
            return StopOutcome::Finished;
        }
        let remaining = RemainingWrites::new(gate);
        eprintln!(
            "banto-server: 停止の後も書き込みが{}件残っています（{:?}待ちました）: {}",
            remaining.count(),
            started.elapsed(),
            remaining.operations().join(", ")
        );
        StopOutcome::WritesRemaining(remaining)
    }

    /// Stops several listeners of one app together - the plain one and a TLS
    /// listener of the app's own ([`BoundServer::from_listener`]), say
    /// (Issue #947, ADR-0035 §9). The order is the one [`Self::stop`] keeps
    /// for a single listener, over all of them: EVERY gate is closed first
    /// (from then on none of them starts a write), then all are told to end,
    /// and they are waited for side by side, so the whole stop takes as long
    /// as the slowest one ([`DETACHED_WRITES_STOP_TIMEOUT`] at most), not the
    /// sum. One result per listener, in the order given: each reports the
    /// writes that came in on it.
    ///
    /// Stopping them one after the other with [`Self::stop`] is not the same:
    /// the later ones keep accepting writes while the first is waited for,
    /// and the waits add up.
    ///
    /// **Only the listeners given are waited for.** Writes that an EARLIER
    /// generation left running - a listener that was stopped and replaced
    /// before, and whose stop returned [`StopOutcome::WritesRemaining`] - are
    /// not in any of these results: all `Finished` here does not mean the app
    /// has no write running. An app that replaces listeners keeps each
    /// [`RemainingWrites`] it was handed until it reports
    /// [`RemainingWrites::is_finished`], and at its final stop waits for
    /// those as well ([`RemainingWrites::wait`], against the same deadline)
    /// or reports them as unfinished. [`WriteBudget::running`] of the shared
    /// budget is the check over everything: 0 only when no write of any
    /// generation is running.
    ///
    /// [`WriteLedger`] does that bookkeeping (Issue #981): serve every
    /// generation with [`BoundServer::with_write_ledger`] and make the final
    /// stop with [`WriteLedger::stop_all_until`] - it closes the gates of all
    /// generations, waits for the writes earlier ones left running against
    /// the same deadline, and reports what is still running.
    pub async fn stop_all(servers: impl IntoIterator<Item = RunningServer>) -> Vec<StopOutcome> {
        Self::stop_all_waiting_writes_for(servers, DETACHED_WRITES_STOP_TIMEOUT).await
    }

    /// [`Self::stop_all`] with another upper bound for the wait on running
    /// writes (see [`Self::stop_waiting_writes_for`]).
    pub async fn stop_all_waiting_writes_for(
        servers: impl IntoIterator<Item = RunningServer>,
        writes_limit: Duration,
    ) -> Vec<StopOutcome> {
        Self::stop_all_within(servers, STOP_TIMEOUT, writes_limit).await
    }

    /// [`Self::stop_all`] with both bounds chosen by the caller (Issue #980;
    /// see [`Self::stop_within`] for what `connections` and `writes` bound).
    /// The order is the one of [`Self::stop_all`]: every gate is closed
    /// first, then all are waited for side by side.
    pub async fn stop_all_within(
        servers: impl IntoIterator<Item = RunningServer>,
        connections: Duration,
        writes: Duration,
    ) -> Vec<StopOutcome> {
        let servers: Vec<RunningServer> = servers.into_iter().collect();
        for server in &servers {
            server.detached_writes.close();
        }
        futures_util::future::join_all(
            servers
                .into_iter()
                .map(|server| server.stop_within(connections, writes)),
        )
        .await
    }

    /// [`Self::stop_all_within`] with absolute deadlines, counted from before
    /// the listeners are collected and the gates closed.
    pub(crate) async fn stop_all_until(
        servers: impl IntoIterator<Item = RunningServer>,
        connections_deadline: tokio::time::Instant,
        writes_deadline: tokio::time::Instant,
    ) -> Vec<StopOutcome> {
        let servers: Vec<RunningServer> = servers.into_iter().collect();
        for server in &servers {
            server.detached_writes.close();
        }
        futures_util::future::join_all(
            servers
                .into_iter()
                .map(|server| server.stop_until(connections_deadline, writes_deadline)),
        )
        .await
    }

    /// Counts one write as running on this listener until the returned value
    /// is dropped, exactly as a request held by the layer would be - for
    /// tests of what a caller does with [`StopOutcome::WritesRemaining`]
    /// (a real request that reliably outlives a stop is hard to stage from
    /// outside this crate). `None` once the listener is stopping.
    #[doc(hidden)]
    pub fn hold_write_for_test(&self, label: &str) -> Option<impl Send + 'static> {
        self.detached_writes.enter(label.to_string()).ok()
    }
}

/// `now + limit`, kept far from overflow for a very large `limit` (the
/// relative `timeout` of tokio accepts any duration, so this does too).
pub(crate) fn deadline_after(limit: Duration) -> tokio::time::Instant {
    let now = tokio::time::Instant::now();
    now.checked_add(limit)
        .unwrap_or_else(|| now + Duration::from_secs(86400 * 365 * 30))
}

/// A listener that is bound (the port is reserved, the OS may queue incoming
/// connections) but NOT yet serving: no request is read or answered until
/// [`BoundServer::serve`]. Lets a caller learn that the bind succeeded, do
/// other work that must finish before the listener can be reached (e.g.
/// persisting the settings it was started from, Issue #294 review), and only
/// then open it up. Dropping it releases the port without serving anything.
///
/// `L` is the listener the connections come from. [`bind`] and its siblings
/// give the plain TCP one (the default, so `BoundServer` alone still names
/// that type); [`BoundServer::from_listener`] takes any other
/// [`axum::serve::Listener`] - a TLS listener of the app's own, for
/// instance - and serves it through the very same [`BoundServer::serve`]
/// (Issue #947, ADR-0035 §9).
pub struct BoundServer<L = TcpListener> {
    listener: L,
    local_addr: SocketAddr,
    write_budget: WriteBudget,
    write_ledger: Option<WriteLedger>,
}

impl<L> BoundServer<L>
where
    L: Listener<Addr = SocketAddr>,
{
    /// Wrap a listener the app made itself, so it is served exactly like the
    /// one [`bind`] makes (Issue #947, ADR-0035 §9): [`BoundServer::serve`]
    /// installs the same layers on it - writes are detached from their
    /// connection, the stop gate and the count of running writes
    /// ([`StopOutcome`]), the stop signal and the count for SSE streams
    /// ([`crate::sse`]), and `ConnectInfo<SocketAddr>` (the peer the listener
    /// reported from `accept`).
    ///
    /// For an app that serves the same router on more than one listener - a
    /// plain one from [`bind`] plus, say, a loopback TLS listener that does
    /// its own handshake. Do NOT hand such a listener to `axum::serve`
    /// directly: a write that arrives there is not detached, and no stop
    /// counts it.
    ///
    /// Each listener gets a [`RunningServer`] of its own (its own gate, its
    /// own running writes, its own stop), so one of them can be stopped and
    /// replaced - a renewed or revoked certificate - while the others keep
    /// serving. What they share is the room for new writes: pass every one of
    /// them the same [`WriteBudget`] ([`Self::with_write_budget`]; take it
    /// from the first with [`RunningServer::write_budget`]), also the one
    /// that replaces a stopped listener. To stop them together, use
    /// [`RunningServer::stop_all`].
    ///
    /// The listener must already be bound: nothing is accepted from it until
    /// [`Self::serve`]. Fails only when the listener cannot tell its local
    /// address.
    pub fn from_listener(listener: L) -> Result<Self, BantoError> {
        let local_addr = listener
            .local_addr()
            .map_err(|err| BantoError::Other(err.to_string()))?;
        Ok(BoundServer {
            listener,
            local_addr,
            write_budget: WriteBudget::default(),
            write_ledger: None,
        })
    }

    /// The actual bound address (useful when `port: 0` asked the OS to pick
    /// a free port).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Count this listener's writes against `budget` instead of a budget of
    /// its own (Issue #793, ADR-0035 §7). An app that stops a listener and
    /// starts another passes the stopped one's
    /// ([`RunningServer::write_budget`]): writes the old listener left
    /// running then still take up room, and at most
    /// [`crate::MAX_DETACHED_WRITES`] run at once over all generations.
    /// An app with several listeners at once ([`Self::from_listener`]) passes
    /// all of them the same budget, for the same reason.
    ///
    /// Ignored for a listener that is also given a ledger
    /// ([`Self::with_write_ledger`]), in whichever order the two are called:
    /// such a listener always counts against the ledger's budget.
    pub fn with_write_budget(mut self, budget: WriteBudget) -> Self {
        self.write_budget = budget;
        self
    }

    /// Enter this listener in `ledger` (Issue #981, ADR-0035 §9) - for an
    /// app that stops and replaces listeners (a TLS listener rebuilt for each
    /// renewed or revoked certificate) and must, at its final stop, account
    /// for the writes of every generation. It does what
    /// [`Self::with_write_budget`] does with the ledger's budget
    /// ([`WriteLedger::budget`]), and [`Self::serve`] then registers the
    /// listener:
    ///
    /// - [`WriteLedger::close_all`] closes its gate together with all the
    ///   others;
    /// - when the ledger was ALREADY closed (the app's final stop began while
    ///   this listener was being rebuilt), `serve` returns a listener whose
    ///   stop is requested: it starts no write, accepts no connection, and
    ///   [`RunningServer::is_serving`] is `false`. Stop it like any other;
    /// - the writes it still has running after its stop (any of
    ///   [`RunningServer::stop`], `stop_within`, `stop_all`...) stay in the
    ///   ledger until they finish. The [`StopOutcome`] is returned to the
    ///   caller as before; it need not be kept for the ledger's sake.
    ///
    /// The ledger is cloneable; every listener gets a clone of the same one.
    pub fn with_write_ledger(mut self, ledger: &WriteLedger) -> Self {
        self.write_ledger = Some(ledger.clone());
        self
    }

    /// Start serving `router` in a background task, with graceful shutdown
    /// wired up. Infallible: every failure mode of starting a server (the
    /// bind) was already resolved by [`bind`].
    pub fn serve(self, router: Router) -> RunningServer {
        let BoundServer {
            listener,
            local_addr,
            write_budget,
            write_ledger,
        } = self;
        // A listener in a ledger counts against the ledger's budget, always:
        // the ledger's final wait reads that one count.
        let write_budget = match &write_ledger {
            Some(ledger) => ledger.budget(),
            None => write_budget,
        };
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let shutdown_tx = Arc::new(shutdown_tx);
        let sse_connections = SseConnections::default();
        let detached_writes = DetachedWrites::with_budget(write_budget);
        let router = router
            .layer(axum::Extension(ShutdownSignal(shutdown_rx.clone())))
            .layer(axum::Extension(sse_connections.clone()))
            // Outermost, and the only place it is installed (Issue #793,
            // ADR-0035): every write served through here runs to completion
            // even when its connection goes away. Whatever the listener is
            // (Issue #947): there is no other way to serve one.
            .layer(axum::middleware::from_fn_with_state(
                detached_writes.clone(),
                detach_writes,
            ));
        // Before the serve task exists: a listener registered after
        // `close_all` has its stop requested here, so it never serves a
        // request with an open gate.
        if let Some(ledger) = &write_ledger {
            ledger.register(StopHandle {
                detached_writes: detached_writes.clone(),
                shutdown_tx: Arc::downgrade(&shutdown_tx),
            });
        }
        let join_handle = tokio::spawn(async move {
            // `into_make_service_with_connect_info::<SocketAddr>()` (rather than
            // the plain `into_make_service()`) makes each connection's peer
            // address available to handlers via `ConnectInfo<SocketAddr>` - the
            // login rate limiter (`auth::login_handler`, spec §11.2) keys its
            // lockout on client IP + username. Handlers extract it as
            // `Option<ConnectInfo<..>>`, so this is purely additive: routers
            // served some other way still work, just with a username-only key.
            //
            // `tap_io` with a tap that does nothing: axum implements
            // `Connected` for a listener's address only for `TcpListener` and
            // for `TapIo<L, _>`, and a caller cannot add the impl for its own
            // listener (orphan rule). Going through `TapIo` gives every
            // listener - the plain TCP one too, one path - the peer address
            // its `accept` reported.
            let server = axum::serve(
                listener.tap_io(|_| {}),
                router.into_make_service_with_connect_info::<SocketAddr>(),
            );
            let graceful = server.with_graceful_shutdown(async move {
                // Signalled, or the handle dropped (`Err`): either way, stop.
                let _ = shutdown_rx.wait_for(|stopped| *stopped).await;
            });
            if let Err(err) = graceful.await {
                eprintln!("banto-server: サーバエラー: {err}");
            }
        });

        RunningServer {
            local_addr,
            shutdown_tx,
            join_handle,
            sse_connections,
            detached_writes,
        }
    }
}

/// Bind `config` without serving yet (first half of [`start`]). Binding
/// failures (e.g. the port already being in use) surface as
/// `BantoError::Other` with a Japanese, readable message (this crosses into
/// user-facing settings-screen territory per spec §11.4, so keep it friendly
/// rather than a raw OS error).
pub async fn bind(config: ServerConfig) -> Result<BoundServer, BantoError> {
    let addr = format!("{}:{}", config.bind, config.port);
    let listener = TcpListener::bind(&addr)
        .await
        .map_err(|err| bind_error(&addr, &err))?;
    bound_from(listener)
}

/// The readable message [`bind`] reports for a failed bind of `addr`.
fn bind_error(addr: &str, err: &std::io::Error) -> BantoError {
    BantoError::Other(format!(
        "サーバの起動に失敗しました（{addr}）: {err}。ポート番号を変更するか、\
         他のプロセスがそのポートを使用していないか確認してください。"
    ))
}

fn bound_from(listener: TcpListener) -> Result<BoundServer, BantoError> {
    BoundServer::from_listener(listener)
}

/// How many ports after the requested one [`bind_with_port_fallback`] tries
/// (requested + 1 ..= requested + 19, never past 65535).
///
/// A small, fixed range right behind the configured port - not port 0 (an
/// OS-assigned port) or a random port - so the port the server ends up on
/// stays predictable: an administrator can tell which ports to allow or look
/// for, and the chosen port is saved and reused on the next launch (other
/// devices' bookmarks and QR codes keep working). The range is relative to
/// the configured port, so it is NOT kept out of the OS's ephemeral range: a
/// configured port near it (e.g. 49151 or 50000) yields candidates inside it.
/// 19 extra ports (20
/// candidates in all) is enough to step over another copy of the app or a
/// couple of unrelated services on neighbouring ports without wandering far.
pub const PORT_FALLBACK_SPAN: u16 = 19;

/// Why [`bind_with_port_fallback`] could not bind.
#[derive(Debug)]
pub enum PortFallbackError {
    /// The requested port was in use and no port of the fallback range
    /// (`requested + 1 ..= last_tried`) could be bound. `error` is the bind
    /// error for the requested port. `unavailable` lists the candidates that
    /// failed for a reason other than being in use (e.g. a port the OS
    /// reserves, which Windows reports as access denied), with their errors;
    /// empty means every candidate was in use.
    Exhausted {
        requested: u16,
        last_tried: u16,
        error: BantoError,
        unavailable: Vec<(u16, BantoError)>,
    },
    /// The bind failed for a reason other than the port being in use
    /// (permission, address not available, unparseable address, ...). No other
    /// port was tried.
    Failed(BantoError),
}

/// The ports [`bind_with_port_fallback`] tries after `port`, clamped to 65535
/// (empty when `port` is 65535).
fn fallback_ports(port: u16, span: u16) -> std::ops::RangeInclusive<u32> {
    let first = u32::from(port) + 1;
    let last = (u32::from(port) + u32::from(span)).min(u32::from(u16::MAX));
    first..=last
}

/// Like [`bind`], but when the requested port is in use (`AddrInUse`, and only
/// then; spec §11.4's automatic fallback on a port conflict), try the ports right behind it ([`PORT_FALLBACK_SPAN`]) in order and
/// bind the first free one. The bind address is never changed. Compare
/// `local_addr().port()` with `config.port` to see whether another port was
/// chosen.
///
/// Meant for starting a server from SAVED settings (e.g. at app launch),
/// where serving on a neighbouring port beats not serving at all. A port the
/// user has just typed in should be bound with plain [`bind`] instead, so an
/// explicit choice is never silently changed.
pub async fn bind_with_port_fallback(
    config: ServerConfig,
) -> Result<BoundServer, PortFallbackError> {
    bind_with_port_fallback_span(config, PORT_FALLBACK_SPAN).await
}

/// Like [`bind`] (no other port is tried), but tells a port in use apart
/// from every other bind failure, so a caller can report "that port is taken"
/// without parsing the message (Issue #459: the desktop app's `server_apply`
/// reports a port conflict in its status).
///
/// `Err(PortFallbackError::Exhausted { .. })` means exactly "the requested
/// port is in use" (`last_tried == requested`, `unavailable` empty);
/// `Err(PortFallbackError::Failed(_))` is any other failure. The error
/// messages are the same as [`bind`]'s.
pub async fn bind_without_fallback(config: ServerConfig) -> Result<BoundServer, PortFallbackError> {
    bind_with_port_fallback_span(config, 0).await
}

async fn bind_with_port_fallback_span(
    config: ServerConfig,
    span: u16,
) -> Result<BoundServer, PortFallbackError> {
    let addr = format!("{}:{}", config.bind, config.port);
    let first_err = match TcpListener::bind(&addr).await {
        Ok(listener) => return bound_from(listener).map_err(PortFallbackError::Failed),
        Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => bind_error(&addr, &err),
        Err(err) => return Err(PortFallbackError::Failed(bind_error(&addr, &err))),
    };
    let mut last_tried = config.port;
    let mut unavailable = Vec::new();
    for port in fallback_ports(config.port, span) {
        // `fallback_ports` never yields more than u16::MAX.
        let port = port as u16;
        last_tried = port;
        let candidate = format!("{}:{}", config.bind, port);
        match TcpListener::bind(&candidate).await {
            Ok(listener) => return bound_from(listener).map_err(PortFallbackError::Failed),
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => continue,
            // Some other failure on this one port (e.g. a port the OS reserves,
            // which Windows reports as access denied): skip it, but keep the
            // error so the caller does not report the range as "all in use".
            // The requested port failed only with "in use", so the address
            // itself is fine and a neighbouring port may still work.
            Err(err) => unavailable.push((port, bind_error(&candidate, &err))),
        }
    }
    Err(PortFallbackError::Exhausted {
        requested: config.port,
        last_tried,
        error: first_err,
        unavailable,
    })
}

/// [`bind`] then [`BoundServer::serve`] in one step: bind `config` and start
/// serving `router` in a background task.
pub async fn start(config: ServerConfig, router: Router) -> Result<RunningServer, BantoError> {
    Ok(bind(config).await?.serve(router))
}

/// URLs a client could use to reach a server bound to `port`, assuming it
/// listens on every interface (`0.0.0.0`): always `http://127.0.0.1:{port}`,
/// plus one entry per non-loopback IPv4 interface. This is `lan_urls`'s
/// pre-#216 behavior, kept unchanged and under its original name.
///
/// **Exists only for source/binary compatibility with derived apps already
/// built against this signature** (`banto-server` is consumed by derived
/// apps via a git-tag/`path:` dependency - see `docs/publishing.md` - so
/// changing a `pub fn`'s signature breaks every such app's next build, not
/// just this repo's). New callers should use [`lan_urls_for_bind`] instead,
/// which is what this function now delegates to (hardcoding `"0.0.0.0"`) -
/// **this one reintroduces Issue #216's bug** for any server actually bound
/// to something else, because it cannot know the caller's real `bind`.
///
/// Deliberately not `#[deprecated]`: derived apps commonly build with
/// `-D warnings` (this repo's CI `rust` job does too), so marking this
/// deprecated would turn a routine dependency bump into a broken build for
/// every caller that has not yet migrated - that migration should be a
/// deliberate change a maintainer chooses to make, not a side effect of
/// picking up a patch release.
pub fn lan_urls(port: u16) -> Vec<String> {
    lan_urls_for_bind("0.0.0.0", port)
}

/// URLs a client could use to reach a server bound to `bind`:`port` (spec
/// §11.4's access-URL display; Issue #216). The set returned is scoped to
/// what `bind` actually listens on, so callers building "you can reach this
/// server at..." UI never advertise an address nothing is listening on:
///
/// - **loopback IPv4** (`127.0.0.0/8`, any bracketed/whitespace/IPv4-mapped
///   spelling - see [`parse_bind`]): only that loopback URL - a LAN URL
///   would be misleading since no other machine can reach it.
/// - **unspecified IPv4** (`0.0.0.0`): loopback plus one entry per
///   non-loopback IPv4 interface (unchanged from the original `lan_urls`
///   behavior - this is the "LAN公開" case).
/// - **a specific IPv4 address**: only that address's URL - binding to one
///   NIC means only that NIC's clients can connect, so nothing else is
///   listed.
/// - **anything IPv6** (loopback `::1`, unspecified `::`, or a specific
///   address - any bracketed/whitespace spelling, not an IPv4-mapped one,
///   which [`parse_bind`] already normalizes to plain IPv4 above): **no
///   URLs at all**. Owner decision, 2026-09-29: IPv6 is out of scope for
///   this settings screen's URL/QR guidance for now - `start` does not set
///   `IPV6_V6ONLY=0` before binding (so a `::` bind is not reachable over
///   IPv4 on Windows, where sockets default to IPv6-only), and a NIC's own
///   IPv6 address is frequently link-local (`fe80::/10`, reachable only
///   with a zone/scope id this server has no way to supply for the
///   *client's* interface). Both are real, previously-reported bugs (PR
///   #254 review rounds 3-4); rather than build and maintain IPv6-specific
///   guidance for a path this app does not otherwise support end-to-end,
///   the simpler and safer choice is to not guide toward IPv6 destinations
///   at all until that support exists. Revisit if/when the listener grows
///   deliberate dual-stack/IPv6 support.
/// - **unparseable even after [`parse_bind`]'s normalization** (defensive;
///   the settings UI only ever sends the addresses above): no URLs, for the
///   same reason as IPv6 above - a string we could not classify is not one
///   we can vouch for as a connectable destination (this used to return the
///   raw, unnormalized `bind:port` string verbatim; that was itself
///   sometimes not a connectable URL, e.g. a zone-qualified address).
pub fn lan_urls_for_bind(bind: &str, port: u16) -> Vec<String> {
    addr_urls(&lan_addrs_for_bind(bind), port)
}

/// The IPv4 addresses a client could use to reach a server bound to `bind`,
/// the same set, in the same order, that [`lan_urls_for_bind`] formats as
/// `http://<addr>:<port>` URLs (see its doc for the per-bind rules: IPv6 and
/// unparseable binds yield none). For callers that need the addresses
/// themselves rather than URL strings (e.g. to exclude loopback).
pub fn lan_addrs_for_bind(bind: &str) -> Vec<std::net::Ipv4Addr> {
    use std::net::IpAddr;

    match parse_bind(bind) {
        Some(IpAddr::V4(v4)) if v4.is_unspecified() => {
            unspecified_v4_addrs(&non_loopback_v4_addrs())
        }
        Some(IpAddr::V4(v4)) => vec![v4],
        Some(IpAddr::V6(_)) | None => Vec::new(),
    }
}

/// Parses `bind` into the address it actually represents, tolerating forms
/// a real `ServerConfig.bind`/`BANTO_BIND` value can take beyond the bare
/// dotted/colon notation `IpAddr::from_str` accepts on its own (PR #254
/// review, 3rd round):
///
/// - **Surrounding whitespace** (`" ::1 "`) is trimmed.
/// - **A bracketed IPv6 literal** (`"[::]"`, `"[::1]"` - the form a
///   `[host]:port` address carries, and a form `start`'s
///   `TcpListener::bind` already accepts today) has its brackets stripped
///   before parsing - without this, `"[::]".parse::<IpAddr>()` fails and
///   the caller falls through to the raw-string fallback, which is how the
///   unspecified-address bug this function fixes slipped in for the
///   bracketed form specifically.
/// - **An IPv4-mapped IPv6 address** (`"::ffff:127.0.0.1"`,
///   `"[::ffff:0.0.0.0]"`) is normalized to its plain IPv4 form via
///   [`Ipv6Addr::to_ipv4_mapped`], so the `is_loopback`/`is_unspecified`
///   checks in [`lan_urls_for_bind`] see the address it actually is -
///   `Ipv6Addr::is_loopback` itself does not recognize this form (it only
///   matches the literal `::1`), so without this an IPv4-mapped loopback or
///   unspecified address would fall through as "a specific address" and be
///   advertised as directly connectable.
///
/// Deliberately does **not** support a zone id (`"fe80::1%eth0"`):
/// `IpAddr::from_str` already rejects it outright, and a link-local,
/// zone-qualified bind is not a realistic input for this desktop app's
/// LAN-exposure setting. It falls through to the `None` case in
/// [`lan_urls_for_bind`] (no URLs) like any other unparseable value - safe
/// (no panic, no false LAN-reachability claim), just not specially
/// classified.
fn parse_bind(bind: &str) -> Option<std::net::IpAddr> {
    use std::net::IpAddr;

    let trimmed = bind.trim();
    let unbracketed = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);

    let addr = unbracketed.parse::<IpAddr>().ok()?;
    Some(match addr {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 => v4,
    })
}

/// This machine's non-loopback IPv4 interface addresses - the one place
/// that talks to `if_addrs` for the `0.0.0.0` case. Kept separate from URL
/// *formatting* ([`addr_urls`] below) so tests can exercise the
/// formatting logic against a fixed fixture instead of this machine's
/// actual NICs (owner review on PR #254, P2 2nd round: a test that called
/// this function directly was flaky on any machine/container with no
/// non-loopback IPv4 interface).
fn non_loopback_v4_addrs() -> Vec<std::net::Ipv4Addr> {
    let mut addrs = Vec::new();
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for iface in interfaces {
            if iface.is_loopback() {
                continue;
            }
            if let std::net::IpAddr::V4(v4) = iface.ip() {
                addrs.push(v4);
            }
        }
    }
    addrs
}

/// Pure: the full `0.0.0.0`-bind address list - loopback first, then `addrs`
/// (already-enumerated non-loopback IPv4 addresses, [`non_loopback_v4_addrs`]
/// in production, a fixed fixture in tests).
fn unspecified_v4_addrs(addrs: &[std::net::Ipv4Addr]) -> Vec<std::net::Ipv4Addr> {
    let mut all = vec![std::net::Ipv4Addr::LOCALHOST];
    all.extend_from_slice(addrs);
    all
}

/// Pure: formats addresses as `http://<addr>:<port>` URLs.
fn addr_urls(addrs: &[std::net::Ipv4Addr], port: u16) -> Vec<String> {
    addrs
        .iter()
        .map(|v4| format!("http://{v4}:{port}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_urls_for_bind_ipv4_loopback_bind_is_loopback_only() {
        // Issue #216: a loopback bind must never advertise a LAN URL - the
        // whole regression was this case falling through to the 0.0.0.0
        // (enumerate every interface) behavior instead.
        assert_eq!(
            lan_urls_for_bind("127.0.0.1", 8721),
            vec!["http://127.0.0.1:8721".to_string()]
        );
    }

    #[test]
    fn lan_urls_for_bind_loopback_range_ipv4_bind_is_loopback_only() {
        // 127.0.0.0/8, not just the canonical 127.0.0.1 (PR #254 review,
        // 2nd round).
        assert_eq!(
            lan_urls_for_bind("127.0.0.2", 8721),
            vec!["http://127.0.0.2:8721".to_string()]
        );
    }

    #[test]
    fn lan_urls_for_bind_ipv4_unspecified_bind_includes_loopback_and_lan_ipv4() {
        // 0.0.0.0: same shape as the original `lan_urls(port)` - loopback
        // first, then whatever non-loopback IPv4 interfaces this machine
        // has (0 or more; CI runners commonly have none besides loopback).
        let urls = lan_urls_for_bind("0.0.0.0", 8721);
        assert_eq!(urls[0], "http://127.0.0.1:8721");
    }

    #[test]
    fn lan_urls_for_bind_specific_ipv4_bind_is_that_address_only() {
        // Binding one NIC must not also list every other interface - only
        // that NIC's clients can actually reach this listener.
        assert_eq!(
            lan_urls_for_bind("192.168.1.50", 8721),
            vec!["http://192.168.1.50:8721".to_string()]
        );
    }

    // --- PR #254 review, 3rd round: bracketed / whitespace / IPv4-mapped
    // IPv4 spellings must classify the same as their bare form.

    #[test]
    fn lan_urls_for_bind_whitespace_padded_ipv4_bind_is_trimmed() {
        assert_eq!(
            lan_urls_for_bind("  127.0.0.1  ", 8721),
            vec!["http://127.0.0.1:8721".to_string()]
        );
    }

    #[test]
    fn lan_urls_for_bind_ipv4_mapped_ipv6_loopback_is_loopback_only() {
        // "::ffff:127.0.0.1" is IPv6 syntax for the IPv4 address
        // 127.0.0.1 - `parse_bind` normalizes it to plain IPv4 via
        // `to_ipv4_mapped`, so it takes the IPv4 loopback path above, not
        // the "anything IPv6" no-URLs path below.
        assert_eq!(
            lan_urls_for_bind("::ffff:127.0.0.1", 8721),
            vec!["http://127.0.0.1:8721".to_string()]
        );
    }

    #[test]
    fn lan_urls_for_bind_bracketed_ipv4_mapped_ipv6_unspecified_is_unspecified() {
        // "::ffff:0.0.0.0" normalizes to plain 0.0.0.0 the same way -
        // exercises the IPv4 unspecified path, not "anything IPv6".
        let urls = lan_urls_for_bind("[::ffff:0.0.0.0]", 8721);
        assert_eq!(urls[0], "http://127.0.0.1:8721");
    }

    // --- Owner decision, 2026-09-29: IPv6 is out of scope for URL/QR
    // guidance for now (PR #254 review, 4th round found two real bugs in an
    // earlier version of this fix - IPv4 falsely advertised as reachable
    // over a `::` bind on Windows, and link-local IPv6 advertised without a
    // zone id - rather than keep patching IPv6-specific guidance for a path
    // this app does not otherwise support end-to-end, IPv6 binds now
    // produce no URLs at all).

    #[test]
    fn lan_urls_for_bind_ipv6_loopback_bind_yields_no_urls() {
        assert_eq!(lan_urls_for_bind("::1", 8721), Vec::<String>::new());
    }

    #[test]
    fn lan_urls_for_bind_bracketed_ipv6_loopback_bind_yields_no_urls() {
        assert_eq!(lan_urls_for_bind("[::1]", 8721), Vec::<String>::new());
    }

    #[test]
    fn lan_urls_for_bind_ipv6_wildcard_yields_no_urls() {
        assert_eq!(lan_urls_for_bind("::", 8721), Vec::<String>::new());
    }

    #[test]
    fn lan_urls_for_bind_bracketed_ipv6_wildcard_yields_no_urls() {
        // The bind value at the center of the review's 3rd-round report
        // (`start`'s `TcpListener::bind` accepts this fine) - previously
        // this fell through to a raw-string fallback that returned the
        // unspecified address itself as a "destination" (RFC 4291 §2.5.2);
        // now, like every other IPv6 bind, it returns no URLs.
        assert_eq!(lan_urls_for_bind("[::]", 8721), Vec::<String>::new());
    }

    #[test]
    fn lan_urls_for_bind_unabbreviated_bracketed_ipv6_wildcard_yields_no_urls() {
        assert_eq!(
            lan_urls_for_bind("[0:0:0:0:0:0:0:0]", 8721),
            Vec::<String>::new()
        );
    }

    #[test]
    fn lan_urls_for_bind_specific_ipv6_bind_yields_no_urls() {
        // The bind the review's 4th-round report used as its non-loopback
        // example. A specific IPv6 address is explicitly configured (not
        // guessed), but IPv6 guidance is out of scope entirely for now, so
        // this yields no URLs the same as every other IPv6 case above.
        assert_eq!(lan_urls_for_bind("2001:db8::1", 8721), Vec::<String>::new());
    }

    #[test]
    fn lan_urls_for_bind_link_local_ipv6_bind_yields_no_urls() {
        // The review's 4th-round link-local report (`fe80::/10`) - already
        // covered by "IPv6 yields no URLs", but pinned explicitly since it
        // was the concrete bug reported.
        assert_eq!(lan_urls_for_bind("fe80::abcd", 8721), Vec::<String>::new());
    }

    #[test]
    fn lan_urls_for_bind_zone_id_yields_no_urls() {
        // Documented decision (PR #254 review, 3rd round): a zone-qualified
        // link-local address is not specially parsed - `IpAddr::from_str`
        // already rejects it, so `parse_bind` returns `None` - but the
        // outcome is the same "no URLs" as every unparseable/IPv6 bind,
        // not a raw, possibly-unusable string.
        assert_eq!(
            lan_urls_for_bind("fe80::1%eth0", 8721),
            Vec::<String>::new()
        );
    }

    #[test]
    fn lan_urls_for_bind_unparseable_bind_yields_no_urls() {
        // Defensive only - the settings UI never sends a non-IP bind - but
        // must not panic, and must not advertise a URL we cannot vouch for
        // (owner decision, 2026-09-29: this used to return the raw
        // `bind:port` string verbatim, which is not always a usable URL
        // either).
        assert_eq!(lan_urls_for_bind("not-an-ip", 8721), Vec::<String>::new());
    }

    // --- Back-compat: `lan_urls(port)` (pre-#216 signature) --------------
    //
    // Owner review on PR #254: `lan_urls`'s signature must not change (it is
    // `pub` in a crate derived apps depend on via a git-tag/`path:`
    // dependency - a signature change breaks their build on the next
    // dependency bump, not just this repo). These pin its old, bind-agnostic
    // behavior so a future edit cannot silently fold it back into
    // `lan_urls_for_bind`'s signature or change what it returns.

    #[test]
    fn lan_urls_kept_for_compat_matches_its_pre_216_shape() {
        // Old callers get exactly the old shape: loopback first, then
        // non-loopback IPv4 interfaces - same as `lan_urls_for_bind("0.0.0.0", ..)`.
        let old = lan_urls(8721);
        let new = lan_urls_for_bind("0.0.0.0", 8721);
        assert_eq!(old, new);
        assert_eq!(old[0], "http://127.0.0.1:8721");
    }

    // Owner review on PR #254 (P2, 2nd round): the original version of this
    // test called `lan_urls(8721)` (live interface enumeration) and asserted
    // it differs from a loopback-scoped result. On any machine/container
    // with no non-loopback IPv4 interface - a real, common case, not just a
    // theoretical one - `lan_urls(8721)` legitimately degenerates to the
    // same single loopback URL, so `assert_ne!` failed there even though
    // nothing was wrong. Fixed by testing `unspecified_v4_addrs` + `addr_urls` (the pure
    // formatter `lan_urls`/`lan_urls_for_bind("0.0.0.0", ..)` delegates to)
    // against a fixed fixture instead of this machine's real NICs, and by
    // testing the "no LAN interfaces" case explicitly as an expected normal
    // outcome rather than leaving it to accidentally fail the counter-proof.

    #[test]
    fn lan_urls_kept_for_compat_counter_proof_it_is_not_bind_aware() {
        // Documents the known limitation this compat shim carries forward:
        // unlike `lan_urls_for_bind`, `lan_urls(port)` has no way to learn
        // the caller's actual bind, so it cannot avoid Issue #216's bug for
        // a caller that is not actually listening on 0.0.0.0. A caller
        // bound to loopback must migrate to `lan_urls_for_bind` to get the
        // fix - this test fails if `lan_urls` is ever "fixed" to somehow
        // guess a narrower scope on its own (it can't, and shouldn't try).
        let fixture = [std::net::Ipv4Addr::new(192, 168, 1, 50)];
        let old_shaped = addr_urls(&unspecified_v4_addrs(&fixture), 8721);
        let loopback_scoped = lan_urls_for_bind("127.0.0.1", 8721);
        assert_ne!(
            old_shaped, loopback_scoped,
            "lan_urls(port) must keep behaving like a 0.0.0.0 bind, not a loopback one"
        );
    }

    #[test]
    fn lan_urls_kept_for_compat_matches_loopback_when_there_are_no_lan_interfaces() {
        // Normal/expected case, NOT a failure: on a machine with zero
        // non-loopback interfaces, the 0.0.0.0-shaped result legitimately
        // degenerates to the same single loopback URL as a loopback bind.
        // This is exactly the case the old, network-dependent counter-proof
        // test was silently hitting in some CI/container environments.
        let no_lan_interfaces: [std::net::Ipv4Addr; 0] = [];
        let old_shaped = addr_urls(&unspecified_v4_addrs(&no_lan_interfaces), 8721);
        let loopback_scoped = lan_urls_for_bind("127.0.0.1", 8721);
        assert_eq!(old_shaped, loopback_scoped);
    }

    #[test]
    fn unspecified_v4_addrs_fixture_loopback_first_then_given_addrs() {
        // Pins the pure formatter's own shape against a fixed fixture,
        // independent of this machine's real NICs.
        let fixture = [
            std::net::Ipv4Addr::new(192, 168, 1, 50),
            std::net::Ipv4Addr::new(10, 0, 0, 2),
        ];
        assert_eq!(
            addr_urls(&unspecified_v4_addrs(&fixture), 8721),
            vec![
                "http://127.0.0.1:8721".to_string(),
                "http://192.168.1.50:8721".to_string(),
                "http://10.0.0.2:8721".to_string(),
            ]
        );
    }

    #[tokio::test]
    async fn start_and_stop_a_minimal_router() {
        let router = Router::new().route("/", axum::routing::get(|| async { "ok" }));
        let server = start(
            ServerConfig {
                bind: "127.0.0.1".to_string(),
                port: 0, // let the OS pick a free port
            },
            router,
        )
        .await
        .expect("server should start");

        let addr = server.local_addr();
        let response = reqwest_get(addr).await;
        assert_eq!(response, "ok");

        server.stop().await;
    }

    #[tokio::test]
    async fn bound_server_does_not_answer_until_serve() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let router = Router::new().route("/", axum::routing::get(|| async { "ok" }));
        let bound = bind(ServerConfig {
            bind: "127.0.0.1".to_string(),
            port: 0,
        })
        .await
        .expect("bind should succeed");
        let addr = bound.local_addr();

        // The port is reserved (the connect is queued by the OS) but nothing
        // reads or answers the request before `serve`.
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        stream
            .write_all(
                b"GET / HTTP/1.1
Host: localhost
Connection: close

",
            )
            .await
            .unwrap();
        let mut buf = [0u8; 64];
        let early = tokio::time::timeout(Duration::from_millis(300), stream.read(&mut buf)).await;
        assert!(early.is_err(), "no response may be produced before serve()");

        let server = bound.serve(router);
        assert_eq!(server.local_addr(), addr);
        // The request queued before serve() is answered once serving starts.
        let mut rest = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut rest))
            .await
            .expect("answer after serve")
            .unwrap();
        assert!(String::from_utf8_lossy(&rest).ends_with("ok"));
        assert_eq!(reqwest_get(addr).await, "ok");
        server.stop().await;
    }

    #[tokio::test]
    async fn bind_reports_a_port_in_use_and_drop_releases_the_port() {
        let bound = bind(ServerConfig {
            bind: "127.0.0.1".to_string(),
            port: 0,
        })
        .await
        .unwrap();
        let port = bound.local_addr().port();
        let config = ServerConfig {
            bind: "127.0.0.1".to_string(),
            port,
        };
        assert!(bind(config.clone()).await.is_err());
        drop(bound);
        bind(config).await.expect("port is free after drop");
    }

    /// ポートを放して取り直すテストを直列にするロック。
    /// `hold_consecutive_ports` の探索起点はプロセス id で決まり、同じ
    /// プロセスのテストは同じ起点を使う。並列に走ると、あるテストが放した
    /// 直後のポートを別のテストが握り、fallback が隣のポートを選んでしまう。
    /// 非同期で保持するので tokio の Mutex を使う（テストごとにランタイムが
    /// 別でも使える）。
    static PORT_RANGE_TESTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// Hold `count` consecutive loopback ports in 20000-29999 (retrying with
    /// another base when a neighbour happens to be taken by something else).
    /// Not next to an OS-picked port: these tests release and re-bind the
    /// ports around the base, and Windows hands out ephemeral ports
    /// sequentially, so a parallel test's `port: 0` bind could take one of
    /// them in between. Both OS ephemeral ranges (Windows 49152+, Linux
    /// 32768+) are well above this range.
    ///
    /// 同じプロセスのテストは同じ起点を使うので、ポートを放して取り直す
    /// テストは `PORT_RANGE_TESTS` のロックで直列にする。
    async fn hold_consecutive_ports(count: u16) -> Vec<BoundServer> {
        let start = 20_000 + (std::process::id() % 2_000) as u16 * 5;
        let bases = (start..30_000)
            .step_by(23)
            .chain((20_000..start).step_by(23));
        for base in bases {
            let mut held = Vec::new();
            for offset in 0..count {
                match bind(ServerConfig {
                    bind: "127.0.0.1".to_string(),
                    port: base + offset,
                })
                .await
                {
                    Ok(bound) => held.push(bound),
                    Err(_) => break,
                }
            }
            if held.len() == usize::from(count) {
                return held;
            }
        }
        panic!("could not hold {count} consecutive ports");
    }

    #[tokio::test]
    async fn port_fallback_binds_the_requested_port_when_free() {
        let _guard = PORT_RANGE_TESTS.lock().await;
        let held = hold_consecutive_ports(1).await;
        let port = held[0].local_addr().port();
        drop(held);
        let bound = bind_with_port_fallback(ServerConfig {
            bind: "127.0.0.1".to_string(),
            port,
        })
        .await
        .expect("free port binds");
        assert_eq!(bound.local_addr().port(), port);
    }

    #[tokio::test]
    async fn port_fallback_picks_the_next_free_port_when_the_requested_one_is_in_use() {
        let _guard = PORT_RANGE_TESTS.lock().await;
        // Hold two ports and release the second: the requested one stays in
        // use, the one right behind it is (almost certainly) free.
        let mut held = hold_consecutive_ports(2).await;
        let port = held[0].local_addr().port();
        drop(held.pop());
        let bound = bind_with_port_fallback(ServerConfig {
            bind: "127.0.0.1".to_string(),
            port,
        })
        .await
        .expect("a neighbouring port binds");
        let chosen = bound.local_addr().port();
        assert_ne!(chosen, port);
        assert!(
            (port + 1..=port.saturating_add(PORT_FALLBACK_SPAN)).contains(&chosen),
            "chosen port {chosen} must be in the range right behind {port}"
        );
        assert_eq!(bound.local_addr().ip().to_string(), "127.0.0.1");
    }

    #[tokio::test]
    async fn port_fallback_fails_when_the_whole_range_is_in_use() {
        let _guard = PORT_RANGE_TESTS.lock().await;
        // Span 2 keeps the test small: requested + 2 neighbours, all held.
        let held = hold_consecutive_ports(3).await;
        let port = held[0].local_addr().port();
        let err = bind_with_port_fallback_span(
            ServerConfig {
                bind: "127.0.0.1".to_string(),
                port,
            },
            2,
        )
        .await
        .err()
        .expect("every candidate is in use");
        match err {
            PortFallbackError::Exhausted {
                requested,
                last_tried,
                error,
                unavailable,
            } => {
                assert_eq!(requested, port);
                assert_eq!(last_tried, port + 2);
                assert!(error.to_string().contains(&port.to_string()));
                assert!(unavailable.is_empty(), "every candidate was in use");
            }
            other => panic!("expected Exhausted, got {other:?}"),
        }
        drop(held);
    }

    #[tokio::test]
    async fn bind_without_fallback_reports_in_use_and_tries_no_other_port() {
        let _guard = PORT_RANGE_TESTS.lock().await;
        let held = hold_consecutive_ports(1).await;
        let port = held[0].local_addr().port();
        let err = bind_without_fallback(ServerConfig {
            bind: "127.0.0.1".to_string(),
            port,
        })
        .await
        .err()
        .expect("the port is in use");
        match err {
            PortFallbackError::Exhausted {
                requested,
                last_tried,
                unavailable,
                ..
            } => {
                assert_eq!((requested, last_tried), (port, port));
                assert!(unavailable.is_empty());
            }
            other => panic!("expected Exhausted, got {other:?}"),
        }
        drop(held);
        let bound = bind_without_fallback(ServerConfig {
            bind: "127.0.0.1".to_string(),
            port,
        })
        .await
        .expect("free again");
        assert_eq!(bound.local_addr().port(), port);
    }

    #[tokio::test]
    async fn port_fallback_does_not_try_other_ports_for_a_non_in_use_failure() {
        // 192.0.2.1 (TEST-NET-1) is not an address of this machine, so the
        // bind fails with "address not available", not "in use".
        let err = bind_with_port_fallback(ServerConfig {
            bind: "192.0.2.1".to_string(),
            port: 8721,
        })
        .await
        .err()
        .expect("foreign address cannot be bound");
        assert!(
            matches!(err, PortFallbackError::Failed(_)),
            "expected Failed, got {err:?}"
        );
    }

    #[test]
    fn fallback_ports_stay_behind_the_requested_port_and_below_65536() {
        assert_eq!(fallback_ports(8721, PORT_FALLBACK_SPAN), 8722..=8740);
        assert_eq!(fallback_ports(65530, PORT_FALLBACK_SPAN), 65531..=65535);
        assert!(fallback_ports(65535, PORT_FALLBACK_SPAN).is_empty());
    }

    /// Tiny hand-rolled GET so this test does not need an HTTP client
    /// dependency: connects with a plain TCP stream and reads the response.
    async fn reqwest_get(addr: SocketAddr) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(addr)
            .await
            .expect("connect should succeed");
        stream
            .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .expect("write should succeed");
        let mut buf = Vec::new();
        stream
            .read_to_end(&mut buf)
            .await
            .expect("read should succeed");
        let text = String::from_utf8_lossy(&buf);
        text.rsplit("\r\n\r\n").next().unwrap_or("").to_string()
    }

    // ---- Issue #283: stop() with open long-lived connections --------------

    fn sse_auth() -> crate::auth::AuthState {
        crate::auth::AuthState::new(
            |u: String, p: String| {
                Box::pin(async move {
                    (u == "admin" && p == "admin").then(|| crate::auth::Identity {
                        id: "admin".to_string(),
                        name: "管理者".to_string(),
                        role: "admin".to_string(),
                        account_id: None,
                    })
                })
            },
            crate::auth::SessionValidation::DisabledNoRevocation,
        )
    }

    /// Opens an authenticated SSE stream and returns the live socket after
    /// the response head arrived (so the stream is really open).
    async fn open_sse(addr: SocketAddr, token: &str) -> tokio::net::TcpStream {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let req = format!(
            "GET /api/events HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        let mut buf = [0u8; 512];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut buf).await.unwrap();
            assert!(n > 0, "closed before the response head");
            head.extend_from_slice(&buf[..n]);
        }
        let head = String::from_utf8_lossy(&head);
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.to_ascii_lowercase().contains("text/event-stream"));
        stream
    }

    #[tokio::test]
    async fn stop_completes_while_authenticated_sse_connections_stay_open() {
        let auth = sse_auth();
        let token = auth.login("admin", "admin").await.unwrap();
        let (tx, _rx) = tokio::sync::broadcast::channel(16);
        // `tx` stays alive for the whole test, like AppState/ItemsService in
        // production - the channel does not close on its own.
        let router = crate::events::sse_route(auth, tx.clone());
        let server = start(
            ServerConfig {
                bind: "127.0.0.1".to_string(),
                port: 0,
            },
            router,
        )
        .await
        .unwrap();

        // Several simultaneous streams, all held open by the client.
        let mut streams = Vec::new();
        for _ in 0..3 {
            streams.push(open_sse(server.local_addr(), &token).await);
        }

        tokio::time::timeout(Duration::from_secs(3), server.stop())
            .await
            .expect("stop() must finish while SSE streams are open");

        // The streams were ended by the server (EOF), not left dangling.
        for mut stream in streams {
            use tokio::io::AsyncReadExt;
            let mut sink = Vec::new();
            tokio::time::timeout(Duration::from_secs(3), stream.read_to_end(&mut sink))
                .await
                .expect("client side sees the end of the stream")
                .ok();
        }
        drop(tx);
    }

    /// Polls `count` until it is `want` (the server side of a socket notices
    /// on its own task, so the count follows a moment later).
    async fn wait_for_count(count: impl Fn() -> usize, want: usize) {
        tokio::time::timeout(Duration::from_secs(3), async {
            while count() != want {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("expected {want} open streams, got {}", count()));
    }

    #[tokio::test]
    async fn sse_connections_count_the_open_streams_and_stop_uncounts_them() {
        let auth = sse_auth();
        let token = auth.login("admin", "admin").await.unwrap();
        let (tx, _rx) = tokio::sync::broadcast::channel(16);
        let router = crate::events::sse_route(auth, tx.clone());
        let server = start(
            ServerConfig {
                bind: "127.0.0.1".to_string(),
                port: 0,
            },
            router,
        )
        .await
        .unwrap();
        assert_eq!(server.sse_connections(), 0);

        let mut streams = Vec::new();
        for _ in 0..2 {
            streams.push(open_sse(server.local_addr(), &token).await);
        }
        // Each stream is counted before its response head is sent.
        assert_eq!(server.sse_connections(), 2);

        // Kept past `stop` (which consumes the handle) to see the end.
        let counter = server.sse_connections.clone();
        tokio::time::timeout(Duration::from_secs(3), server.stop())
            .await
            .expect("stop() must finish while SSE streams are open");
        wait_for_count(|| counter.count(), 0).await;
        drop(streams);
        drop(tx);
    }

    #[tokio::test]
    async fn sse_connections_are_uncounted_even_when_stop_does_not_wait() {
        let auth = sse_auth();
        let token = auth.login("admin", "admin").await.unwrap();
        let (tx, _rx) = tokio::sync::broadcast::channel(16);
        let server = start(
            ServerConfig {
                bind: "127.0.0.1".to_string(),
                port: 0,
            },
            crate::events::sse_route(auth, tx.clone()),
        )
        .await
        .unwrap();
        let stream = open_sse(server.local_addr(), &token).await;
        assert_eq!(server.sse_connections(), 1);
        let counter = server.sse_connections.clone();
        // No graceful wait at all: the server task is aborted at once. The
        // connection tasks axum spawned outlive it, and their streams end on
        // the stop signal (or the dropped signal sender) - uncounting them.
        server
            .stop_within(Duration::ZERO, DETACHED_WRITES_STOP_TIMEOUT)
            .await;
        wait_for_count(|| counter.count(), 0).await;
        drop(stream);
        drop(tx);
    }

    #[tokio::test]
    async fn stop_aborts_a_connection_that_never_finishes_after_the_limit() {
        use axum::routing::get;
        // A handler the shutdown signal does not reach: the safety net must
        // cut the wait short instead of hanging.
        let router = Router::new().route(
            "/hang",
            get(|| async {
                std::future::pending::<()>().await;
                "never"
            }),
        );
        let server = start(
            ServerConfig {
                bind: "127.0.0.1".to_string(),
                port: 0,
            },
            router,
        )
        .await
        .unwrap();
        let addr = server.local_addr();
        let mut conn = tokio::net::TcpStream::connect(addr).await.unwrap();
        {
            use tokio::io::AsyncWriteExt;
            conn.write_all(b"GET /hang HTTP/1.1\r\nHost: localhost\r\n\r\n")
                .await
                .unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;

        tokio::time::timeout(
            Duration::from_secs(3),
            server.stop_within(Duration::from_millis(300), DETACHED_WRITES_STOP_TIMEOUT),
        )
        .await
        .expect("the safety net bounds stop()");
    }

    #[tokio::test]
    async fn stop_all_within_returns_after_the_short_limit_when_connections_hang() {
        use axum::routing::get;
        use tokio::io::AsyncWriteExt;
        let started = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut servers = Vec::new();
        let mut conns = Vec::new();
        for _ in 0..2 {
            let entered = started.clone();
            let router = Router::new().route(
                "/hang",
                get(move || async move {
                    entered.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    std::future::pending::<()>().await;
                    "never"
                }),
            );
            let server = start(
                ServerConfig {
                    bind: "127.0.0.1".to_string(),
                    port: 0,
                },
                router,
            )
            .await
            .unwrap();
            let mut conn = tokio::net::TcpStream::connect(server.local_addr())
                .await
                .unwrap();
            conn.write_all(
                b"GET /hang HTTP/1.1
Host: localhost

",
            )
            .await
            .unwrap();
            conns.push(conn);
            servers.push(server);
        }
        // Both handlers must have started before stopping, or a loaded machine
        // could stop before the requests arrive and never exercise the limit.
        tokio::time::timeout(Duration::from_secs(5), async {
            while started.load(std::sync::atomic::Ordering::SeqCst) < 2 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("both handlers started");

        let outcomes = tokio::time::timeout(
            Duration::from_secs(3),
            RunningServer::stop_all_within(
                servers,
                Duration::from_millis(300),
                DETACHED_WRITES_STOP_TIMEOUT,
            ),
        )
        .await
        .expect("the short connections limit bounds the stop");
        assert_eq!(outcomes.len(), 2);
        assert!(outcomes
            .iter()
            .all(|outcome| matches!(outcome, StopOutcome::Finished)));
        drop(conns);
    }

    #[tokio::test]
    async fn stop_on_an_idle_server_is_immediate() {
        let server = start(
            ServerConfig {
                bind: "127.0.0.1".to_string(),
                port: 0,
            },
            Router::new(),
        )
        .await
        .unwrap();
        tokio::time::timeout(Duration::from_secs(3), server.stop())
            .await
            .expect("idle stop is immediate");
    }

    /// A listener of the app's own whose `accept` panics.
    struct BrokenListener(TcpListener);

    impl Listener for BrokenListener {
        type Io = tokio::net::TcpStream;
        type Addr = SocketAddr;

        async fn accept(&mut self) -> (Self::Io, Self::Addr) {
            panic!("accept panicked (expected in this test)");
        }

        fn local_addr(&self) -> std::io::Result<Self::Addr> {
            self.0.local_addr()
        }
    }

    #[tokio::test]
    async fn is_serving_turns_false_when_the_accept_task_ends_on_its_own() {
        let server = BoundServer::from_listener(BrokenListener(
            TcpListener::bind("127.0.0.1:0").await.unwrap(),
        ))
        .unwrap()
        .serve(Router::new());
        let mut ended = false;
        for _ in 0..300 {
            if !server.is_serving() {
                ended = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(ended, "the ended accept task is visible");
        assert!(
            !server.stop_handle().is_stop_requested(),
            "nobody asked for a stop: this is what tells the two apart"
        );
        // The stop of such a listener still returns.
        tokio::time::timeout(Duration::from_secs(3), server.stop())
            .await
            .expect("stop returns");
    }

    #[tokio::test]
    async fn is_serving_is_false_at_once_after_a_requested_stop() {
        let server = bind(ServerConfig {
            bind: "127.0.0.1".to_string(),
            port: 0,
        })
        .await
        .unwrap()
        .serve(Router::new());
        assert!(server.is_serving());
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(server.is_serving(), "it keeps serving while left alone");

        // No `.await` between the request and the read.
        server.stop_handle().request_stop();
        assert!(!server.is_serving());
        server.stop().await;
    }

    #[tokio::test]
    async fn a_stop_handle_does_not_keep_a_dropped_server_serving() {
        // A loopback address of its own: the tests running alongside take
        // their ports on 127.0.0.1, and one of them can be handed the port
        // just closed. macOS has no other one by default.
        let ip = if cfg!(target_os = "macos") {
            "127.0.0.1"
        } else {
            "127.0.0.5"
        };
        let server = bind(ServerConfig {
            bind: ip.to_string(),
            port: 0,
        })
        .await
        .unwrap()
        .serve(Router::new());
        let addr = server.local_addr();
        let handle = server.stop_handle();
        assert!(!handle.is_stop_requested());

        // Dropping the server stops the listener, handle or not.
        drop(server);
        let mut closed = false;
        for _ in 0..300 {
            if tokio::net::TcpStream::connect(addr).await.is_err() {
                closed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(closed, "the listener closed although a StopHandle is alive");
        // Still harmless to call.
        handle.request_stop();
        assert!(handle.is_stop_requested());
    }

    /// A listener that is not `TcpListener` (Issue #947).
    struct OwnListener(TcpListener);

    impl Listener for OwnListener {
        type Io = tokio::net::TcpStream;
        type Addr = SocketAddr;

        async fn accept(&mut self) -> (Self::Io, Self::Addr) {
            loop {
                if let Ok(accepted) = self.0.accept().await {
                    return accepted;
                }
            }
        }

        fn local_addr(&self) -> std::io::Result<Self::Addr> {
            self.0.local_addr()
        }
    }

    #[tokio::test]
    async fn stop_all_closes_every_gate_before_it_waits_for_any_write() {
        let plain = bind(ServerConfig {
            bind: "127.0.0.1".to_string(),
            port: 0,
        })
        .await
        .unwrap()
        .serve(Router::new());
        let own = BoundServer::from_listener(OwnListener(
            TcpListener::bind("127.0.0.1:0").await.unwrap(),
        ))
        .unwrap()
        .with_write_budget(plain.write_budget())
        .serve(Router::new());

        // A write on the FIRST listener keeps the stop waiting.
        let held = plain.hold_write_for_test("POST /held").expect("open gate");
        let own_writes = own.detached_writes.clone();
        let stop = tokio::spawn(RunningServer::stop_all([plain, own]));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!stop.is_finished(), "the held write is waited for");
        assert!(
            own_writes.enter("POST /late".to_string()).is_err(),
            "the second listener starts no write while the first is waited for"
        );

        drop(held);
        let outcomes = tokio::time::timeout(Duration::from_secs(3), stop)
            .await
            .expect("stop_all returns once the write is done")
            .unwrap();
        assert_eq!(outcomes.len(), 2);
        assert!(outcomes
            .iter()
            .all(|outcome| matches!(outcome, StopOutcome::Finished)));
    }
}
