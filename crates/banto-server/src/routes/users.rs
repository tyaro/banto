use super::*;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateUserRequest {
    username: String,
    password: String,
    display_name: String,
    role: Role,
    /// Issue #1351: the new account must change this password at its first
    /// login. Absent = `false` (a client that does not know the field keeps
    /// creating accounts as before).
    #[serde(default)]
    must_change_password: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateUserRequest {
    display_name: String,
    role: Role,
    /// Optimistic-lock check (Issue #651): the `version` the client read.
    /// Absent / `null` keeps the old last-write-wins update.
    #[serde(default)]
    version: Option<i64>,
    /// Issue #697 (user-permissions-plan §6): the account's permissions after
    /// the update, as keys. Absent / `null` leaves them unchanged (a client
    /// that does not know about permissions keeps working). A malformed or
    /// unregistered key is `422 validation` on `permissions`, nothing written.
    #[serde(default)]
    permissions: Option<Vec<String>>,
}

/// `DELETE /api/users/{id}?version=N` (Issue #651): the optional `version` is
/// the optimistic-lock check (a different stored version is a `409`
/// `conflict`, nothing deleted). A query string, not a body, since this route
/// had no body and some clients/proxies drop a DELETE body.
#[derive(Debug, Default, Deserialize)]
struct UsersDeleteQuery {
    version: Option<i64>,
}

/// Body of `PUT /api/users/{id}/disabled` (Issue #1351).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetDisabledRequest {
    disabled: bool,
    /// Optimistic-lock check, as in [`UpdateUserRequest`].
    #[serde(default)]
    version: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetPasswordRequest {
    new_password: String,
    /// Issue #1351: the account must change the new password at its next
    /// login. Absent = `false`, which also clears a mark that was set.
    #[serde(default)]
    must_change_password: bool,
}

/// Body of `PUT /api/users/{id}/must-change-password` (Issue #1351).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetMustChangePasswordRequest {
    must_change_password: bool,
    /// Optimistic-lock check, as in [`UpdateUserRequest`].
    #[serde(default)]
    version: Option<i64>,
}

#[derive(Debug, Serialize)]
struct ResetPasswordResponse {
    success: bool,
}

/// State for the `/api/users/*` handlers: `UsersService` for the CRUD
/// itself, `AuthState` so `users_delete` can resolve the acting caller's
/// numeric row id from its bearer token (spec M10's self-deletion guard,
/// see `UsersService::delete_user`'s doc comment), and `AuditLogService`
/// (spec M14) so every mutation here records a `create`/`update`/
/// `password_reset`/`delete` entry once it has already succeeded.
#[derive(Clone)]
struct UsersAdminState {
    users: UsersService,
    audit: AuditLogService,
    /// For `end-sessions` only: re-binding the caller's own session.
    auth: AuthState,
}

/// Resolve the [`UserIdentity`] of the account `session` belongs to - the
/// session `require_auth` validated for this request, not a second look at
/// the bearer token. `require_auth`/`require_role_at_least` have already
/// proven it valid and `admin`-roled by the time a `/api/users/*` handler
/// runs, so this should always succeed - `Unauthorized` here is a defensive
/// fallback (e.g. the account was deleted by another admin between the guard
/// and this read), not an expected path.
async fn acting_user(
    session: &AuthenticatedSession,
    users: &UsersService,
) -> Result<UserIdentity, BantoError> {
    users
        .get_by_username(&session.identity.id)
        .await?
        .ok_or(BantoError::Unauthorized)
}

/// One account on the wire with its stored permissions (Issue #697,
/// user-permissions-plan §6): `UserSummary & { permissions: string[] }`.
/// The `GET /api/users` rows and the `PUT /api/users/{id}` response, and the
/// Tauri `users_list` / `users_update` return the same shape (conventions
/// §1). A response-only wrapper, so [`UserSummary`] itself gets no field
/// (owner decision §8-7). `permissions` are the stored keys, sorted -
/// including ones the app no longer registers (the screen shows those as
/// unregistered). `#[non_exhaustive]`: build it with
/// [`UserWithPermissions::new`].
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct UserWithPermissions {
    #[serde(flatten)]
    pub user: UserSummary,
    pub permissions: Vec<PermissionKey>,
}

impl UserWithPermissions {
    pub fn new(user: UserSummary, permissions: Vec<PermissionKey>) -> Self {
        Self { user, permissions }
    }
}

/// Every account with its stored permissions (Issue #697): the body of
/// `GET /api/users` and the Tauri `users_list`. Two reads (the rows, then
/// every account's permissions at once).
pub async fn list_users_with_permissions(
    users: &UsersService,
) -> Result<Vec<UserWithPermissions>, BantoError> {
    let rows = users.list_users().await?;
    let mut held = users.permissions_by_user().await?;
    Ok(rows
        .into_iter()
        .map(|user| {
            let permissions = held.remove(&user.id).unwrap_or_default();
            UserWithPermissions::new(user, permissions)
        })
        .collect())
}

/// The registered permissions (Issue #697, user-permissions-plan §6): the
/// body of `GET /api/permissions` and the Tauri `permissions_catalog`, in
/// registration order. Empty for the template.
pub fn permission_catalog_entries(users: &UsersService) -> Vec<PermissionEntry> {
    users.permission_catalog().entries().to_vec()
}

async fn users_list(
    State(state): State<UsersAdminState>,
) -> Result<Json<Vec<UserWithPermissions>>, ApiError> {
    Ok(Json(list_users_with_permissions(&state.users).await?))
}

async fn users_create(
    State(state): State<UsersAdminState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Json(body): Json<CreateUserRequest>,
) -> Result<Json<UserIdentityView>, ApiError> {
    let identity = state
        .users
        .create_user_with_password_change(
            &body.username,
            &body.password,
            &body.display_name,
            body.role,
            body.must_change_password,
        )
        .await?;
    record_write(
        &state.audit,
        &actor,
        "create",
        "users",
        Some(&identity.id.to_string()),
        Some(
            banto_admin_services::users::user_create_detail_with_password_change(
                &identity,
                body.must_change_password,
            ),
        ),
    )
    .await;
    Ok(Json(identity.into()))
}

/// `PUT /api/users/{id}`. Issue #697: `permissions` (optional) is applied in
/// the same write as the display name and role (one version check, one
/// bump); the response is the row with its permissions
/// ([`UserWithPermissions`]). The granting admin recorded as `granted_by` is
/// the caller of THIS request - the audit actor of the session
/// `require_auth` validated (ADR-0034 section 3) - and
/// the permissions it writes are the account's stored state only: nothing
/// here touches any session (it still needs the admin floor of this router).
async fn users_update(
    State(state): State<UsersAdminState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(id): Path<i64>,
    Json(body): Json<UpdateUserRequest>,
) -> Result<Json<UserWithPermissions>, ApiError> {
    let permissions = body
        .permissions
        .as_deref()
        .map(PermissionKey::parse_all)
        .transpose()?;
    let outcome = state
        .users
        .update_user_with_permissions(
            id,
            &body.display_name,
            body.role,
            permissions.as_deref(),
            body.version,
            &actor.username,
        )
        .await?;
    record_write(
        &state.audit,
        &actor,
        "update",
        "users",
        Some(&id.to_string()),
        Some(
            banto_admin_services::users::user_update_detail_with_permissions(
                &outcome.previous,
                &outcome.updated,
                &outcome.permission_diff,
            ),
        ),
    )
    .await;
    Ok(Json(UserWithPermissions::new(
        outcome.updated,
        outcome.permissions,
    )))
}

async fn users_reset_password(
    State(state): State<UsersAdminState>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(id): Path<i64>,
    Json(body): Json<ResetPasswordRequest>,
) -> Result<Json<ResetPasswordResponse>, ApiError> {
    let (previous, updated) = state
        .users
        .reset_password_with_password_change(id, &body.new_password, body.must_change_password)
        .await?;
    // Issue #1351: `detail` says only whether the reset moved the "must
    // change the password" mark; never the password.
    record_write(
        &state.audit,
        &actor,
        "password_reset",
        "users",
        Some(&id.to_string()),
        banto_admin_services::users::user_password_reset_detail(&previous, &updated),
    )
    .await;
    Ok(Json(ResetPasswordResponse { success: true }))
}

/// `DELETE /api/users/{id}`. The self-deletion guard needs the caller's own
/// row id ([`UsersService::delete_user`]); a grant session (ADR-0017 §3,
/// e.g. a derived app's admin-equivalent commissioning grant) has a fixed
/// identity and no row, so for it - and ONLY for it, judged by the
/// [`AuthenticatedSession`] `require_auth` validated for this request, never
/// by the identity's name - no acting id is passed. An account session whose
/// row cannot be resolved stays `Unauthorized` as before. The `admin` floor
/// (`require_role_at_least`) and "the last admin cannot be deleted" apply to
/// a grant session unchanged.
async fn users_delete(
    State(state): State<UsersAdminState>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(id): Path<i64>,
    query: Result<axum::extract::Query<UsersDeleteQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<StatusCode, ApiError> {
    // A malformed `version` (`?version=abc`) answers the usual `ErrorBody`
    // (`bad_request`), not axum's plain-text rejection.
    let axum::extract::Query(query) =
        query.map_err(|err| BantoError::BadRequest(err.body_text()))?;
    let acting_id = if session.grant.is_some() {
        None
    } else {
        Some(acting_user(&session, &state.users).await?.id)
    };
    let removed = state
        .users
        .delete_user_checked_returning_previous(id, acting_id, query.version)
        .await?;
    record_write(
        &state.audit,
        &actor,
        "delete",
        "users",
        Some(&id.to_string()),
        Some(banto_admin_services::users::user_delete_detail(&removed)),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

/// What [`set_user_disabled`] did: the audit action and detail of the change
/// (`None` when the account already was in the asked state, so nothing was
/// written and nothing is to be recorded) and the row as it is now.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SetUserDisabled {
    pub audit: Option<(&'static str, serde_json::Value)>,
    pub user: UserSummary,
}

impl SetUserDisabled {
    /// The response: the row with its stored permissions (which this write
    /// does not touch). Call it AFTER recording `audit`, so a failed read
    /// here cannot leave the committed change unrecorded.
    pub async fn into_response(
        self,
        users: &UsersService,
    ) -> Result<UserWithPermissions, BantoError> {
        let permissions = users.permissions_of(self.user.id).await?;
        Ok(UserWithPermissions::new(self.user, permissions))
    }
}

/// Disable or enable account `id` (Issue #1351): the body shared by
/// `PUT /api/users/{id}/disabled` and the Tauri `users_set_disabled`, so both
/// answer the same row and record the same audit row (conventions §1) -
/// action `disable` / `enable` on `users`, detail
/// [`banto_admin_services::users::user_set_disabled_detail`]. The caller
/// authorizes (admin) first, records `audit` after and answers
/// [`SetUserDisabled::into_response`].
///
/// `acting_user_id` is the caller's own row id, `None` only for a validated
/// grant session - see [`UsersService::set_disabled`].
pub async fn set_user_disabled(
    users: &UsersService,
    id: i64,
    disabled: bool,
    acting_user_id: Option<i64>,
    expected_version: Option<i64>,
) -> Result<SetUserDisabled, BantoError> {
    let (previous, updated) = users
        .set_disabled(id, disabled, acting_user_id, expected_version)
        .await?;
    let audit = (previous != updated).then(|| {
        (
            if disabled { "disable" } else { "enable" },
            banto_admin_services::users::user_set_disabled_detail(&previous, &updated),
        )
    });
    Ok(SetUserDisabled {
        audit,
        user: updated,
    })
}

/// `PUT /api/users/{id}/disabled` (Issue #1351): body
/// `{ "disabled": bool, "version"?: number }`, response the row with its
/// permissions like `PUT /api/users/{id}` (a stale `version` is the same
/// `409`). Disabling ends every session of the account. The acting id is
/// resolved as in [`users_delete`]: none for a grant session, and only for it.
async fn users_set_disabled(
    State(state): State<UsersAdminState>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(id): Path<i64>,
    Json(body): Json<SetDisabledRequest>,
) -> Result<Json<UserWithPermissions>, ApiError> {
    let acting_id = if session.grant.is_some() {
        None
    } else {
        Some(acting_user(&session, &state.users).await?.id)
    };
    let outcome =
        set_user_disabled(&state.users, id, body.disabled, acting_id, body.version).await?;
    if let Some((action, detail)) = outcome.audit.clone() {
        record_write(
            &state.audit,
            &actor,
            action,
            "users",
            Some(&id.to_string()),
            Some(detail),
        )
        .await;
    }
    Ok(Json(outcome.into_response(&state.users).await?))
}

/// What [`set_user_must_change_password`] did: the audit action and detail of
/// the change (`None` when the account already was in the asked state, so
/// nothing was written and nothing is to be recorded) and the row as it is
/// now. The twin of [`SetUserDisabled`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SetUserMustChangePassword {
    pub audit: Option<(&'static str, serde_json::Value)>,
    pub user: UserSummary,
}

impl SetUserMustChangePassword {
    /// The response: the row with its stored permissions (which this write
    /// does not touch). Call it AFTER recording `audit`.
    pub async fn into_response(
        self,
        users: &UsersService,
    ) -> Result<UserWithPermissions, BantoError> {
        let permissions = users.permissions_of(self.user.id).await?;
        Ok(UserWithPermissions::new(self.user, permissions))
    }
}

/// Ask account `id` to change its password at its next login, or take that
/// back, while its password stays what it is (Issue #1351): the body shared
/// by `PUT /api/users/{id}/must-change-password` and the Tauri command, so
/// both answer the same row and record the same audit row (conventions §1) -
/// action `require_password_change` / `clear_password_change` on `users`,
/// detail [`banto_admin_services::users::user_set_must_change_password_detail`].
/// The caller authorizes (admin) first, records `audit` after and answers
/// [`SetUserMustChangePassword::into_response`].
///
/// Setting ends every session of the account. `acting_user_id` is the
/// caller's own row id, `None` only for a validated grant session - see
/// [`UsersService::set_must_change_password`].
pub async fn set_user_must_change_password(
    users: &UsersService,
    id: i64,
    required: bool,
    acting_user_id: Option<i64>,
    expected_version: Option<i64>,
) -> Result<SetUserMustChangePassword, BantoError> {
    let (previous, updated) = users
        .set_must_change_password(id, required, acting_user_id, expected_version)
        .await?;
    let audit = (previous != updated).then(|| {
        (
            if required {
                "require_password_change"
            } else {
                "clear_password_change"
            },
            banto_admin_services::users::user_set_must_change_password_detail(&previous, &updated),
        )
    });
    Ok(SetUserMustChangePassword {
        audit,
        user: updated,
    })
}

/// `PUT /api/users/{id}/must-change-password` (Issue #1351): body
/// `{ "mustChangePassword": bool, "version"?: number }`, response the row
/// with its permissions like `PUT /api/users/{id}/disabled` (a stale
/// `version` is the same `409`). The acting id is resolved as in
/// [`users_delete`]: none for a grant session, and only for it.
async fn users_set_must_change_password(
    State(state): State<UsersAdminState>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(id): Path<i64>,
    Json(body): Json<SetMustChangePasswordRequest>,
) -> Result<Json<UserWithPermissions>, ApiError> {
    let acting_id = if session.grant.is_some() {
        None
    } else {
        Some(acting_user(&session, &state.users).await?.id)
    };
    let outcome = set_user_must_change_password(
        &state.users,
        id,
        body.must_change_password,
        acting_id,
        body.version,
    )
    .await?;
    if let Some((action, detail)) = outcome.audit.clone() {
        record_write(
            &state.audit,
            &actor,
            action,
            "users",
            Some(&id.to_string()),
            Some(detail),
        )
        .await;
    }
    Ok(Json(outcome.into_response(&state.users).await?))
}

/// What [`end_user_sessions`] did: the audit action and detail to record,
/// and the account's id and NEW epoch - what the caller needs to keep its
/// own session when it ended its own account's sessions.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct EndUserSessions {
    pub audit: (&'static str, serde_json::Value),
    pub user_id: i64,
    pub new_epoch: i64,
}

impl EndUserSessions {
    /// The epoch to re-bind the caller's own session to, if it may stay
    /// (Issue #1363, S3): only when the caller is the account whose sessions
    /// were ended AND the new epoch is exactly one past the epoch the caller
    /// was validated with for this request. Anything else - another account,
    /// or another change of the caller's account in between (a role change, a
    /// reset, a disabling) - is `None`: the caller's session ends like the
    /// others. The caller compares-and-sets with the stamp it was validated
    /// with; it never reads the account again to adopt a newer epoch.
    pub fn rebind_for(&self, validated: SessionStamp) -> Option<i64> {
        (validated.account_id == self.user_id && self.new_epoch == validated.auth_epoch + 1)
            .then_some(self.new_epoch)
    }

    /// The REST side of "keep the caller's own session": re-bind `token` -
    /// the bearer token of the request - when [`EndUserSessions::rebind_for`]
    /// allows it for `validated`, the stamp `require_auth` validated the
    /// request with (`None` for a grant session, which has no account).
    /// Returns whether the session was kept.
    pub fn keep_session(
        &self,
        auth: &AuthState,
        token: &str,
        validated: Option<SessionStamp>,
    ) -> bool {
        match validated.and_then(|stamp| Some((stamp, self.rebind_for(stamp)?))) {
            Some((stamp, new_epoch)) => auth.rotate_session_epoch(token, stamp, new_epoch),
            None => false,
        }
    }
}

/// End every session of account `id` (Issue #1363): the body shared by
/// `POST /api/users/{id}/end-sessions` and the Tauri `users_end_sessions`, so
/// both record the same audit row (conventions §1) - action `end_sessions` on
/// `users`, detail [`banto_admin_services::users::user_end_sessions_detail`].
/// The caller authorizes (admin) first and records `audit` after; a failed
/// audit write does not undo the revocation.
///
/// The account's epoch advances ([`UsersService::end_sessions`]), so its
/// sessions end everywhere: this server, other servers of the same database,
/// the desktop window. Not a lock-out - the person can log in again.
pub async fn end_user_sessions(
    users: &UsersService,
    id: i64,
) -> Result<EndUserSessions, BantoError> {
    let (user, new_epoch) = users.end_sessions(id).await?;
    Ok(EndUserSessions {
        audit: (
            "end_sessions",
            banto_admin_services::users::user_end_sessions_detail(&user),
        ),
        user_id: user.id,
        new_epoch,
    })
}

#[derive(Debug, Serialize)]
struct EndSessionsResponse {
    success: bool,
}

/// `POST /api/users/{id}/end-sessions` (Issue #1363): no body, response
/// `{ "success": true }`. When the caller ended its OWN account's sessions,
/// the session of this request is kept (re-bound to the new epoch, like after
/// `change-password`) - "log out my other devices" - under the condition of
/// [`EndUserSessions::rebind_for`]. A grant session has no account, so
/// nothing is kept for it.
async fn users_end_sessions(
    State(state): State<UsersAdminState>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Json<EndSessionsResponse>, ApiError> {
    let outcome = end_user_sessions(&state.users, id).await?;
    if let Some(token) = bearer_token(&headers) {
        outcome.keep_session(&state.auth, token, session.stamp);
    }
    let (action, detail) = outcome.audit;
    record_write(
        &state.audit,
        &actor,
        action,
        "users",
        Some(&id.to_string()),
        Some(detail),
    )
    .await;
    Ok(Json(EndSessionsResponse { success: true }))
}

/// `GET /api/permissions` (Issue #697, user-permissions-plan §6): the
/// permissions the app registered (`UsersService::permission_catalog`), in
/// registration order, for the admin screen's checkboxes. Empty for the
/// template. Admin only (it rides on this router's floor), like the Tauri
/// `permissions_catalog`.
async fn permissions_list(State(state): State<UsersAdminState>) -> Json<Vec<PermissionEntry>> {
    Json(permission_catalog_entries(&state.users))
}

/// `/api/users/*` (spec M10): `admin`-only account management. Guarded the
/// same way `items_write_router` is (`require_auth` then
/// `require_role_at_least`), just with `Role::Admin` as the floor. Also
/// serves `GET /api/permissions` (Issue #697) under the same floor.
///
/// These routes set "this account must change its password first" (Issue
/// #1351), so building them also makes `auth` - every clone of it - enforce
/// that: an `AuthState` with no
/// [`AuthState::with_password_change_reader`] gets
/// [`user_password_change_reader`] over `users`. One the app installed stays.
pub fn users_router(users: UsersService, audit: AuditLogService, auth: AuthState) -> Router {
    auth.ensure_password_change_reader(user_password_change_reader(users.clone()));
    let state = UsersAdminState {
        users,
        audit: audit.clone(),
        auth: auth.clone(),
    };
    Router::new()
        .route("/api/users", get(users_list).post(users_create))
        .route(
            "/api/users/{id}",
            axum::routing::put(users_update).delete(users_delete),
        )
        .route("/api/users/{id}/reset-password", post(users_reset_password))
        .route(
            "/api/users/{id}/disabled",
            axum::routing::put(users_set_disabled),
        )
        .route(
            "/api/users/{id}/must-change-password",
            axum::routing::put(users_set_must_change_password),
        )
        .route("/api/users/{id}/end-sessions", post(users_end_sessions))
        .route("/api/permissions", get(permissions_list))
        .with_state(state)
        .layer(middleware::from_fn_with_state(
            RoleGuard {
                auth: auth.clone(),
                min: Role::Admin,
                resource: "users",
                audit,
            },
            require_role_at_least,
        ))
        .layer(middleware::from_fn_with_state(auth, require_auth))
}
