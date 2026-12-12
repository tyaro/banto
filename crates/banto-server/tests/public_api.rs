//! Pins the parts of `banto-server`'s API that derived apps depend on, from
//! OUTSIDE the crate (an integration test is compiled as a separate crate).
//!
//! A unit test inside `src/` still compiles if an item is narrowed from `pub`
//! back to `pub(crate)`; this file does not. Each function here is
//! compile-only - it is never called - so it pins visibility and signature,
//! not behaviour (behaviour is covered by the unit tests in `src/auth/tests.rs`).

#![allow(dead_code)]

use banto_core::BantoError;
use banto_server::{AuthState, AuthenticatedSession};

/// Issue #1212: downstream Tauri commands use the same check as the REST identity handler.
#[cfg(feature = "identity")]
async fn linked_session_is_public(
    auth: &AuthState,
    token: &str,
) -> Option<
    Result<Option<banto_server::identity::LinkedSession>, banto_server::identity::ExternalRefusal>,
> {
    auth.authenticate_external_with_link(token).await
}

/// Issue #239: `AuthState::revalidate` is public so a derived app's own
/// long-lived stream (banto-industrial#430) can re-check a session without
/// sliding its idle window. Reverting it to `pub(crate)` must fail this
/// test's compilation.
async fn revalidate_is_public(
    auth: &AuthState,
    token: &str,
) -> Result<Option<AuthenticatedSession>, BantoError> {
    auth.revalidate(token).await
}

/// banto-industrial#505: a derived app's desktop shell that navigates its
/// Tauri webview to this server's HTTP UI widens `connect-src` with Tauri IPC
/// for loopback peers only, and its tests compare the window CSP against
/// `content_security_policy()`. Narrowing any of these must fail compilation.
fn security_headers_connect_src_api_is_public(router: axum::Router) -> axum::Router {
    use banto_server::{
        request_from_loopback_peer, with_security_headers_using, InvalidCspSource, SecurityHeaders,
        CONTENT_SECURITY_POLICY, TAURI_IPC_CONNECT_SRC,
    };
    let _: &str = CONTENT_SECURITY_POLICY;
    let config: Result<SecurityHeaders, InvalidCspSource> =
        SecurityHeaders::new().extra_connect_src(TAURI_IPC_CONNECT_SRC);
    let config = config
        .expect("static sources are valid")
        .extra_connect_src_when(request_from_loopback_peer);
    let _: String = config.content_security_policy();
    with_security_headers_using(router, config)
}

/// banto-industrial#505 follow-up (2026-10-06): the recommended selector also
/// requires a loopback request authority, so LAN viewers behind a
/// `Host`-preserving same-host reverse proxy keep the strict policy.
fn security_headers_loopback_local_selector_is_public(router: axum::Router) -> axum::Router {
    use banto_server::{
        request_is_loopback_local, with_security_headers_using, SecurityHeaders,
        TAURI_IPC_CONNECT_SRC,
    };
    let _: fn(&axum::extract::Request) -> bool = request_is_loopback_local;
    let config = SecurityHeaders::new()
        .extra_connect_src(TAURI_IPC_CONNECT_SRC)
        .expect("static sources are valid")
        .extra_connect_src_when(request_is_loopback_local);
    with_security_headers_using(router, config)
}

/// Issue #793 / ADR-0035: a caller that stops a listener and starts another
/// one (a derived app's own settings apply) has to see whether writes were
/// left running, wait for them, and tell which way the change moves the
/// exposure. Narrowing any of these must fail compilation.
async fn stop_outcome_and_exposure_api_is_public(server: banto_server::RunningServer) -> bool {
    use banto_server::{
        restoring_previous_stays_within, RemainingWrites, ServerExposure, StopOutcome,
        DETACHED_WRITES_STOP_TIMEOUT,
    };
    let outcome: StopOutcome = server
        .stop_waiting_writes_for(DETACHED_WRITES_STOP_TIMEOUT)
        .await;
    let remaining: Option<RemainingWrites> = outcome.remaining();
    if let Some(remaining) = remaining {
        let _: usize = remaining.count();
        let _: Vec<String> = remaining.operations();
        let _: bool = remaining.is_finished();
        let _: bool = remaining.wait(DETACHED_WRITES_STOP_TIMEOUT).await;
    }
    let requested = ServerExposure {
        listening: true,
        bind: "127.0.0.1".to_string(),
        viewer_public: false,
    };
    restoring_previous_stays_within(&ServerExposure::closed(), &requested)
}

/// Issue #980: both bounds of a stop - the wait for connections and the wait
/// for writes - are the caller's to choose, for one listener and for several.
async fn stop_with_both_bounds_is_public(server: banto_server::RunningServer) {
    use banto_server::{RunningServer, StopOutcome};
    let short = std::time::Duration::from_millis(300);
    let _: StopOutcome = server.stop_within(short, short).await;
    let _: Vec<StopOutcome> = RunningServer::stop_all_within(Vec::new(), short, short).await;
}

/// Issue #947 (ADR-0035 §9): a derived app serves a listener of its own (a
/// TLS listener) through the same `serve`, on the budget of its plain
/// listener, and stops them together.
async fn serving_a_listener_of_the_apps_own_is_public<L>(
    listener: L,
    plain: banto_server::RunningServer,
    router: axum::Router,
) -> Result<Vec<banto_server::StopOutcome>, BantoError>
where
    L: axum::serve::Listener<Addr = std::net::SocketAddr>,
{
    let bound: banto_server::BoundServer<L> = banto_server::BoundServer::from_listener(listener)?;
    let _: std::net::SocketAddr = bound.local_addr();
    let own: banto_server::RunningServer =
        bound.with_write_budget(plain.write_budget()).serve(router);
    // A revocation watcher asks for the stop from a plain thread; the owner
    // finishes it.
    let handle: banto_server::StopHandle = own.stop_handle();
    let watcher = handle.clone();
    std::thread::spawn(move || watcher.request_stop());
    let _: bool = handle.is_stop_requested();
    let _: bool = own.is_serving();
    Ok(banto_server::RunningServer::stop_all([plain, own]).await)
}

/// Issue #981 (ADR-0035 §9): an app that rebuilds a listener keeps one
/// ledger over the generations and makes its final stop through it.
async fn write_ledger_api_is_public(
    plain: banto_server::BoundServer,
    old: &banto_server::RunningServer,
    router: axum::Router,
) -> usize {
    use banto_server::{LedgerOutcome, StopOutcome, WriteBudget, WriteLedger};
    let _: WriteLedger = WriteLedger::from_budget(old.write_budget());
    let ledger: WriteLedger = WriteLedger::new();
    let _: WriteBudget = ledger.budget();
    let server: banto_server::RunningServer = plain.with_write_ledger(&ledger).serve(router);
    // Any thread may begin the stop of everything.
    let closer = ledger.clone();
    std::thread::spawn(move || closer.close_all());
    let _: bool = ledger.is_closed();
    let deadline: tokio::time::Instant =
        tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    let outcome: LedgerOutcome = ledger.stop_all_until([server], deadline).await;
    let _: &Vec<StopOutcome> = &outcome.servers;
    let _: &Vec<String> = &outcome.remaining;
    outcome.running
}

/// ADR-0035 §7: an app that replaces its listener shares one write budget
/// over the generations.
fn write_budget_api_is_public(
    old: &banto_server::RunningServer,
    bound: banto_server::BoundServer,
) -> banto_server::BoundServer {
    let budget: banto_server::WriteBudget = old.write_budget();
    let _: usize = budget.running();
    let _: usize = banto_server::MAX_DETACHED_WRITES;
    bound.with_write_budget(budget)
}

/// Issue #935 (design `docs/design/sse-stream-design.md` §4.3): the
/// foundation of an app's own SSE stream. A derived app's handler takes an
/// `SseContext`, sets its conditions, and returns `sse_response`; the frames
/// come from a `watch` or a `broadcast`. Narrowing or re-shaping any of
/// these must fail compilation - in particular `sse_response` takes NO
/// `AuthState` (the context carries the one that authorized the request).
async fn sse_foundation_api_is_public(
    context: banto_server::SseContext,
    values: tokio::sync::watch::Receiver<Vec<f64>>,
    alarms: tokio::sync::broadcast::Receiver<String>,
    permission: banto_admin_services::permissions::PermissionKey,
) -> axum::response::Response {
    use banto_server::sse::{REVALIDATE_INTERVAL, REVALIDATE_TIMEOUT};
    use banto_server::{
        broadcast_frames, sse_response, watch_frames, InvalidSseEventName, SessionPermissions,
        SseContext, SseFrame,
    };
    use futures_util::{Stream, StreamExt};

    // The constants stay reachable on their pre-#935 path too.
    let _: std::time::Duration = REVALIDATE_INTERVAL;
    let _: std::time::Duration = banto_server::events::REVALIDATE_INTERVAL;
    let _: std::time::Duration = REVALIDATE_TIMEOUT;
    let _: std::time::Duration = banto_server::events::REVALIDATE_TIMEOUT;

    let json: Result<SseFrame, serde_json::Error> = SseFrame::json(&[1.0, 2.0]);
    let named: Result<SseFrame, InvalidSseEventName> = SseFrame::text("line").event("note");
    if let Err(InvalidSseEventName { name, reason }) = &named {
        let _: (&String, &&'static str) = (name, reason);
    }
    let _: bool = json.ok() == named.clone().ok();

    // `T` needs no `Clone` for a `watch`; the closures are `FnMut`.
    struct NotClone(f64);
    let (_tx, not_clone) = tokio::sync::watch::channel(NotClone(0.0));
    let mut sent = 0usize;
    let _ = watch_frames(not_clone, move |value: &NotClone| {
        sent += 1;
        SseFrame::json(&(value.0, sent)).ok()
    });

    fn is_send_stream<S: Stream<Item = SseFrame> + Send + 'static>(stream: S) -> S {
        stream
    }
    let values = is_send_stream(watch_frames(values, |values| {
        SseFrame::json(values).ok()?.event("values").ok()
    }));
    let alarms = is_send_stream(broadcast_frames(alarms, |alarm: &String| {
        SseFrame::text(alarm.as_str()).event("alarm").ok()
    }));

    let context: SseContext = context
        .counted_as_client()
        .require_permission(permission)
        .reauthorize_with(
            |session: &AuthenticatedSession, permissions: &SessionPermissions| {
                session.grant.is_none() && !permissions.is_empty()
            },
        );
    sse_response(
        context,
        futures_util::stream::select(values.boxed(), alarms.boxed()),
    )
}

/// `SseContext` is an extractor for any router state, so a handler can take
/// it next to `State<_>` / `Extension<_>`.
fn sse_context_is_an_extractor() -> axum::Router {
    async fn handler(
        context: banto_server::SseContext,
        axum::extract::State(_state): axum::extract::State<u8>,
    ) -> axum::response::Response {
        banto_server::sse_response(context, futures_util::stream::empty())
    }
    axum::Router::new()
        .route("/api/app/stream", axum::routing::get(handler))
        .with_state(0u8)
}

/// Issue #938 (design `docs/design/config-draft-publish-design.md` §4.9-§4.11,
/// T15): what an app needs to mount `/api/config/*` and to write the Tauri
/// twins. The router takes the service, the four gates, the audit log, the
/// `AuthState` and the events sender - in that order; a gate is a role floor
/// or a permission, and the fields of the access are public (the app's
/// wiring writes them out, where `verify:architecture` can read them). The
/// event and audit-detail functions are the ones the router's handlers call,
/// so a Tauri command that calls them cannot record or announce differently.
/// Narrowing or re-shaping any of these must fail compilation.
#[allow(clippy::too_many_arguments)]
fn config_drafts_api_is_public(
    service: banto_admin_services::config_drafts::ConfigDraftsService,
    audit: banto_admin_services::audit::AuditLogService,
    auth: AuthState,
    events: tokio::sync::broadcast::Sender<banto_server::ServerEvent>,
    permission: banto_admin_services::permissions::PermissionKey,
    removed: &banto_admin_services::config_drafts::ConfigLock,
    discarded: &banto_admin_services::config_drafts::ConfigDraftDiscarded,
    outcome: &banto_admin_services::config_drafts::PublishOutcome,
) -> axum::Router {
    use banto_admin_services::config_drafts::{
        discard_audit_detail, publish_audit_detail, unlock_audit_detail,
    };
    use banto_admin_services::users::Role;
    use banto_server::routes::{
        config_changed_event, config_draft_changed_event, config_drafts_router, ConfigDraftsAccess,
        ConfigDraftsGate,
    };

    let default: ConfigDraftsAccess = ConfigDraftsAccess::default();
    let _: bool = default.read == ConfigDraftsGate::Role(Role::Admin);
    let access = ConfigDraftsAccess {
        read: ConfigDraftsGate::Role(Role::Viewer),
        edit: ConfigDraftsGate::Role(Role::Editor),
        publish: ConfigDraftsGate::Permission(permission),
        unlock: default.unlock.clone(),
    };

    let _: banto_server::ServerEvent = config_changed_event("plc.line1");
    let _: banto_server::ServerEvent = config_draft_changed_event("plc.line1");
    let _: serde_json::Value = publish_audit_detail(outcome);
    let _: serde_json::Value = unlock_audit_detail(removed);
    let _: Option<serde_json::Value> = discard_audit_detail(discarded);
    let _: Option<i64> = discarded.discarded_base_version;
    // The page size both paths use when `limit` is left out.
    let _: u32 = banto_server::routes::DEFAULT_CONFIG_HISTORY_PAGE;

    config_drafts_router(service, access, audit, auth, events)
}

/// ADR-0042 (Issue #1195 stage B3): a joining app builds its `AuthState` from
/// `banto_server::identity`. Narrowing any of these must fail compilation
/// (feature `identity` only).
#[cfg(feature = "identity")]
fn joiner_role_api_is_public(
    config: banto_server::identity::JoinerConfig,
    transport: banto_server::identity::IssuerTransport,
) -> AuthState {
    use banto_server::identity::{IssuerReply, IssuerRequest, JoinerRole};
    let role = JoinerRole::open(config, move |request: IssuerRequest| transport(request));
    let _: fn(IssuerReply) = |_| {};
    let _ = banto_server::SessionValidation::External(role.clone());
    role.auth_state()
}
