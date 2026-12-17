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
//! | `GET /api/message-overrides/languages` | admin | - (a read) |
//! | `POST /api/message-overrides/languages` | admin | `create` |
//! | `PUT /api/message-overrides/languages/{code}` | admin | `update` |
//! | `DELETE /api/message-overrides/languages/{code}?revision=&textsRevision=` | admin | `delete` |
//!
//! The four `languages` routes (ADR-0044 stage 4) are mounted only when the
//! service was built with `with_languages` (`languages_enabled`); without it
//! they are `404`. The public read then also lists the published languages
//! (`languages`: `code`, `name`, `fallbackLocale`); without it the JSON is
//! what it always was.
//!
//! The audit rows are `resource: "message_overrides"` with
//! `message_overrides_audit_detail` as the detail (locale, key and both
//! texts per change, bounded). `entity_id` is `<locale>/<key>` for one text,
//! `<locale>` for a locale's reset, none for a save (it may span locales).
//!
//! The language rows are `resource: "message_languages"` (a denial too, by a
//! guard of its own) with `message_language_audit_detail` as the detail;
//! `entity_id` is the language's canonical code. A refused change (`409` for
//! an old `revision` or `textsRevision`, `400`, `404`, `422`) writes no row.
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
use axum::extract::rejection::QueryRejection;
use axum::extract::Query;
use axum::http::header;
use axum::routing::{delete, put};
use axum::Extension;
use banto_admin_services::message_overrides::{
    message_language_audit_detail, message_overrides_audit_detail, save_too_large_error,
    MessageLanguage, MessageLanguageList, MessageLanguageSettings, MessageOverrideInput,
    MessageOverrideList, MessageOverridesRemoved as Removed, MessageOverridesSaved as Saved,
    MessageOverridesService,
};

/// The audit `resource` of every row these routes (and their Tauri twins)
/// write, and of their denials.
pub const MESSAGE_OVERRIDES_RESOURCE: &str = "message_overrides";

/// The audit `resource` of the rows the `languages` routes (and their Tauri
/// twins) write, and of their denials.
pub const MESSAGE_LANGUAGES_RESOURCE: &str = "message_languages";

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

/// `POST /api/message-overrides/languages` body.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AddLanguageRequest {
    code: String,
    name: String,
    fallback_locale: String,
}

/// `PUT /api/message-overrides/languages/{code}` body.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateLanguageRequest {
    /// The `revision` of the language the caller saw.
    revision: String,
    name: String,
    fallback_locale: String,
    published: bool,
}

/// `DELETE /api/message-overrides/languages/{code}?revision=&textsRevision=`
/// (a DELETE carries no body). Both are required: the language's `revision`
/// as for the PUT, and the language's entry of `textsRevisions` in the row
/// list (`GET .../rows`) the caller confirmed the removal with (`textsRevision=`,
/// empty, says there were no texts; a missing one is `400`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RemoveLanguageQuery {
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    texts_revision: Option<String>,
}

/// `GET /api/message-overrides` -> `{ fingerprint, overrides, languages? }`
/// (`overrides`: locale -> key -> text, the rows in use only; `languages`:
/// the published added languages, only for a service that has them).
async fn message_overrides_get(
    State(state): State<MessageOverridesState>,
) -> Result<Response, ApiError> {
    let delivery = state.service.delivery_with_languages().await?;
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

/// `GET /api/message-overrides/languages` -> `{ languages }` (each with how
/// far it is translated).
async fn message_languages_list(
    State(state): State<MessageOverridesState>,
) -> Result<Json<MessageLanguageList>, ApiError> {
    Ok(Json(MessageLanguageList {
        languages: state.service.list_languages().await?,
    }))
}

/// `POST /api/message-overrides/languages` `{ code, name, fallbackLocale }`
/// -> the added language (unpublished). A refused one is `422`, one field
/// error per problem (`code` / `name` / `fallbackLocale`).
async fn message_languages_add(
    State(state): State<MessageOverridesState>,
    Extension(actor): Extension<AuditActor>,
    Json(body): Json<AddLanguageRequest>,
) -> Result<Json<MessageLanguage>, ApiError> {
    let change = state
        .service
        .add_language(
            &body.code,
            &body.name,
            &body.fallback_locale,
            &actor.username,
        )
        .await?;
    record_write(
        &state.audit,
        &actor,
        "create",
        MESSAGE_LANGUAGES_RESOURCE,
        Some(&change.code),
        Some(message_language_audit_detail(&change)),
    )
    .await;
    Ok(Json(language_after(change)?))
}

/// `PUT /api/message-overrides/languages/{code}`
/// `{ revision, name, fallbackLocale, published }` -> the language as it is
/// now. `409` (with the current language) for an old `revision`, `404` for no
/// such language.
async fn message_languages_update(
    State(state): State<MessageOverridesState>,
    Extension(actor): Extension<AuditActor>,
    Path(code): Path<String>,
    Json(body): Json<UpdateLanguageRequest>,
) -> Result<Json<MessageLanguage>, ApiError> {
    let settings = MessageLanguageSettings {
        name: body.name,
        fallback_locale: body.fallback_locale,
        published: body.published,
    };
    let change = state
        .service
        .update_language(&code, &body.revision, &settings, &actor.username)
        .await?;
    record_write(
        &state.audit,
        &actor,
        "update",
        MESSAGE_LANGUAGES_RESOURCE,
        Some(&change.code),
        Some(message_language_audit_detail(&change)),
    )
    .await;
    Ok(Json(language_after(change)?))
}

/// `DELETE /api/message-overrides/languages/{code}?revision=&textsRevision=`
/// -> `{ removed }`: how many texts went with the language. Without
/// `revision` or without `textsRevision` it is `400`; when either is not the
/// stored one any more it is `409` (with the current language). Nothing is
/// removed then.
async fn message_languages_remove(
    State(state): State<MessageOverridesState>,
    Extension(actor): Extension<AuditActor>,
    Path(code): Path<String>,
    query: Result<Query<RemoveLanguageQuery>, QueryRejection>,
) -> Result<Json<Removed>, ApiError> {
    let Query(query) = query.map_err(|err| BantoError::BadRequest(err.body_text()))?;
    let revision = query
        .revision
        .ok_or_else(|| BantoError::BadRequest("revision is required".to_string()))?;
    let texts_revision = query
        .texts_revision
        .ok_or_else(|| BantoError::BadRequest("textsRevision is required".to_string()))?;
    let change = state
        .service
        .remove_language(&code, &revision, &texts_revision)
        .await?;
    record_write(
        &state.audit,
        &actor,
        "delete",
        MESSAGE_LANGUAGES_RESOURCE,
        Some(&change.code),
        Some(message_language_audit_detail(&change)),
    )
    .await;
    Ok(Json(Removed {
        removed: change.removed_overrides,
    }))
}

/// The language a write left behind.
fn language_after(
    change: banto_admin_services::message_overrides::MessageLanguageChange,
) -> Result<MessageLanguage, BantoError> {
    change
        .after
        .ok_or_else(|| BantoError::Other("a language write returned no language".to_string()))
}

/// `/api/message-overrides*` (module doc): the public read, and the
/// admin-only list, save and resets behind `require_auth` and a [`RoleGuard`]
/// (a denial is recorded as `denied` on `message_overrides`). With a service
/// that has languages, also the four `languages` routes, under a guard of
/// their own (`denied` on `message_languages`).
pub fn message_overrides_router(
    service: MessageOverridesService,
    audit: AuditLogService,
    auth: AuthState,
) -> Router {
    let state_languages = service.languages_enabled();
    let language_audit = audit.clone();
    let state = MessageOverridesState {
        service,
        audit: audit.clone(),
    };
    let language_state = state.clone();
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
        .layer(middleware::from_fn_with_state(auth.clone(), require_auth));
    let router = public.merge(admin);
    if !state_languages {
        return router;
    }
    let languages = Router::new()
        .route(
            "/api/message-overrides/languages",
            get(message_languages_list).post(message_languages_add),
        )
        .route(
            "/api/message-overrides/languages/{code}",
            put(message_languages_update).delete(message_languages_remove),
        )
        .with_state(language_state)
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource: MESSAGE_LANGUAGES_RESOURCE,
                audit: language_audit,
            },
            require_role_at_least,
        ))
        .layer(middleware::from_fn_with_state(auth, require_auth));
    router.merge(languages)
}
