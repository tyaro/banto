use super::*;
use crate::attachment_wiring::{
    attachment_audit_detail, attachment_delete_denied_detail, attachment_not_found,
    attachment_parent_not_found, attachment_upload_denied_detail, deletable_attachment,
    delete_attachment, list_attachments, read_attachment_body, read_attachment_thumbnail,
    upload_attachment, uploadable_attachment_parent, AttachmentCaller, AttachmentParents,
};
use crate::users::SessionPermissions;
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

/// The per-user permissions `require_auth` read for this request, as the
/// handlers take them. `require_auth` inserts them together with the
/// [`AuthenticatedSession`]; `Option` only so that a router assembled without
/// them answers as a session that holds none (never as an error, and never as
/// more than none).
type RequestPermissions = Option<axum::Extension<SessionPermissions>>;

/// No permissions, for [`attachment_caller`] to borrow when the request
/// carries none.
static NO_PERMISSIONS: std::sync::LazyLock<SessionPermissions> =
    std::sync::LazyLock::new(SessionPermissions::none);

/// The caller the parent rules judge (`crate::attachment_wiring`): the
/// session `require_auth` validated for this request and the per-user
/// permissions it read in the same authorization (Issue #1140) - or, for the
/// upload, the pair its recheck authorized. The ONE place this path builds an
/// `AttachmentCaller` (`pnpm verify:architecture`, rule `attachment-guard`).
/// A role this build does not know is refused, like `require_role_at_least`
/// does.
fn attachment_caller<'a>(
    session: &'a AuthenticatedSession,
    permissions: Option<&'a SessionPermissions>,
) -> Result<AttachmentCaller<'a>, BantoError> {
    let role = Role::from_str(&session.identity.role).map_err(|_| BantoError::Forbidden)?;
    Ok(AttachmentCaller {
        username: &session.identity.id,
        role,
        permissions: permissions.unwrap_or(&NO_PERMISSIONS),
    })
}

/// [`attachment_caller`] from the two request extensions of a handler behind
/// `require_auth`.
fn request_caller<'a>(
    session: &'a AuthenticatedSession,
    permissions: &'a RequestPermissions,
) -> Result<AttachmentCaller<'a>, BantoError> {
    attachment_caller(session, permissions.as_ref().map(|held| &held.0))
}

/// `POST /api/attachments/list`. A parent the caller may not read answers an
/// empty list (`attachment_wiring::list_attachments`).
async fn attachments_list(
    State(state): State<AttachmentsReadState>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    permissions: RequestPermissions,
    Json(params): Json<AttachmentsListRequest>,
) -> Result<Json<Vec<AttachmentMeta>>, ApiError> {
    let caller = request_caller(&session, &permissions)?;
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
    permissions: RequestPermissions,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let caller = request_caller(&session, &permissions)?;
    let (meta, bytes) =
        read_attachment_body(&state.attachments, &state.parents, &caller, id).await?;
    let response = Response::builder()
        .status(StatusCode::OK)
        .header(
            axum::http::header::CONTENT_TYPE,
            if meta.mime == "image/svg+xml" {
                "application/octet-stream"
            } else {
                meta.mime.as_str()
            },
        )
        .header(axum::http::header::X_CONTENT_TYPE_OPTIONS, "nosniff")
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
    permissions: RequestPermissions,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let caller = request_caller(&session, &permissions)?;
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
    // so the route has one rule. The parent rule below may read the session's
    // per-user permissions, so they are re-read in the same authorization
    // (Issue #1140): the ones `require_auth` read are as old as the session.
    let (session, permissions) = banto_server::routes::recheck_role_at_least_with_permissions(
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
    let caller = attachment_caller(&session, Some(&permissions))?;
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
    // Store + the second look at the parent (Issue #1361), in one place
    // shared with Tauri: a parent that went away while the file was stored
    // answers like a parent that does not exist, and nothing is recorded.
    let meta = upload_attachment(
        &state.attachments,
        &state.parents,
        NewAttachment {
            resource: query.resource,
            resource_id: query.resource_id,
            file_name: query.file_name,
            created_by,
            bytes: body.to_vec(),
        },
    )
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
    permissions: RequestPermissions,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    // The parent rule (`attachment_wiring::authorize_attachment_delete`), on
    // top of the router's `editor`+ guard. A refusal is recorded as `denied`
    // and answered like an id that does not exist.
    let caller = request_caller(&session, &permissions)?;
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
    // Delete + audit detail + the derived app's `after_attachment_delete`
    // hook, in one place shared with Tauri.
    let detail = delete_attachment(&state.attachments, &state.parents, id).await?;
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

#[cfg(test)]
mod caller_tests {
    use super::*;
    use crate::users::PermissionKey;

    fn session(role: &str) -> AuthenticatedSession {
        AuthenticatedSession {
            identity: banto_server::Identity {
                id: format!("{role}-user"),
                name: role.to_string(),
                role: role.to_string(),
                account_id: None,
            },
            grant: None,
            stamp: None,
            audit_as_builtin_admin: false,
        }
    }

    /// Issue #1140: the caller the hooks judge carries the per-user
    /// permissions of the request - the ones given, none when the request
    /// has none - next to the session's name and role.
    #[test]
    fn attachment_caller_carries_the_permissions_of_the_request() {
        let key = PermissionKey::parse("reports.restricted").unwrap();
        let held = SessionPermissions::new([key.clone()].into_iter().collect());
        let editor = session("editor");

        let caller = attachment_caller(&editor, Some(&held)).unwrap();
        assert_eq!(caller.username, "editor-user");
        assert_eq!(caller.role, Role::Editor);
        assert!(caller.permissions.has(&key));

        let extension: RequestPermissions = Some(axum::Extension(held.clone()));
        assert!(request_caller(&editor, &extension)
            .unwrap()
            .permissions
            .has(&key));
        assert!(request_caller(&editor, &None)
            .unwrap()
            .permissions
            .is_empty());

        let unknown = session("nobody");
        assert!(matches!(
            attachment_caller(&unknown, Some(&held)),
            Err(BantoError::Forbidden)
        ));
    }
}
