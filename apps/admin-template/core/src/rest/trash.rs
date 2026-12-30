//! `/api/trash/*` (Issue #1361, docs/design/trash-design.md section 5): the
//! trash's own routes. Putting a row in and restoring it are the resource's
//! routes (`DELETE /api/items/{id}`, `POST /api/items/restore`); these are
//! what is the same for every resource. The rules are
//! [`crate::trash_wiring::TrashWiring`]'s, shared with the Tauri commands
//! `trash_resources`, `trash_list` and `trash_purge` (conventions section 1).
//!
//! No route here takes a machine token: both routers use `require_auth`
//! alone, so a token is answered `401`.
//!
//! Paths are spelled out instead of `use super::*`: this file is in every
//! `pnpm scaffold` preset, and a preset prunes the imports of `rest/mod.rs`.

use axum::extract::State;
use axum::middleware;
use axum::routing::{get, post};
use axum::{Json, Router};
use banto_core::{ListParams, ListResult};
use banto_server::routes::{record_write, require_role_at_least, AuditActor, RoleGuard};
use banto_server::{require_auth, ApiError, AuthState};

use crate::audit::AuditLogService;
use crate::trash_wiring::{
    PurgeRequest, PurgeResult, TrashListRow, TrashResources, TrashWiring, RESOURCE,
};
use crate::users::Role;

/// `GET /api/trash/resources`: which resources' deletes go to the trash, for
/// any signed-in role (a screen decides from it whether to offer "undo").
/// A read: not audited.
///
/// The answer also carries the header a single delete reports its trash id in,
/// with `0` (never a real id). A client that cannot read it here - a
/// cross-origin page it is not exposed to, a proxy that drops it - could not
/// read a delete's either, so it knows BEFORE a delete that it cannot offer
/// "undo", and keeps its confirmation.
async fn trash_resources(State(trash): State<TrashWiring>) -> impl axum::response::IntoResponse {
    let probe = (
        axum::http::HeaderName::from_static(crate::trash_wiring::TRASH_ID_HEADER),
        "0",
    );
    let body: Json<TrashResources> = Json(trash.resources());
    ([probe], body)
}

#[derive(Clone)]
struct TrashAdminState {
    trash: TrashWiring,
    audit: AuditLogService,
}

/// `POST /api/trash/list`: the trash, `admin` only (the names are other
/// people's deleted records). Body `ListParams`, answer `{ rows, totalCount }`
/// of [`TrashListRow`] - never a copy. A clean-up runs first. Not audited.
async fn trash_list(
    State(state): State<TrashAdminState>,
    Json(params): Json<ListParams>,
) -> Result<Json<ListResult<TrashListRow>>, ApiError> {
    Ok(Json(state.trash.list(params).await?))
}

/// `POST /api/trash/purge`: remove rows for good, `admin` only. Body
/// `{ trashIds }` (1 to [`crate::trash_wiring::MAX_PURGE_ROWS`]), answer
/// `{ purged, attachmentsPending }`.
///
/// - `400`: no id, too many, or an id twice.
/// - `404` (`resource: "trash"`): an id that is not in the trash.
///
/// On those nothing is removed and nothing is audited. A success writes ONE
/// `action: "purge"` entry for the request (record ids and counts only).
async fn trash_purge(
    State(state): State<TrashAdminState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Json(request): Json<PurgeRequest>,
) -> Result<Json<PurgeResult>, ApiError> {
    let purged = state.trash.purge(&request.trash_ids).await?;
    record_write(
        &state.audit,
        &actor,
        "purge",
        purged.audit_entity(),
        purged.audit_entity_id(),
        Some(purged.audit_detail()),
    )
    .await;
    Ok(Json(purged.result))
}

/// The read every signed-in role may make (`require_auth` alone = `viewer`
/// and up).
fn trash_read_router(trash: TrashWiring, auth: AuthState) -> Router {
    Router::new()
        .route("/api/trash/resources", get(trash_resources))
        .with_state(trash)
        .layer(middleware::from_fn_with_state(auth, require_auth))
}

/// The list and the purge: `admin` only. `require_auth` runs first, then the
/// role floor (layers run from the last one added); a refusal is audited as
/// `denied` under the resource `trash`.
fn trash_admin_router(trash: TrashWiring, audit: AuditLogService, auth: AuthState) -> Router {
    let state = TrashAdminState {
        trash,
        audit: audit.clone(),
    };
    Router::new()
        .route("/api/trash/list", post(trash_list))
        .route("/api/trash/purge", post(trash_purge))
        .with_state(state)
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource: RESOURCE,
                audit,
            },
            require_role_at_least,
        ))
        .layer(middleware::from_fn_with_state(auth, require_auth))
}

/// `/api/trash/*`, without the CSRF layer (`super::trash_api_router` adds it).
pub(super) fn trash_router(trash: TrashWiring, audit: AuditLogService, auth: AuthState) -> Router {
    trash_read_router(trash.clone(), auth.clone()).merge(trash_admin_router(trash, audit, auth))
}
