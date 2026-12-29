use super::*;
use axum::extract::rejection::QueryRejection;
use banto_admin_services::audit::AuditLogList;

// --- M14: audit log ---------------------------------------------------------

/// Wraps `UsersService::verify` as the async credential verifier
/// `banto_server::AuthState::new` expects (spec §8.2), additionally
/// recording a `login`/`login_failed` audit entry for every attempt (spec
/// M14) and, for an accepted one, the account's `last_login_at` (Issue
/// #1351). Shared by `banto-serve` (the standalone REST dev server) and
/// `src-tauri`'s embedded LAN server auth state - both are `origin: "rest"`
/// sessions (the Tauri webview's OWN session goes through the `auth_login`
/// command instead, which records its own login/login_failed entries with
/// `origin: "tauri"`).
pub fn audited_credential_verifier(
    users: UsersService,
    audit: AuditLogService,
) -> impl Fn(String, String) -> futures_util::future::BoxFuture<'static, Option<Identity>>
       + Send
       + Sync
       + 'static {
    move |username: String, password: String| {
        let users = users.clone();
        let audit = audit.clone();
        Box::pin(async move {
            match users.verify_login(&username, &password).await {
                Ok(LoginCheck::Accepted(identity)) => {
                    let actor = AuditActor::account(
                        &identity.username,
                        identity.id,
                        identity.account_uid.as_deref(),
                        identity.role.as_str(),
                    );
                    record_write(&audit, &actor, "login", "auth", None, None).await;
                    // Issue #1351: the last login. A write that fails is a
                    // warning line, never a refused login.
                    users.record_login_or_warn(identity.id).await;
                    Some(Identity {
                        id: identity.username,
                        name: identity.display_name,
                        role: identity.role.to_string(),
                        account_id: identity.account_uid,
                    })
                }
                refused => {
                    // Issue #278: the username is attacker-supplied and need
                    // not be a real account, so it is stored bounded.
                    // Issue #1351: a disabled account is answered like a
                    // wrong password; only this row says why.
                    let detail = matches!(refused, Ok(LoginCheck::AccountDisabled))
                        .then(banto_admin_services::users::login_failed_account_disabled_detail);
                    record_login_failed_as(&audit, "rest", &username, detail).await;
                    None
                }
            }
        })
    }
}

/// The [`crate::SessionLookup`] for `UsersService` accounts (Issue #204):
/// re-reads the account by username and reports its current identity and
/// `(id, auth_epoch)` stamp, so [`AuthState::authenticate`] ends the sessions
/// of deleted accounts and of accounts whose epoch `UsersService` advanced
/// (role change, password change/reset, disabling), and authorizes with the
/// current role. A disabled account is not found at all (Issue #1351:
/// `get_by_username` answers `None` for it). One indexed `SELECT` per authenticated request.
pub fn user_session_lookup(
    users: UsersService,
) -> impl Fn(
    String,
) -> futures_util::future::BoxFuture<'static, Result<Option<SessionAccount>, BantoError>>
       + Send
       + Sync
       + 'static {
    move |username: String| {
        let users = users.clone();
        Box::pin(async move {
            Ok(users
                .get_by_username(&username)
                .await?
                .map(|user| session_account(&user)))
        })
    }
}

/// A [`crate::PermissionReader`] over a `UsersService` (Issue #697): the
/// account's stored permissions that the service's catalog registers
/// ([`UsersService::session_permissions`]), read per request. Installed by
/// [`user_auth_state`]; pass it to [`AuthState::with_permission_reader`]
/// when building an `AuthState` by hand.
pub fn user_permission_reader(
    users: UsersService,
) -> impl Fn(i64) -> futures_util::future::BoxFuture<'static, Result<SessionPermissions, BantoError>>
       + Send
       + Sync
       + 'static {
    move |account_id: i64| {
        let users = users.clone();
        Box::pin(async move { users.session_permissions(account_id).await })
    }
}

/// A [`crate::PasswordChangeReader`] over a `UsersService` (Issue #1351):
/// whether the account must change its password right now
/// ([`UsersService::password_change_required`]), read per request. Installed
/// by [`user_auth_state`], and by [`crate::routes::users_router`] on a state
/// that has none; pass it to [`AuthState::with_password_change_reader`] when
/// an app that builds its `AuthState` by hand uses neither - without it the
/// mark is not enforced on that state.
pub fn user_password_change_reader(
    users: UsersService,
) -> impl Fn(i64) -> futures_util::future::BoxFuture<'static, Result<bool, BantoError>>
       + Send
       + Sync
       + 'static {
    move |account_id: i64| {
        let users = users.clone();
        Box::pin(async move { users.password_change_required(account_id).await })
    }
}

/// `UserIdentity` -> the wire [`Identity`] + [`SessionStamp`] a session is
/// bound to (`Identity.id` is the username, see its doc comment).
pub(crate) fn session_account(user: &UserIdentity) -> SessionAccount {
    SessionAccount {
        identity: Identity {
            id: user.username.clone(),
            name: user.display_name.clone(),
            role: user.role.to_string(),
            account_id: user.account_uid.clone(),
        },
        stamp: SessionStamp {
            account_id: user.id,
            auth_epoch: user.auth_epoch,
        },
    }
}

/// The REST [`AuthState`] for a `UsersService` credential store, with
/// session revocation wired in (Issue #204): [`audited_credential_verifier`]
/// for login plus [`user_session_lookup`] for the per-request re-check.
/// `banto-serve` and the Tauri app's embedded server both build their state
/// here, so neither can forget the lookup. Issue #697: also installs
/// [`user_permission_reader`], so the per-user permissions come from the
/// same `users` (and its catalog). Issue #1351: and
/// [`user_password_change_reader`], so an account that must change its
/// password is refused everywhere but on the routes for doing so.
pub fn user_auth_state(users: UsersService, audit: AuditLogService) -> AuthState {
    AuthState::new(
        audited_credential_verifier(users.clone(), audit),
        SessionValidation::lookup(user_session_lookup(users.clone())),
    )
    .with_permission_reader(user_permission_reader(users.clone()))
    .with_password_change_reader(user_password_change_reader(users))
}

/// State for [`audit_logout_middleware`]: needs `AuthState` to resolve the
/// logging-out session's identity BEFORE the token is invalidated, plus
/// `AuditLogService` to record it (spec M14).
#[derive(Clone)]
pub struct LogoutAuditState {
    pub auth: AuthState,
    pub audit: AuditLogService,
}

/// Wraps the WHOLE `banto_server::auth_routes` sub-router (login/logout/
/// check/identity) rather than adding a competing `/api/auth/logout` route
/// of its own (spec M14): `axum::Router::merge` panics if two routers both
/// register the same path+method, and `banto_server::auth_routes` bundles
/// all four routes into one `Router` with no way to omit just `logout` - so
/// this instead inspects each request's path/method, resolving the caller's
/// identity (before the real handler invalidates the token) only when the
/// request IS the logout route, letting `next` run the real handler
/// completely unmodified either way, then recording the `logout` entry
/// after.
///
/// `POST /api/auth/login`'s own login/login_failed events are NOT recorded
/// here - see [`audited_credential_verifier`], which records those from
/// inside the credential-verifier closure instead (simpler: no need to peek
/// at the response body to learn success/failure).
pub async fn audit_logout_middleware(
    State(state): State<LogoutAuditState>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let is_logout =
        req.method() == axum::http::Method::POST && req.uri().path() == "/api/auth/logout";
    // The actor is read BEFORE the handler drops the token (ADR-0034 section
    // 3: the snapshot of the session being ended).
    let actor = if is_logout && crate::auth::request_token(&state.auth, &req).is_some() {
        actor_for_token(req.headers(), &state.auth)
    } else {
        None
    };

    let response = next.run(req).await;

    // Issue #278: only a logout that ended a real session is audited. With no
    // token, an unknown/expired/already-revoked one, `actor` is `None` and
    // the request - which needs no credentials - leaves no row, so it cannot
    // be used to grow the audit table. (Tauri's `auth_logout` already records
    // only when it cleared a session; conventions §1/§6.)
    if let Some(actor) = &actor {
        record_write(&state.audit, actor, "logout", "auth", None, None).await;
    }

    response
}

/// State for the `/api/audit-log/*` handlers (spec M14): `AuditLogService`
/// for the read/write itself, `SettingsService` for the retention-policy
/// config endpoints (and the list route's opportunistic prune).
/// `audit_config_apply` records its `settings_change` entry with the guard's
/// `Extension<AuditActor>`, like the items/users write handlers.
#[derive(Clone)]
struct AuditLogState {
    audit: AuditLogService,
    settings: SettingsService,
}

/// `POST /api/audit-log/list?asOfId=` (spec M14, `admin`-only): filtered/
/// sorted/paginated read of the audit trail (spec: read routes themselves
/// are never audited, only mutations/denials/auth events are).
///
/// `?asOfId=` (optional, Issue #248) is the snapshot boundary
/// ([`AuditLogService::list_as_of`]): only rows with `id <= asOfId` are
/// listed and counted. Omitted, every row is covered as before. The answer
/// is [`AuditLogList`] - `ListResult`'s `rows`/`totalCount` plus the
/// boundary it used in `asOfId` and the prune's `deletionEpoch`, so a client
/// that ignores the new fields keeps working.
///
/// An unbounded read also opportunistically prunes (spec: "list実行時に
/// 軽く") before answering - best-effort, a prune failure must never block
/// an admin from viewing existing entries, so its result is discarded.
/// There is deliberately no separate background pruning task: this plus a
/// once-at-startup prune (`bin/banto-serve.rs`'s `main`/`src-tauri`'s
/// `run()`) is judged sufficient - the audit-log viewer is an admin-only,
/// infrequently-visited page, and each prune is a couple of indexed
/// `DELETE`s, not an expensive scan.
///
/// **A bounded read (`asOfId` given) does not prune**, see
/// [`AuditLogService::prune_before_list`] (shared with the Tauri command).
async fn audit_log_list(
    State(state): State<AuditLogState>,
    query: Result<Query<AuditLogListQuery>, QueryRejection>,
    Json(params): Json<ListParams>,
) -> Result<Json<AuditLogList>, ApiError> {
    let Query(query) = query.map_err(|err| BantoError::BadRequest(err.body_text()))?;
    state
        .audit
        .prune_before_list(&state.settings, query.as_of_id)
        .await;
    Ok(Json(state.audit.list_as_of(params, query.as_of_id).await?))
}

/// Issue #1298. An over-limit response has a count but no rows: a partial
/// CSV would be misleading. The client formats the rows only after admission.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogExport {
    pub rows: Vec<banto_admin_services::audit::AuditLogEntry>,
    pub total_count: u64,
    pub limit: u64,
}

/// Shared REST/Tauri wiring. Call only after the admin guard. Record release
/// of a fresh snapshot (not successful file saving), without recording filter
/// values. The export event itself cannot enter that snapshot.
pub async fn export_audit_log(
    audit: &AuditLogService,
    settings: &SettingsService,
    actor: &AuditActor,
    origin: &str,
    mut params: ListParams,
) -> Result<AuditLogExport, BantoError> {
    const LIMIT: u64 = 5_000;
    params.pagination = Some(banto_core::Pagination {
        offset: 0,
        limit: LIMIT,
    });
    audit.prune_before_list(settings, None).await;
    // The export bounds its own read (`LIMIT` above), so the app's list cap
    // does not apply to it (Issue #1324).
    let page = audit
        .clone()
        .without_max_rows()
        .list_as_of(params, None)
        .await?;
    let mut export = AuditLogExport {
        rows: Vec::new(),
        total_count: page.total_count,
        limit: LIMIT,
    };
    if page.total_count > LIMIT {
        return Ok(export);
    }
    let confirmed = audit
        .record_confirmed(AuditEntry::by(
            Some(actor),
            origin,
            "export",
            "audit_log",
            None,
            Some(json!({"rowCount": page.total_count})),
            "ok",
        ))
        .await;
    if !confirmed {
        return Err(BantoError::Storage(
            "audit export record unconfirmed".into(),
        ));
    }
    export.rows = page.rows;
    Ok(export)
}

async fn audit_log_export(
    State(state): State<AuditLogState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Json(params): Json<ListParams>,
) -> Result<Json<AuditLogExport>, ApiError> {
    Ok(Json(
        export_audit_log(&state.audit, &state.settings, &actor, "rest", params).await?,
    ))
}

/// `POST /api/audit-log/list?asOfId=`'s query string (Issue #248).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuditLogListQuery {
    #[serde(default)]
    as_of_id: Option<i64>,
}

/// `GET /api/audit-log/config` (spec M14, `admin`-only): current retention
/// policy - read-only, so unlike `audit_config_apply` this records nothing
/// (spec: read routes are never audited).
async fn audit_config_get(
    State(state): State<AuditLogState>,
) -> Result<Json<AuditSettings>, ApiError> {
    Ok(Json(state.settings.audit_config().await?))
}

/// `PUT /api/audit-log/config` (spec M14, `admin`-only): persist a new
/// retention policy (days and/or row-count cap; either may be `null` for
/// "unlimited" on that dimension, see
/// [`banto_admin_services::settings::AuditSettings`]),
/// mirroring `src-tauri`'s `audit_config_apply` command - same
/// `settings_change`/`settings` audit entry shape, just `origin: "rest"` and
/// the actor is the snapshot `require_auth` made instead of the one
/// `require_role` returns.
async fn audit_config_apply(
    State(state): State<AuditLogState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Json(config): Json<AuditSettings>,
) -> Result<Json<AuditSettings>, ApiError> {
    state.settings.set_audit_config(&config).await?;
    record_write(
        &state.audit,
        &actor,
        "settings_change",
        "settings",
        None,
        Some(serde_json::json!({
            "retentionDays": config.retention_days,
            "retentionRows": config.retention_rows,
        })),
    )
    .await;
    Ok(Json(state.settings.audit_config().await?))
}

/// `/api/audit-log/*` (spec M14): `admin`-only, guarded the same way
/// `users_router` is (`require_auth` then `require_role_at_least`).
///
/// Two guards, one router: the `config` routes read/write the audit
/// *settings* (their success records use `resource: "settings"`), so their
/// denial is tagged `"settings"` too — matching the Tauri twin
/// (`audit_config_get`/`audit_config_apply` call
/// `require_role(.., "settings")`) and keeping denied/success filterable
/// under one resource. Both `list` and `export` use `resource: "audit_log"`
/// (conventions §1: identical audit on both
/// paths; drift found by maintenance-review-2026-08 §5.3 H-4).
pub fn audit_log_router(
    audit: AuditLogService,
    settings: SettingsService,
    auth: AuthState,
) -> Router {
    let state = AuditLogState {
        audit: audit.clone(),
        settings,
    };
    let list = Router::new()
        .route("/api/audit-log/list", post(audit_log_list))
        .route("/api/audit-log/export", post(audit_log_export))
        .with_state(state.clone())
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource: "audit_log",
                audit: audit.clone(),
            },
            require_role_at_least,
        ));
    let config = Router::new()
        .route(
            "/api/audit-log/config",
            get(audit_config_get).put(audit_config_apply),
        )
        .with_state(state)
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource: "settings",
                audit,
            },
            require_role_at_least,
        ));
    list.merge(config)
        .layer(middleware::from_fn_with_state(auth, require_auth))
}
