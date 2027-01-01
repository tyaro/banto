//! `/api/comments*` (Issue #1365, docs/design/record-comments-design.md
//! §4.3). Every decision past the role floor is
//! `crate::comment_wiring`'s, which the Tauri `comments_*` commands call too
//! (conventions §1; `pnpm verify:architecture`, rule `comment-guard`).
//!
//! Paths are spelled out instead of relying on `use super::*`: a
//! `pnpm scaffold` preset prunes the imports of `rest/mod.rs`.

use std::str::FromStr;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{middleware, Json, Router};
use banto_core::BantoError;
use banto_server::routes::{
    recheck_role_at_least_with_permissions, require_role_at_least, AuditActor, RoleGuard,
};
use banto_server::{
    require_auth, ApiError, AuthState, AuthenticatedSession, GrantKind, ServerEvent,
};
use tokio::sync::broadcast;

use crate::audit::AuditLogService;
use crate::comment_wiring::{
    answer_conflict, create_comment, delete_comment, list_comments, update_comment, CommentCaller,
    CommentPageView, CommentParents, CommentRefusal, CommentView, CommentsService,
};
use crate::users::{Role, SessionPermissions};

/// Cap of a comment write's body. A comment is at most
/// `banto_comments::MAX_COMMENT_CHARS` characters, a few KiB even when every
/// one is escaped; the service refuses a longer text by its length.
const COMMENT_BODY_LIMIT_BYTES: usize = 64 * 1024;

#[derive(Clone)]
struct CommentsState {
    comments: CommentsService,
    parents: CommentParents,
    audit: AuditLogService,
    auth: AuthState,
    events: broadcast::Sender<ServerEvent>,
}

/// The per-user permissions `require_auth` read for this request; `None`
/// (a router assembled without them) is a session that holds none.
type RequestPermissions = Option<axum::Extension<SessionPermissions>>;

static NO_PERMISSIONS: std::sync::LazyLock<SessionPermissions> =
    std::sync::LazyLock::new(SessionPermissions::none);

/// The caller the rules of `crate::comment_wiring` judge: the session
/// `require_auth` validated for this request, its audit actor and its
/// per-user permissions. The ONE place this path builds a `CommentCaller`
/// (`comment-guard`).
///
/// `uid` is the audit actor's, so "who wrote this" follows the one
/// attribution rule (`AuditActor::attribute`): an account's `account_uid`,
/// nothing for a grant or the built-in `admin`. Nothing of the request's
/// body, query or headers is read. Viewer-public is the session's grant
/// kind, not its id or name (conventions §10).
fn comment_caller<'a>(
    session: &'a AuthenticatedSession,
    actor: &'a AuditActor,
    permissions: &'a RequestPermissions,
) -> Result<CommentCaller<'a>, BantoError> {
    let role = Role::from_str(&session.identity.role).map_err(|_| BantoError::Forbidden)?;
    Ok(CommentCaller {
        username: &session.identity.id,
        name: &session.identity.name,
        role,
        permissions: permissions.as_ref().map_or(&NO_PERMISSIONS, |held| &held.0),
        uid: actor.uid.as_deref(),
        public_viewer: session
            .grant
            .as_ref()
            .is_some_and(|kind| kind.as_str() == GrantKind::PUBLIC_VIEWER),
    })
}

/// A refused write: the `denied` entry when a rule refused the caller, then
/// the error. Nothing of the error is recorded (a conflict carries the text).
async fn refused(state: &CommentsState, actor: &AuditActor, refusal: CommentRefusal) -> ApiError {
    if let Some(detail) = refusal.denied {
        banto_server::routes::record_denied_as(
            &state.audit,
            actor,
            "rest",
            "comments",
            Some(detail),
        )
        .await;
    }
    refusal.error.into()
}

/// [`refused`] for a write to the stored comment `id`. A conflict is answered
/// by the session and the permissions as of NOW: the ones of `require_auth`
/// are older than the write, which may have waited, and its answer carries
/// the text (`comment_wiring::answer_conflict`).
async fn refused_write(
    state: &CommentsState,
    headers: &HeaderMap,
    actor: &AuditActor,
    method: &str,
    id: i64,
    mut refusal: CommentRefusal,
) -> ApiError {
    let Some(conflict) = refusal.conflict.take() else {
        return refused(state, actor, refusal).await;
    };
    let (session, permissions) = match recheck_role_at_least_with_permissions(
        &state.auth,
        &state.audit,
        headers,
        Role::Editor,
        "comments",
        serde_json::json!({ "method": method, "path": format!("/api/comments/{id}") }),
    )
    .await
    {
        Ok(now) => now,
        Err(err) => return err.into(),
    };
    let actor = state.auth.audit_actor(&session);
    let permissions = Some(axum::Extension(permissions));
    let caller = match comment_caller(&session, &actor, &permissions) {
        Ok(caller) => caller,
        Err(err) => return err.into(),
    };
    let answer = answer_conflict(&state.comments, &state.parents, &caller, conflict).await;
    refused(state, &actor, answer).await
}

async fn written(
    state: &CommentsState,
    actor: &AuditActor,
    action: &str,
    id: i64,
    detail: serde_json::Value,
) {
    banto_server::routes::record_write(
        &state.audit,
        actor,
        action,
        "comments",
        Some(&id.to_string()),
        Some(detail),
    )
    .await;
    // The name of the resource only: no parent, no text.
    let _ = state.events.send(ServerEvent::ResourceChanged {
        resource: "comments".to_string(),
    });
}

// A malformed query answers the usual `ErrorBody` (`bad_request`), not
// axum's plain text (like `items_delete`). Unknown fields of a query or a
// body are ignored, so a `uid` a client adds is never read.
fn bad_query(err: QueryRejection) -> BantoError {
    BantoError::BadRequest(err.body_text())
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommentsListQuery {
    resource: String,
    resource_id: String,
    before: Option<i64>,
}

async fn comments_list(
    State(state): State<CommentsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    permissions: RequestPermissions,
    query: Result<Query<CommentsListQuery>, QueryRejection>,
) -> Result<Json<CommentPageView>, ApiError> {
    let Query(query) = query.map_err(bad_query)?;
    let caller = comment_caller(&session, &actor, &permissions)?;
    Ok(Json(
        list_comments(
            &state.comments,
            &state.parents,
            &caller,
            &query.resource,
            &query.resource_id,
            query.before,
        )
        .await?,
    ))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommentCreateBody {
    resource: String,
    resource_id: String,
    body: String,
}

async fn comments_create(
    State(state): State<CommentsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    permissions: RequestPermissions,
    Json(input): Json<CommentCreateBody>,
) -> Result<Json<CommentView>, ApiError> {
    let caller = comment_caller(&session, &actor, &permissions)?;
    let done = match create_comment(
        &state.comments,
        &state.parents,
        &caller,
        &input.resource,
        &input.resource_id,
        &input.body,
    )
    .await
    {
        Ok(done) => done,
        Err(refusal) => return Err(refused(&state, &actor, refusal).await),
    };
    written(
        &state,
        &actor,
        "create",
        done.comment.comment.id,
        done.detail,
    )
    .await;
    Ok(Json(done.comment))
}

#[derive(serde::Deserialize)]
struct CommentUpdateBody {
    version: i64,
    body: String,
}

async fn comments_update(
    State(state): State<CommentsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    permissions: RequestPermissions,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(input): Json<CommentUpdateBody>,
) -> Result<Json<CommentView>, ApiError> {
    let caller = comment_caller(&session, &actor, &permissions)?;
    let done = match update_comment(
        &state.comments,
        &state.parents,
        &caller,
        id,
        input.version,
        &input.body,
    )
    .await
    {
        Ok(done) => done,
        Err(refusal) => {
            return Err(refused_write(&state, &headers, &actor, "PUT", id, refusal).await)
        }
    };
    written(&state, &actor, "update", id, done.detail).await;
    Ok(Json(done.comment))
}

#[derive(serde::Deserialize)]
struct CommentDeleteQuery {
    version: i64,
}

async fn comments_delete(
    State(state): State<CommentsState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    permissions: RequestPermissions,
    headers: HeaderMap,
    Path(id): Path<i64>,
    query: Result<Query<CommentDeleteQuery>, QueryRejection>,
) -> Result<StatusCode, ApiError> {
    let Query(query) = query.map_err(bad_query)?;
    let caller = comment_caller(&session, &actor, &permissions)?;
    let detail =
        match delete_comment(&state.comments, &state.parents, &caller, id, query.version).await {
            Ok(detail) => detail,
            Err(refusal) => {
                return Err(refused_write(&state, &headers, &actor, "DELETE", id, refusal).await)
            }
        };
    written(&state, &actor, "delete", id, detail).await;
    Ok(StatusCode::NO_CONTENT)
}

/// The read: `viewer` and up (`require_auth` only). No machine token.
fn comments_read_router(state: CommentsState, auth: AuthState) -> Router {
    Router::new()
        .route("/api/comments", get(comments_list))
        .with_state(state)
        .layer(middleware::from_fn_with_state(auth, require_auth))
}

/// The writes: `editor` and up. Bodies stay far under 2 MiB, so they are
/// whole before the guards run and need no second role check (conventions
/// §1).
fn comments_write_router(state: CommentsState, audit: AuditLogService, auth: AuthState) -> Router {
    Router::new()
        .route("/api/comments", axum::routing::post(comments_create))
        .route(
            "/api/comments/{id}",
            axum::routing::put(comments_update).delete(comments_delete),
        )
        .with_state(state)
        .layer(axum::extract::DefaultBodyLimit::max(
            COMMENT_BODY_LIMIT_BYTES,
        ))
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Editor,
                resource: "comments",
                audit,
            },
            require_role_at_least,
        ))
        .layer(middleware::from_fn_with_state(auth, require_auth))
}

pub(super) fn comments_router(
    comments: CommentsService,
    parents: CommentParents,
    audit: AuditLogService,
    auth: AuthState,
    events: broadcast::Sender<ServerEvent>,
) -> Router {
    let state = CommentsState {
        comments,
        parents,
        audit: audit.clone(),
        auth: auth.clone(),
        events,
    };
    comments_read_router(state.clone(), auth.clone())
        .merge(comments_write_router(state, audit, auth))
}
