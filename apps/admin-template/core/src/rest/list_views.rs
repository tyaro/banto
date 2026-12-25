//! `/api/list-views/{resource}` (Issue #1312): the saved views of a list that
//! everyone shares. Reading takes any session (a grant such as public viewing
//! included); writing takes `admin`. A machine token reaches neither.
//!
//! The read is the same for every resource. **A derived app that limits who may
//! read a resource must add its own check to [`list_views_get`]** (and to the
//! desktop's `list_views_get`): view names and filter values are data about
//! the records.

use axum::extract::{Path, State};
use axum::http::header;
use axum::middleware;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use axum::{Extension, Json, Router};
use banto_server::routes::{record_write, require_role_at_least, AuditActor, RoleGuard};
use banto_server::{require_auth, ApiError, AuthState};
use serde::Deserialize;

use crate::audit::AuditLogService;
use crate::settings::SettingsService;
use crate::users::Role;

const RESOURCE: &str = "list_views";

#[derive(Clone)]
struct ListViewsState {
    settings: SettingsService,
    audit: AuditLogService,
}

#[derive(Deserialize)]
struct ListViewsSetRequest {
    value: String,
    #[serde(rename = "ifRevision")]
    if_revision: String,
}

async fn list_views_get(
    State(state): State<ListViewsState>,
    Path(resource): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let views = state.settings.shared_views_get(&resource).await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(views)))
}

async fn list_views_set(
    State(state): State<ListViewsState>,
    Extension(actor): Extension<AuditActor>,
    Path(resource): Path<String>,
    Json(body): Json<ListViewsSetRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let saved = state
        .settings
        .shared_views_set(&resource, &body.value, &body.if_revision)
        .await?;
    if let Some(detail) = saved.audit_detail {
        record_write(
            &state.audit,
            &actor,
            "update",
            RESOURCE,
            Some(&resource),
            Some(detail),
        )
        .await;
    }
    Ok(Json(saved.current))
}

// The two floors are two functions: `verify:architecture` rule 8 reads one
// floor per `*_router` function body.
fn list_views_read_router(state: ListViewsState, auth: AuthState) -> Router {
    Router::new()
        .route("/api/list-views/{resource}", get(list_views_get))
        .with_state(state)
        .layer(middleware::from_fn_with_state(auth, require_auth))
}

fn list_views_write_router(state: ListViewsState, auth: AuthState) -> Router {
    let audit = state.audit.clone();
    Router::new()
        .route("/api/list-views/{resource}", put(list_views_set))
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

pub fn list_views_router(
    settings: SettingsService,
    audit: AuditLogService,
    auth: AuthState,
) -> Router {
    let state = ListViewsState { settings, audit };
    list_views_read_router(state.clone(), auth.clone()).merge(list_views_write_router(state, auth))
}
