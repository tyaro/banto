//! Issue #1330: `GET /api/health` / `GET /api/health/ready`.

use super::*;
use crate::rest::health::{health_routes, log_change, HealthState};
use axum::response::Response;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// A request with neither `X-Banto-Client` nor a token: what a monitoring
/// tool sends.
async fn call(router: &Router, method: &str, path: &str) -> Response {
    let request = HttpRequest::builder()
        .method(method)
        .uri(path)
        .body(Body::empty())
        .unwrap();
    router.clone().oneshot(request).await.unwrap()
}

async fn assert_answer(router: &Router, path: &str, status: StatusCode, state: &str) {
    let response = call(router, "GET", path).await;
    assert_eq!(response.status(), status, "{path}");
    assert_eq!(response.headers()["cache-control"], "no-store", "{path}");
    // The whole body: the state and nothing else (no version, path or error).
    assert_eq!(body_json(response).await, json!({ "status": state }));
}

/// Every connection of the pool, so that the next query has to wait.
async fn exhaust(db: &banto_storage::Db) -> Vec<sqlx::pool::PoolConnection<sqlx::Sqlite>> {
    let pool = db.as_sqlite().expect("sqlite pool");
    let mut held = Vec::new();
    for _ in 0..pool.options().get_max_connections() {
        held.push(pool.acquire().await.expect("acquire"));
    }
    held
}

#[tokio::test]
async fn health_answers_without_a_header_or_a_session() {
    let (router, _token) = router_with_token().await;
    for path in ["/api/health", "/api/health/ready"] {
        assert_answer(&router, path, StatusCode::OK, "ok").await;
        let head = call(&router, "HEAD", path).await;
        assert_eq!(head.status(), StatusCode::OK, "HEAD {path}");
        assert_eq!(head.headers()["cache-control"], "no-store");
        let body = axum::body::to_bytes(head.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(body.is_empty(), "HEAD {path}");
    }
    // The exception is these two only.
    let other = call(&router, "GET", "/api/auth/status").await;
    assert_eq!(other.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_database_that_is_gone_fails_readiness_only() {
    let pool = migrate_memory().await.expect("migrate_memory");
    let (router, _token) = router_with_token_over(pool.clone()).await;
    pool.as_sqlite().expect("sqlite pool").close().await;

    assert_answer(&router, "/api/health", StatusCode::OK, "ok").await;
    assert_answer(
        &router,
        "/api/health/ready",
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
    )
    .await;
    let head = call(&router, "HEAD", "/api/health/ready").await;
    assert_eq!(head.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn readiness_gives_up_in_two_seconds_when_the_pool_is_full() {
    let db = migrate_memory().await.expect("migrate_memory");
    let state = HealthState::new(db.clone());
    let router = health_routes(state.clone());
    let _held = exhaust(&db).await;
    // From here the clock jumps to the next timer instead of waiting.
    tokio::time::pause();

    // A client that hangs up early does not cancel the query...
    let early = tokio::time::timeout(
        Duration::from_millis(100),
        call(&router, "GET", "/api/health/ready"),
    )
    .await;
    assert!(early.is_err());

    // ...so the next one waits for that same query, not for a new one.
    let started = tokio::time::Instant::now();
    assert_answer(
        &router,
        "/api/health/ready",
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
    )
    .await;
    assert!(started.elapsed() <= Duration::from_secs(2));
    assert_eq!(state.queries.load(Ordering::SeqCst), 1);
}

/// A failure is reused for a second too, and does not outlive the recovery.
#[tokio::test]
async fn readiness_recovers_with_the_database() {
    let db = migrate_memory().await.expect("migrate_memory");
    let state = HealthState::new(db.clone());
    let router = health_routes(state.clone());
    let held = exhaust(&db).await;
    tokio::time::pause();
    for _ in 0..5 {
        assert_answer(
            &router,
            "/api/health/ready",
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
        )
        .await;
    }
    assert_eq!(state.queries.load(Ordering::SeqCst), 1);

    tokio::time::advance(Duration::from_millis(1100)).await;
    tokio::time::resume();
    drop(held);
    assert_answer(&router, "/api/health/ready", StatusCode::OK, "ok").await;
    assert_eq!(state.queries.load(Ordering::SeqCst), 2);
}

/// `ready` logs after it kept the result, so this is all a lost stderr can do.
#[test]
fn a_log_that_cannot_be_written_is_ignored() {
    struct Gone;
    impl std::io::Write for Gone {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
    }
    log_change(Gone, false);
    log_change(Gone, true);
}

#[tokio::test]
async fn readiness_requests_share_one_query_for_a_second() {
    let db = migrate_memory().await.expect("migrate_memory");
    let state = HealthState::new(db);
    let router = health_routes(state.clone());

    let mut requests = tokio::task::JoinSet::new();
    for _ in 0..20 {
        let router = router.clone();
        requests.spawn(async move { call(&router, "GET", "/api/health/ready").await.status() });
    }
    while let Some(status) = requests.join_next().await {
        assert_eq!(status.unwrap(), StatusCode::OK);
    }
    assert_answer(&router, "/api/health/ready", StatusCode::OK, "ok").await;
    assert_eq!(state.queries.load(Ordering::SeqCst), 1);

    tokio::time::pause();
    tokio::time::advance(Duration::from_millis(1100)).await;
    tokio::time::resume();
    assert_answer(&router, "/api/health/ready", StatusCode::OK, "ok").await;
    assert_eq!(state.queries.load(Ordering::SeqCst), 2);
}
