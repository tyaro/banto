use super::*;
use crate::attachment_wiring::{
    attachment_audit_detail, attachment_delete_audit_detail, attachment_delete_denied_detail,
    attachment_not_found, attachment_parent_not_found, attachment_upload_denied_detail,
    deletable_attachment, list_attachments, read_attachment_body, read_attachment_thumbnail,
    uploadable_attachment_parent, AttachmentCaller, AttachmentParents,
};
use banto_server::AuthenticatedSession;
use std::str::FromStr;

// --- M20: attachments -------------------------------------------------------

/// `POST /api/attachments/list` request body (attachments-plan §3.5): `{resource,
/// resourceId}` - deliberately its own tiny struct rather than two loose
/// `Query`/`Path` extractors, mirroring why `items_list` takes a JSON body
/// too (a record's `(resource, resourceId)` pair is conceptually one
/// value, not two independent path segments).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentsListRequest {
    resource: String,
    resource_id: String,
}

/// State of the attachments READ handlers: the service, and what the parent
/// rule of `crate::attachment_wiring` reads (Issue #1129).
#[derive(Clone)]
struct AttachmentsReadState {
    attachments: AttachmentsService,
    parents: AttachmentParents,
}

/// The caller the parent rules judge (`crate::attachment_wiring`), from the
/// session `require_auth` validated for this request. A role this build does
/// not know is refused, like `require_role_at_least` does.
fn attachment_caller(session: &AuthenticatedSession) -> Result<AttachmentCaller<'_>, BantoError> {
    let role = Role::from_str(&session.identity.role).map_err(|_| BantoError::Forbidden)?;
    Ok(AttachmentCaller {
        username: &session.identity.id,
        role,
    })
}

/// `POST /api/attachments/list`. A parent the caller may not read answers an
/// empty list (`attachment_wiring::list_attachments`).
async fn attachments_list(
    State(state): State<AttachmentsReadState>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    Json(params): Json<AttachmentsListRequest>,
) -> Result<Json<Vec<AttachmentMeta>>, ApiError> {
    let caller = attachment_caller(&session)?;
    Ok(Json(
        list_attachments(
            &state.attachments,
            &state.parents,
            &caller,
            &params.resource,
            &params.resource_id,
        )
        .await?,
    ))
}

/// RFC 5987 `attr-char` set: the characters `filename*=UTF-8''...` may carry
/// unescaped. Everything else (including every non-ASCII byte) is
/// percent-encoded. No dependency added for this - the alphabet is small
/// and fixed, spec convention (this workspace does not add a dependency for
/// something a dozen lines of code can do, see `banto_attachments`'s own
/// `image`-dependency doc comment for the contrasting case where it does).
fn is_rfc5987_attr_char(byte: u8) -> bool {
    matches!(byte,
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9'
        | b'!' | b'#' | b'$' | b'&' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~')
}

fn rfc5987_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        if is_rfc5987_attr_char(*byte) {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Build a `Content-Disposition: attachment` header value carrying BOTH an
/// ASCII-safe `filename=` (for clients that only understand the legacy
/// form) and an RFC 5987 `filename*=UTF-8''...` (for everything else,
/// including any non-ASCII original name - attachments-plan §3.3: `file_name` is
/// user-supplied display text, never a filesystem path, but it still needs
/// to survive round-tripping through an HTTP header safely). The ASCII
/// fallback replaces anything non-ASCII, a quote, a backslash, or a control
/// character with `_` - it only has to be SOME safe placeholder, since a
/// `filename*`-aware client (which is effectively all of them) prefers the
/// RFC 5987 form anyway.
fn content_disposition_header_value(file_name: &str) -> String {
    let ascii_fallback: String = file_name
        .chars()
        .map(|c| {
            if c.is_ascii() && c != '"' && c != '\\' && !c.is_control() {
                c
            } else {
                '_'
            }
        })
        .collect();
    let ascii_fallback = if ascii_fallback.is_empty() {
        "attachment".to_string()
    } else {
        ascii_fallback
    };
    format!(
        "attachment; filename=\"{ascii_fallback}\"; filename*=UTF-8''{}",
        rfc5987_encode(file_name)
    )
}

/// `GET /api/attachments/{id}/download` (attachments-plan §3.5): full attachment body.
/// `mime` is always the server-detected value from `AttachmentsService::upload`
/// (attachments-plan §3.4), never client-supplied. Not audited - "read routes are never
/// audited" (see this module's doc comment). An attachment whose parent the
/// caller may not read is `404`, like an id that does not exist
/// (`attachment_wiring::read_attachment_body`).
async fn attachments_download(
    State(state): State<AttachmentsReadState>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let caller = attachment_caller(&session)?;
    let (meta, bytes) =
        read_attachment_body(&state.attachments, &state.parents, &caller, id).await?;
    let response = Response::builder()
        .status(StatusCode::OK)
        .header(axum::http::header::CONTENT_TYPE, meta.mime)
        .header(
            axum::http::header::CONTENT_DISPOSITION,
            content_disposition_header_value(&meta.file_name),
        )
        .body(axum::body::Body::from(bytes))
        .map_err(|err| ApiError(BantoError::Other(err.to_string())))?;
    Ok(response)
}

/// `GET /api/attachments/{id}/thumbnail` (attachments-plan §3.5): JPEG thumbnail bytes,
/// or a `NotFound` (-> `404`) when the attachment has none -
/// `AttachmentsService::read_thumbnail`'s doc comment covers why "no such
/// attachment" and "attachment exists but has no thumbnail" are not
/// distinguished here - nor is "the caller may not read its parent"
/// (`attachment_wiring::read_attachment_thumbnail`).
async fn attachments_thumbnail(
    State(state): State<AttachmentsReadState>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let caller = attachment_caller(&session)?;
    let bytes = read_attachment_thumbnail(&state.attachments, &state.parents, &caller, id).await?;
    let response = Response::builder()
        .status(StatusCode::OK)
        .header(axum::http::header::CONTENT_TYPE, "image/jpeg")
        .body(axum::body::Body::from(bytes))
        .map_err(|err| ApiError(BantoError::Other(err.to_string())))?;
    Ok(response)
}

/// Read-only `attachments` routes (attachments-plan §3.5: `viewer` and up, same RBAC
/// floor as `items_read_router`). On top of that floor every handler asks
/// the parent rule (`attachment_wiring::authorize_attachment_read`) through
/// the guards of that module.
fn attachments_read_router(
    attachments: AttachmentsService,
    parents: AttachmentParents,
    auth: AuthState,
) -> Router {
    Router::new()
        .route("/api/attachments/list", post(attachments_list))
        .route("/api/attachments/{id}/download", get(attachments_download))
        .route(
            "/api/attachments/{id}/thumbnail",
            get(attachments_thumbnail),
        )
        .with_state(AttachmentsReadState {
            attachments,
            parents,
        })
        .layer(middleware::from_fn_with_state(auth, require_auth))
}

/// State for the `attachments` WRITE handlers (attachments-plan §3.5): `AttachmentsService`
/// for the mutation itself, `AuditLogService`/`AuthState` for the same
/// once-the-mutation-succeeded audit-record pattern every other write
/// handler in this module uses, and `events` (spec: `banto_attachments` has
/// no `ServerEvent` awareness by design - see this module's doc comment) so
/// [`attachments_upload`]/[`attachments_delete`] can broadcast
/// `ResourceChanged` themselves.
#[derive(Clone)]
struct AttachmentsWriteState {
    attachments: AttachmentsService,
    parents: AttachmentParents,
    audit: AuditLogService,
    auth: AuthState,
    events: broadcast::Sender<ServerEvent>,
}

/// Broadcast `ServerEvent::ResourceChanged { resource: "attachments" }`
/// (spec §3.5 mirrors `ItemsService::notify_changed`'s "no receiver is not
/// an error" convention - `send` returning `Err` just means nobody is
/// currently subscribed).
fn notify_attachments_changed(events: &broadcast::Sender<ServerEvent>) {
    let _ = events.send(ServerEvent::ResourceChanged {
        resource: "attachments".to_string(),
    });
}

/// `POST /api/attachments?resource=&resourceId=&fileName=` query parameters
/// (attachments-plan §3.5). Metadata rides the query string, not the body, since the
/// body is the raw file bytes (same "no multipart dependency" shape as
/// `POST /api/backups/restore`'s `?fileName=`, see this module's doc
/// comment) - unlike that route, `fileName` here is load-bearing (it
/// becomes `AttachmentMeta.file_name`), not just an audit-detail string.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentUploadQuery {
    resource: String,
    resource_id: String,
    file_name: String,
}

async fn attachments_upload(
    State(state): State<AttachmentsWriteState>,
    headers: HeaderMap,
    Query(query): Query<AttachmentUploadQuery>,
    body: Bytes,
) -> Result<Json<AttachmentMeta>, ApiError> {
    // Issue #793 S2: a file over 2 MiB is streamed to this handler after the
    // guards have passed, for as long as the client takes. Decide again
    // before storing it (see `recheck_role_at_least`) - for every body size,
    // so the route has one rule.
    let session = banto_server::routes::recheck_role_at_least(
        &state.auth,
        &state.audit,
        &headers,
        Role::Editor,
        "attachments",
        json!({ "method": "POST", "path": "/api/attachments" }),
    )
    .await?;
    // ADR-0034 section 3: the actor of the session re-validated just above.
    let actor = state.auth.audit_actor(&session);
    let created_by = Some(session.identity.id.clone());
    // The parent: a supported, existing one, and one this caller may attach
    // to (`attachment_wiring::authorize_attachment_upload`), on top of the
    // `editor`+ floor. A refusal writes nothing, is recorded as `denied` and
    // answered like a parent that does not exist.
    let caller = attachment_caller(&session)?;
    if !uploadable_attachment_parent(&state.parents, &caller, &query.resource, &query.resource_id)
        .await?
    {
        banto_server::routes::record_denied_as(
            &state.audit,
            &actor,
            "rest",
            "attachments",
            Some(attachment_upload_denied_detail(
                &query.resource,
                &query.resource_id,
            )),
        )
        .await;
        return Err(attachment_parent_not_found(&query.resource, &query.resource_id).into());
    }
    let meta = state
        .attachments
        .upload(NewAttachment {
            resource: query.resource,
            resource_id: query.resource_id,
            file_name: query.file_name,
            created_by,
            bytes: body.to_vec(),
        })
        .await?;
    banto_server::routes::record_write_as(
        &state.audit,
        Some(&actor),
        "rest",
        "create",
        "attachments",
        Some(&meta.id.to_string()),
        Some(attachment_audit_detail(&meta)),
    )
    .await;
    notify_attachments_changed(&state.events);
    Ok(Json(meta))
}

async fn attachments_delete(
    State(state): State<AttachmentsWriteState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    // The parent rule (`attachment_wiring::authorize_attachment_delete`), on
    // top of the router's `editor`+ guard. A refusal is recorded as `denied`
    // and answered like an id that does not exist.
    let caller = attachment_caller(&session)?;
    if deletable_attachment(&state.attachments, &state.parents, &caller, id)
        .await?
        .is_none()
    {
        banto_server::routes::record_denied_as(
            &state.audit,
            &actor,
            "rest",
            "attachments",
            Some(attachment_delete_denied_detail(id)),
        )
        .await;
        return Err(attachment_not_found(id).into());
    }
    let meta = state.attachments.delete(id).await?;
    let detail = attachment_delete_audit_detail(&state.parents, &meta).await;
    record_write(
        &state.audit,
        &actor,
        "delete",
        "attachments",
        Some(&id.to_string()),
        Some(detail),
    )
    .await;
    notify_attachments_changed(&state.events);
    Ok(StatusCode::NO_CONTENT)
}

/// Mutating `attachments` routes (attachments-plan §3.5: `editor` and up, same RBAC
/// floor as `items_write_router`). `DefaultBodyLimit::max` caps the upload
/// route - and only that route - at `MAX_ATTACHMENT_BYTES`
/// (+ [`ATTACHMENT_BODY_LIMIT_SLACK_BYTES`]). A route that accepts a body over
/// 2 MiB must decide the role again once the body is in (Issue #793 S2,
/// conventions section 1; `attachments_upload` does), so the raised cap is
/// not spread over the router.
fn attachments_write_router(
    attachments: AttachmentsService,
    parents: AttachmentParents,
    audit: AuditLogService,
    auth: AuthState,
    events: broadcast::Sender<ServerEvent>,
) -> Router {
    let state = AttachmentsWriteState {
        attachments,
        parents,
        audit: audit.clone(),
        auth: auth.clone(),
        events,
    };
    Router::new()
        .route(
            "/api/attachments",
            post(attachments_upload).layer(axum::extract::DefaultBodyLimit::max(
                MAX_ATTACHMENT_BYTES + ATTACHMENT_BODY_LIMIT_SLACK_BYTES,
            )),
        )
        .route(
            "/api/attachments/{id}",
            axum::routing::delete(attachments_delete),
        )
        .with_state(state)
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Editor,
                resource: "attachments",
                audit,
            },
            require_role_at_least,
        ))
        .layer(middleware::from_fn_with_state(auth, require_auth))
}

/// `/api/attachments/*` (attachments-plan §3.5): merges the read (any role) and write
/// (`editor`+) sub-routers, mirroring [`items_router`].
pub(super) fn attachments_router(
    attachments: AttachmentsService,
    parents: AttachmentParents,
    audit: AuditLogService,
    auth: AuthState,
    events: broadcast::Sender<ServerEvent>,
) -> Router {
    attachments_read_router(attachments.clone(), parents.clone(), auth.clone()).merge(
        attachments_write_router(attachments, parents, audit, auth, events),
    )
}
