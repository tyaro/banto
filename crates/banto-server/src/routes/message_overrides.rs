//! `/api/message-overrides*` (Issue #1266, ADR-0044 decision 6): the screen
//! texts an admin replaced at run time.
//!
//! | Route | Who | Audit |
//! |-------|-----|-------|
//! | `GET /api/message-overrides` | anyone, no session (the login screen reads it, like `/api/login-notice`) | - |
//! | `GET /api/message-overrides/rows` | admin | - (a read) |
//! | `PUT /api/message-overrides` | admin | `update` |
//! | `DELETE /api/message-overrides/locales/{locale}/keys/{key}` | admin | `delete`, when a row was removed |
//! | `DELETE /api/message-overrides/locales/{locale}` | admin | `delete`, when rows were removed |
//!
//! The audit rows are `resource: "message_overrides"` with
//! `message_overrides_audit_detail` as the detail (locale, key and both
//! texts per change, bounded). `entity_id` is `<locale>/<key>` for one text,
//! `<locale>` for a locale's reset, none for a save (it may span locales).
//!
//! The public answer is `Cache-Control: no-store`: an override that was
//! reset must not come back from a cache in between (ADR-0044 decision 4 -
//! the screen keeps its own copy and replaces it on every successful read).
//! The texts are public by design; the edit screen says so.
//!
//! The Tauri twins are `message_overrides_*` in the app's `src-tauri`
//! (conventions §1: same floor, same audit rows, `origin` aside).

use super::*;
use axum::extract::rejection::JsonRejection;
use axum::http::header;
use axum::routing::{delete, put};
use axum::Extension;
use banto_admin_services::message_overrides::{
    message_overrides_audit_detail, save_too_large_error, MessageOverrideInput,
    MessageOverrideList, MessageOverridesRemoved as Removed, MessageOverridesSaved as Saved,
    MessageOverridesService,
};

/// The audit `resource` of every row these routes (and their Tauri twins)
/// write, and of their denials.
pub const MESSAGE_OVERRIDES_RESOURCE: &str = "message_overrides";

#[derive(Clone)]
struct MessageOverridesState {
    service: MessageOverridesService,
    audit: AuditLogService,
}

/// `PUT /api/message-overrides` body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveRequest {
    entries: Vec<MessageOverrideInput>,
    /// The fingerprint the caller checked the texts with (optional).
    #[serde(default)]
    fingerprint: Option<String>,
    /// One value per entry: the `revision` of the row it replaces, `null`
    /// when there was none (optional; `save_if_unchanged`).
    #[serde(default)]
    replaces: Option<Vec<Option<String>>>,
}

/// `GET /api/message-overrides` -> `{ fingerprint, overrides }`
/// (`overrides`: locale -> key -> text, the rows in use only).
async fn message_overrides_get(
    State(state): State<MessageOverridesState>,
) -> Result<Response, ApiError> {
    let delivery = state.service.delivery().await?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(delivery)).into_response())
}

/// `GET /api/message-overrides/rows` -> `{ fingerprint, rows }` (every stored
/// row with its state).
async fn message_overrides_list(
    State(state): State<MessageOverridesState>,
) -> Result<Json<MessageOverrideList>, ApiError> {
    Ok(Json(state.service.list().await?))
}

/// `PUT /api/message-overrides`
/// `{ entries: [{ locale, key, text }], fingerprint?, replaces? }` -> `{ saved }`. With a
/// `fingerprint` that is not this server's, `409` before anything is written
/// (a screen of another version); with `replaces`, `409` as well when a text it
/// names has changed since. All or nothing; a refused save is `422` with one field error
/// per refused entry (`field` = `<locale>/<key>`). A body over the HTTP limit
/// (2 MiB) gets the same `422` as a save over the service's `MAX_SAVE_BYTES`,
/// so the two paths answer alike (conventions §1).
async fn message_overrides_save(
    State(state): State<MessageOverridesState>,
    Extension(actor): Extension<AuditActor>,
    body: Result<Json<SaveRequest>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(body) = match body {
        Ok(body) => body,
        Err(rejection) if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return Err(save_too_large_error().into());
        }
        Err(rejection) => return Ok(rejection.into_response()),
    };
    state
        .service
        .check_fingerprint(body.fingerprint.as_deref())?;
    let changes = state
        .service
        .save_if_unchanged(&body.entries, body.replaces.as_deref(), &actor.username)
        .await?;
    record_write(
        &state.audit,
        &actor,
        "update",
        MESSAGE_OVERRIDES_RESOURCE,
        None,
        Some(message_overrides_audit_detail(&changes)),
    )
    .await;
    Ok(Json(Saved {
        saved: changes.len(),
    })
    .into_response())
}

/// `DELETE /api/message-overrides/locales/{locale}/keys/{key}` ->
/// `{ removed }` (1 or 0).
async fn message_overrides_reset(
    State(state): State<MessageOverridesState>,
    Extension(actor): Extension<AuditActor>,
    Path((locale, key)): Path<(String, String)>,
) -> Result<Json<Removed>, ApiError> {
    let removed = state.service.reset(&locale, &key).await?;
    if let Some(change) = &removed {
        record_write(
            &state.audit,
            &actor,
            "delete",
            MESSAGE_OVERRIDES_RESOURCE,
            Some(&format!("{locale}/{key}")),
            Some(message_overrides_audit_detail(std::slice::from_ref(change))),
        )
        .await;
    }
    Ok(Json(Removed {
        removed: usize::from(removed.is_some()),
    }))
}

/// `DELETE /api/message-overrides/locales/{locale}` -> `{ removed }`.
async fn message_overrides_reset_locale(
    State(state): State<MessageOverridesState>,
    Extension(actor): Extension<AuditActor>,
    Path(locale): Path<String>,
) -> Result<Json<Removed>, ApiError> {
    let removed = state.service.reset_locale(&locale).await?;
    if !removed.is_empty() {
        record_write(
            &state.audit,
            &actor,
            "delete",
            MESSAGE_OVERRIDES_RESOURCE,
            Some(&locale),
            Some(message_overrides_audit_detail(&removed)),
        )
        .await;
    }
    Ok(Json(Removed {
        removed: removed.len(),
    }))
}

/// `/api/message-overrides*` (module doc): the public read, and the
/// admin-only list, save and resets behind `require_auth` and a [`RoleGuard`]
/// (a denial is recorded as `denied` on `message_overrides`).
pub fn message_overrides_router(
    service: MessageOverridesService,
    audit: AuditLogService,
    auth: AuthState,
) -> Router {
    let state = MessageOverridesState {
        service,
        audit: audit.clone(),
    };
    let public = Router::new()
        .route("/api/message-overrides", get(message_overrides_get))
        .with_state(state.clone());
    let admin = Router::new()
        .route("/api/message-overrides", put(message_overrides_save))
        .route("/api/message-overrides/rows", get(message_overrides_list))
        .route(
            "/api/message-overrides/locales/{locale}/keys/{key}",
            delete(message_overrides_reset),
        )
        .route(
            "/api/message-overrides/locales/{locale}",
            delete(message_overrides_reset_locale),
        )
        .with_state(state)
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource: MESSAGE_OVERRIDES_RESOURCE,
                audit,
            },
            require_role_at_least,
        ))
        .layer(middleware::from_fn_with_state(auth, require_auth));
    public.merge(admin)
}
