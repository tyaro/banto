//! `/api/sessions` (Issue #1363): the administrator's list of the sessions
//! this server holds, and ending one of them. Ending every session of an
//! account is `POST /api/users/{id}/end-sessions`, next to the other account
//! writes (`users_router`).

use super::*;
use crate::RevokedSession;

/// The resource name of the session list in the audit log and in the role
/// guard's `denied` rows.
pub const SESSIONS_RESOURCE: &str = "sessions";

/// The audit row of one ended session (Issue #1363): action `revoke` on
/// [`SESSIONS_RESOURCE`], detail `{ username, kind, startedAt }`. The REST
/// route and the Tauri `sessions_revoke` both record exactly this
/// (conventions §1). Neither the address nor any token is in it.
pub fn session_revoke_audit(revoked: &RevokedSession) -> (&'static str, serde_json::Value) {
    (
        "revoke",
        json!({
            "username": revoked.username,
            "kind": revoked.kind,
            "startedAt": revoked.started_at,
        }),
    )
}

#[derive(Clone)]
struct SessionsState {
    auth: AuthState,
    audit: AuditLogService,
}

/// `GET /api/sessions` -> [`crate::SessionList`]. Not audited (reading the
/// list changes nothing), never cached: it names who is logged in from where.
async fn sessions_list(
    State(state): State<SessionsState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let list = state.auth.list_sessions(bearer_token(&headers)).await?;
    Ok((
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(list),
    )
        .into_response())
}

/// `DELETE /api/sessions/{id}` -> `204`. `404` when no live session has the
/// id; the caller's own session and a grant session are refused
/// ([`AuthState::revoke_session`]). The audit row is written after the
/// session ended; a failed audit write does not bring the session back.
async fn sessions_revoke(
    State(state): State<SessionsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let revoked = state.auth.revoke_session(&id, bearer_token(&headers))?;
    let (action, detail) = session_revoke_audit(&revoked);
    record_write(
        &state.audit,
        &actor,
        action,
        SESSIONS_RESOURCE,
        None,
        Some(detail),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

/// `/api/sessions/*` (Issue #1363), `admin` only - guarded like
/// `users_router` (`require_auth`, then the role floor, whose refusals are
/// recorded as `denied` on [`SESSIONS_RESOURCE`]). The sessions are the ones
/// `auth` holds: this server process only.
///
/// A joining app (ADR-0042) may mount it too: the list and the single
/// revocation act on the sessions of that app. Ending every session of an
/// account is the issuer's (`users_router`).
pub fn sessions_router(audit: AuditLogService, auth: AuthState) -> Router {
    Router::new()
        .route("/api/sessions", get(sessions_list))
        .route("/api/sessions/{id}", axum::routing::delete(sessions_revoke))
        .with_state(SessionsState {
            auth: auth.clone(),
            audit: audit.clone(),
        })
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource: SESSIONS_RESOURCE,
                audit,
            },
            require_role_at_least,
        ))
        .layer(middleware::from_fn_with_state(auth, require_auth))
}
