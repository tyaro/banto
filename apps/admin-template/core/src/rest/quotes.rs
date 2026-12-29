//! REST routes of the `quotes` resource (`/api/quotes/*`, Issue #1360 - the
//! line-items sample): the LAN-browser twin of `src-tauri`'s `quotes_*`
//! commands. Reads need a session (any role); writes need `editor` and record
//! ONE audit entry per save - the header's and the lines' changes together -
//! the same as the commands (conventions section 1). `rest::resources_router`
//! mounts [`quotes_router`].
//!
//! There is no route for a single line: the lines travel with their quote
//! (`QuoteInput::lines`), so the five routes of the parent are all there is
//! to guard. Machine tokens are not accepted (`require_auth` alone).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::middleware;
use axum::routing::{get, post};
use axum::{Json, Router};
use banto_core::{ListParams, ListResult};
use banto_server::routes::{record_write, require_role_at_least, AuditActor, RoleGuard};
use banto_server::{require_auth, ApiError, AuthState};

use crate::audit::AuditLogService;
use crate::quotes::{
    quote_create_detail, quote_delete_detail, quote_update_detail, Quote, QuoteInput, QuoteSummary,
    QuotesService,
};
use crate::users::Role;

async fn quotes_list(
    State(quotes): State<QuotesService>,
    Json(params): Json<ListParams>,
) -> Result<Json<ListResult<QuoteSummary>>, ApiError> {
    Ok(Json(quotes.list(params).await?))
}

async fn quotes_get(
    State(quotes): State<QuotesService>,
    Path(id): Path<i64>,
) -> Result<Json<Quote>, ApiError> {
    Ok(Json(quotes.get(id).await?))
}

/// State of the write handlers: the service, plus the audit log
/// `record_write` writes to once the change has succeeded. The actor of the
/// entry is the snapshot `require_auth` made when it authorized the request
/// (`Extension<AuditActor>`). Reads are not audited; neither is a refused
/// write (a validation error, a conflict), which changed nothing.
#[derive(Clone)]
struct WriteState {
    quotes: QuotesService,
    audit: AuditLogService,
}

async fn quotes_create(
    State(state): State<WriteState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Json(input): Json<QuoteInput>,
) -> Result<Json<Quote>, ApiError> {
    let quote = state.quotes.create(input).await?;
    record_write(
        &state.audit,
        &actor,
        "create",
        "quotes",
        Some(&quote.id.to_string()),
        Some(quote_create_detail(&quote)),
    )
    .await;
    Ok(Json(quote))
}

async fn quotes_update(
    State(state): State<WriteState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(id): Path<i64>,
    Json(input): Json<QuoteInput>,
) -> Result<Json<Quote>, ApiError> {
    let (previous, quote) = state.quotes.update_returning_previous(id, input).await?;
    record_write(
        &state.audit,
        &actor,
        "update",
        "quotes",
        Some(&quote.id.to_string()),
        Some(quote_update_detail(&previous, &quote)),
    )
    .await;
    Ok(Json(quote))
}

/// `?version=N` of the delete: the optimistic-lock check, and REQUIRED here
/// (the service answers a `422` on `version` without it; a different stored
/// version is a `409` `conflict`). A query string, since some clients and
/// proxies drop a DELETE body.
#[derive(Debug, Default, serde::Deserialize)]
struct DeleteQuery {
    version: Option<i64>,
}

async fn quotes_delete(
    State(state): State<WriteState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(id): Path<i64>,
    query: Result<axum::extract::Query<DeleteQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<StatusCode, ApiError> {
    // A malformed `version` answers the usual `bad_request` body, not
    // axum's plain-text rejection.
    let axum::extract::Query(query) =
        query.map_err(|err| banto_core::BantoError::BadRequest(err.body_text()))?;
    let quote = state
        .quotes
        .delete_returning_previous(id, query.version)
        .await?;
    record_write(
        &state.audit,
        &actor,
        "delete",
        "quotes",
        Some(&id.to_string()),
        Some(quote_delete_detail(&quote)),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

/// Read-only routes: any authenticated role (`require_auth` alone).
fn quotes_read_router(quotes: QuotesService, auth: AuthState) -> Router {
    Router::new()
        .route("/api/quotes/list", post(quotes_list))
        .route("/api/quotes/{id}", get(quotes_get))
        .with_state(quotes)
        .layer(middleware::from_fn_with_state(auth, require_auth))
}

/// Mutating routes: `editor` and up. `require_auth` is layered last so it
/// runs first: a request needs a valid session before its role is looked at.
/// A role too low is a `403` plus a `denied` audit entry (`RoleGuard`).
fn quotes_write_router(quotes: QuotesService, audit: AuditLogService, auth: AuthState) -> Router {
    let state = WriteState {
        quotes,
        audit: audit.clone(),
    };
    Router::new()
        .route("/api/quotes", post(quotes_create))
        .route(
            "/api/quotes/{id}",
            axum::routing::put(quotes_update).delete(quotes_delete),
        )
        .with_state(state)
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Editor,
                resource: "quotes",
                audit,
            },
            require_role_at_least,
        ))
        .layer(middleware::from_fn_with_state(auth, require_auth))
}

/// `/api/quotes/*`: the read (any role) and write (`editor`+) routers merged.
pub(super) fn quotes_router(
    quotes: QuotesService,
    audit: AuditLogService,
    auth: AuthState,
) -> Router {
    quotes_read_router(quotes.clone(), auth.clone()).merge(quotes_write_router(quotes, audit, auth))
}

#[cfg(test)]
mod tests;
