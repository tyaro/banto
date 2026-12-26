//! `GET /api/health` (liveness) and `GET /api/health/ready` (readiness),
//! Issue #1330: for monitoring tools and reverse proxies.
//!
//! - **Liveness** never looks at the database. If it did, a monitor that
//!   restarts an unhealthy app would keep restarting it while only the
//!   database is having trouble.
//! - **Readiness** is `200` when `SELECT 1` comes back within
//!   [`CHECK_TIMEOUT`], `503` otherwise.
//!
//! Neither asks for a session or the `X-Banto-Client` header: the callers
//! cannot add them, and these are reads that answer the state only (nothing
//! for CSRF to protect, `docs/conventions.md` §1). So the body never carries
//! the version, the database kind or path, a count or an error text, and
//! nothing is audited.
//!
//! Anyone who can reach the server can call them, so readiness does not
//! turn requests into database load: one result is reused for [`CACHE_FOR`],
//! and requests that arrive while a query runs wait for that one.

// Its own imports, not `use super::*`: `scaffold.mjs` removes `mod.rs`'s
// imports along with the features that used them.
use axum::extract::State;
use axum::http::header::CACHE_CONTROL;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use banto_storage::Db;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;

/// How long `SELECT 1` (waiting for a pool connection included) may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(2);
/// How long one result answers further requests.
const CACHE_FOR: Duration = Duration::from_secs(1);

/// The last result: when the query finished, and whether it succeeded.
type LastCheck = Option<(Instant, bool)>;

#[derive(Clone)]
pub(super) struct HealthState {
    db: Db,
    last: Arc<Mutex<LastCheck>>,
    /// How many queries were started.
    #[cfg(test)]
    pub(super) queries: Arc<std::sync::atomic::AtomicUsize>,
}

impl HealthState {
    pub(super) fn new(db: Db) -> Self {
        Self {
            db,
            last: Arc::default(),
            #[cfg(test)]
            queries: Arc::default(),
        }
    }

    /// Whether the database answers. The query runs on its own task, which
    /// owns the lock: a client that disconnects does not cancel it, so
    /// connecting and hanging up cannot start one query after another.
    async fn ready(&self) -> bool {
        let mut last = self.last.clone().lock_owned().await;
        if let Some((checked_at, ok)) = *last {
            if checked_at.elapsed() < CACHE_FOR {
                return ok;
            }
        }
        #[cfg(test)]
        self.queries
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let db = self.db.clone();
        tokio::spawn(async move {
            let ok = tokio::time::timeout(CHECK_TIMEOUT, select_one(&db))
                .await
                .unwrap_or(false);
            // Kept before it is logged: the answer must not depend on the log.
            let previous = last.replace((Instant::now(), ok));
            let was_ok = !matches!(previous, Some((_, false)));
            if was_ok != ok {
                log_change(std::io::stderr(), ok);
            }
            ok
        })
        .await
        .unwrap_or(false)
    }
}

/// Called only when the state changes (requests must not flood the log), and
/// without the error, which may name the server or path. A failed write is
/// ignored: `eprintln!` would panic when stderr is gone.
pub(super) fn log_change(mut out: impl std::io::Write, ok: bool) {
    let state = if ok {
        "answers again"
    } else {
        "does not answer"
    };
    let _ = writeln!(out, "health: the database {state}");
}

async fn select_one(db: &Db) -> bool {
    // A build without the `postgres` feature has only the first arm.
    match db {
        Db::Sqlite(pool) => sqlx::query("SELECT 1").execute(pool).await.is_ok(),
        #[cfg(feature = "postgres")]
        Db::Postgres(pool) => sqlx::query("SELECT 1").execute(pool).await.is_ok(),
    }
}

fn answer(ok: bool) -> Response {
    let (status, state) = if ok {
        (StatusCode::OK, "ok")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "unavailable")
    };
    (
        status,
        [(CACHE_CONTROL, "no-store")],
        Json(json!({ "status": state })),
    )
        .into_response()
}

async fn live() -> Response {
    answer(true)
}

async fn ready(State(state): State<HealthState>) -> Response {
    answer(state.ready().await)
}

pub(super) fn health_routes(state: HealthState) -> Router {
    // `get` answers `HEAD` too, with the same status and no body.
    Router::new()
        .route("/api/health", get(live))
        .route("/api/health/ready", get(ready))
        .with_state(state)
}

/// The two health routes over `db`. [`api_router`] already includes them;
/// public so the PostgreSQL smoke test can call them on their own.
pub fn health_router(db: Db) -> Router {
    health_routes(HealthState::new(db))
}
