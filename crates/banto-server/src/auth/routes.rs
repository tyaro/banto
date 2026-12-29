use std::net::SocketAddr;

use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{header, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use banto_core::ErrorBody;
use serde::{Deserialize, Serialize};

use super::*;

/// The connection's peer address, as an extractor that never rejects. Yields
/// `Some` when the server was started with
/// `into_make_service_with_connect_info::<SocketAddr>()` (production, see
/// `server::start`), and `None` otherwise - notably `tower`'s `oneshot` in
/// tests, which serves a router with no connect-info layer. axum 0.8's
/// [`ConnectInfo`] is only a required extractor (there is no
/// `Option<ConnectInfo<..>>`), so the login handler wraps it here rather than
/// failing the whole request when the peer address is unavailable. Shared
/// with the grant route and the status route ([`crate::grant`],
/// [`crate::routes`]), which judge `require_loopback_peer` with it.
pub(crate) struct MaybePeerAddr(pub(crate) Option<SocketAddr>);

impl<S: Send + Sync> FromRequestParts<S> for MaybePeerAddr {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(MaybePeerAddr(
            parts
                .extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map(|info| info.0),
        ))
    }
}

pub(crate) fn unauthorized_response() -> Response {
    (StatusCode::UNAUTHORIZED, Json(ErrorBody::Unauthorized)).into_response()
}

pub(crate) fn bearer_token(req: &Request) -> Option<&str> {
    req.headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
}

/// Extract an HTTP bearer only for its registered device, when bound.
pub(crate) fn request_token<'a>(auth: &AuthState, req: &'a Request) -> Option<&'a str> {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0);
    bearer_token(req).filter(|token| auth.allows_peer(token, peer))
}

/// Axum middleware: reject the request with `401 { "kind": "unauthorized" }`
/// (banto-core's [`ErrorBody`]) unless `Authorization: Bearer <token>`
/// carries a currently-valid token. Apply with
/// `middleware::from_fn_with_state(auth_state, require_auth)` so the guarded
/// router does not need `AuthState` as its own `State` type (this keeps
/// composition with other routers/state simple, spec §11 rest.rs).
///
/// Issue #204: validation is [`AuthState::authenticate`], so with a
/// [`SessionLookup`] installed the account is re-read on every request - a
/// deleted/re-keyed account's token gets `401` here and is revoked, and a
/// store failure is an error response (not a pass). The validated
/// [`AuthenticatedSession`] (current identity) is inserted into the request's
/// extensions for the guards and handlers behind this middleware.
///
/// Issue #697: so are the session's per-user permissions, as a
/// [`SessionPermissions`] ([`AuthState::session_permissions`]: read for an
/// account session through the installed reader, none for a grant session
/// or without a reader). A handler takes them with
/// `Extension<SessionPermissions>`; a store failure fails the request.
///
/// Issue #935: a handler behind this middleware can also take a
/// [`crate::sse::SseContext`] to open its own SSE stream; the stream's
/// re-checks run against the `AuthState` given to this middleware, for the
/// token this middleware validated, and are counted from the moment this
/// authorization finished.
///
/// ADR-0034 section 6: the authorization is serialized with the auth mode
/// to its end ([`AuthState::authenticate_with_permissions`]: the mode's
/// generation is compared once more after the account lookup AND the
/// permissions read), right before the audit-actor snapshot is made. An
/// account session whose request was still being authorized when
/// [`AuthState::switch_auth_mode`] completed gets `401`; a request that
/// already passed this point is not interrupted and runs to the end as the
/// actor of its snapshot (conventions section 1).
///
/// Issue #1351: a valid session whose account must change its password is
/// answered `403` with [`PASSWORD_CHANGE_REQUIRED_KIND`]
/// ([`AuthState::with_password_change_reader`]); the inner handler does not
/// run and nothing is put into the extensions. Not audited (like a `401`):
/// the session is not denied for what it is, and the row would repeat for
/// every request of a screen that has not noticed yet.
pub async fn require_auth(State(auth): State<AuthState>, mut req: Request, next: Next) -> Response {
    let Some(token) = request_token(&auth, &req).map(str::to_owned) else {
        return unauthorized_response();
    };
    let authorized = match auth.authorize_gated(&token).await {
        Ok(Some(authorized)) => authorized.enforce(),
        Ok(None) => return unauthorized_response(),
        Err(err) => return crate::ApiError(err).into_response(),
    };
    match authorized {
        Ok((session, permissions)) => {
            // ADR-0034 section 3: the audit actor is decided HERE, once, from
            // the session that was just authorized. Handlers and guards hand
            // this snapshot to the audit log; nothing looks the token up
            // again when the row is written.
            req.extensions_mut().insert(auth.audit_actor(&session));
            // Issue #935: bind an app stream opened behind this middleware
            // to THIS authorization as one bundle - the state that made it,
            // the token it validated, the session and permissions it
            // returned, and the moment it finished (taken here, before the
            // inner handler awaits anything). The stream's re-checks use
            // exactly this state and this token (the `Authorization` header
            // is not read again), and its first one is due one interval
            // after this moment. Inserted together with the session, never
            // without it.
            req.extensions_mut().insert(crate::sse::SseAuthBinding::new(
                auth.clone(),
                token,
                session.clone(),
                permissions.clone(),
            ));
            req.extensions_mut().insert(session);
            req.extensions_mut().insert(permissions);
            next.run(req).await
        }
        Err(PasswordChangePending) => password_change_required_response(),
    }
}

/// The `kind` of the `403` a session gets while its account must change its
/// password (Issue #1351), and the `result` an issuer answers a joining
/// app's login with for such an account (ADR-0042). Public so the desktop
/// command path uses the very same word.
pub const PASSWORD_CHANGE_REQUIRED_KIND: &str = "password_change_required";

/// `message` of the `403` with [`PASSWORD_CHANGE_REQUIRED_KIND`].
pub const PASSWORD_CHANGE_REQUIRED_MESSAGE: &str =
    "パスワードの変更が必要です。パスワードを変更してから、もう一度操作してください。";

/// `LoginResponse.error` of a joining app's login refused because the issuer
/// answered that the account must change its password (Issue #1351, D6): a
/// joining app has no route to change a password. Public so the desktop
/// command path of a joining app answers with the very same text.
pub const LOGIN_PASSWORD_CHANGE_REQUIRED_MESSAGE: &str =
    "パスワードの変更が必要です。利用者を管理しているアプリでパスワードを変更してから、もう一度ログインしてください。";

/// The body of the `403` above: the `{kind,message}` shape of banto-core's
/// [`ErrorBody`] with a `kind` of its own, like `IdentityUnavailableBody`
/// and for the same reason (a new `ErrorBody` variant would reach every
/// consumer's exhaustive `switch (body.kind)`).
#[derive(Debug, Serialize)]
struct PasswordChangeRequiredBody {
    kind: &'static str,
    message: &'static str,
}

/// `403 { "kind": "password_change_required", "message": ... }`: the answer
/// of [`require_auth`] and of this crate's guards to a session whose account
/// must change its password first (Issue #1351).
pub(crate) fn password_change_required_response() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(PasswordChangeRequiredBody {
            kind: PASSWORD_CHANGE_REQUIRED_KIND,
            message: PASSWORD_CHANGE_REQUIRED_MESSAGE,
        }),
    )
        .into_response()
}

/// `LoginResponse.error` of a login refused because the state is in
/// [`AuthMode::NoLogin`] (ADR-0034 section 6). Public so the desktop command
/// path answers with the very same text.
pub const LOGIN_DISABLED_MESSAGE: &str =
    "ログイン不要モード中はアカウントでログインできません。設定で通常のログインに戻してください";

/// The `kind` of a `503` that says a joining app could not reach the issuer
/// holding its users (ADR-0042 stage B5a; outcome 3 of decision 6). Public
/// (with the three constants below) so a desktop command path of a joining
/// app answers with the very same words.
pub const IDENTITY_UNREACHABLE_KIND: &str = "identity_unreachable";

/// The `kind` of a `503` that says the issuer's answer could not be verified
/// (ADR-0042 stage B5a; outcome 4 of decision 6).
pub const IDENTITY_UNVERIFIED_KIND: &str = "identity_unverified";

/// `message` of a login refused with [`IDENTITY_UNREACHABLE_KIND`].
pub const LOGIN_IDENTITY_UNREACHABLE_MESSAGE: &str =
    "利用者管理につながらないため、ログインできません。しばらくしてからもう一度お試しください。";

/// `message` of a login refused with [`IDENTITY_UNVERIFIED_KIND`].
pub const LOGIN_IDENTITY_UNVERIFIED_MESSAGE: &str =
    "利用者管理の応答を確かめられないため、ログインできません。管理者に連絡してください。";

/// `message` of `GET /api/auth/identity` refused with
/// [`IDENTITY_UNVERIFIED_KIND`] (the session's review could not be verified).
pub const SESSION_IDENTITY_UNVERIFIED_MESSAGE: &str =
    "利用者管理の応答を確かめられないため、この要求を断りました。管理者に連絡してください。";

/// The body of the `503`s above: the same `{kind,message}` shape as
/// banto-core's [`ErrorBody`], with a `kind` of its own. NOT an `ErrorBody`
/// variant on purpose: these are answers of a joining app's auth routes
/// only, and a new variant there would reach every consumer's exhaustive
/// `switch (body.kind)` (`packages/admin-core/src/errors.ts`).
#[derive(Debug, Serialize)]
struct IdentityUnavailableBody {
    kind: &'static str,
    message: &'static str,
}

fn identity_unavailable_response(kind: &'static str, message: &'static str) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(IdentityUnavailableBody { kind, message }),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
    /// LAN "Remember me" checkbox (spec M11). Defaults to `false` so older
    /// frontend builds that do not send this field at all keep today's
    /// regular-`TokenPolicy` behavior unchanged.
    #[serde(default)]
    remember: bool,
}

#[derive(Debug, Serialize)]
struct LoginResponse {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<String>,
}

/// `POST /api/auth/login` (spec §11.1/§11.2). Three outcomes:
/// - success -> `200 {success:true, token}`.
/// - wrong credentials -> `200 {success:false, error}` (unchanged legacy
///   shape the frontend's `HttpAuthProvider.login` reads directly).
/// - too many recent failures -> `429` with a banto-core [`ErrorBody::Other`]
///   body carrying a Japanese message. `429`'s body is the `{kind,message}`
///   error shape (not `LoginResponse`) on purpose: the frontend treats any
///   non-2xx as an error and surfaces `ErrorBody::message`, so the lockout
///   reason reaches the user as `{success:false, error}` without any frontend
///   change (`packages/admin-core/src/providers/http.ts`).
///
/// The peer address (for the lockout key) comes from `ConnectInfo`, made
/// optional so callers that serve without
/// `into_make_service_with_connect_info` (e.g. `tower`'s `oneshot` in tests)
/// still work - they simply fall back to a username-only lockout key.
async fn login_handler(
    State(auth): State<AuthState>,
    MaybePeerAddr(peer): MaybePeerAddr,
    Json(body): Json<LoginRequest>,
) -> Response {
    match auth
        .login_rate_limited(
            peer.map(|addr| addr.ip()),
            &body.username,
            &body.password,
            body.remember,
        )
        .await
    {
        LoginOutcome::Success(token) => Json(LoginResponse {
            success: true,
            error: None,
            token: Some(token),
        })
        .into_response(),
        LoginOutcome::InvalidCredentials => Json(LoginResponse {
            success: false,
            error: Some("ユーザー名またはパスワードが違います".to_string()),
            token: None,
        })
        .into_response(),
        // ADR-0034 section 6: the same `200 {success:false, error}` shape as
        // wrong credentials (the login screen shows `error`), and the same
        // wording as the desktop command's refusal in no-login mode.
        LoginOutcome::LoginDisabled => Json(LoginResponse {
            success: false,
            error: Some(LOGIN_DISABLED_MESSAGE.to_string()),
            token: None,
        })
        .into_response(),
        // Issue #1351 (D6), a joining app only: the same `200
        // {success:false, error}` shape, so the login screen shows the
        // sentence as it shows a wrong password.
        LoginOutcome::PasswordChangeRequired => Json(LoginResponse {
            success: false,
            error: Some(LOGIN_PASSWORD_CHANGE_REQUIRED_MESSAGE.to_string()),
            token: None,
        })
        .into_response(),
        LoginOutcome::RateLimited { retry_after } => {
            let seconds = retry_after.as_secs().max(1);
            let message = format!(
                "ログインの失敗が続いたため、一時的にロックされています。約{seconds}秒後にもう一度お試しください。"
            );
            (
                StatusCode::TOO_MANY_REQUESTS,
                [(header::RETRY_AFTER, seconds.to_string())],
                Json(ErrorBody::Other { message }),
            )
                .into_response()
        }
        // Issue #204: same `{kind,message}` shape as the 429 above, so the
        // frontend surfaces the message without any change.
        LoginOutcome::Unavailable => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ErrorBody::Other {
                message: "アカウントの状態を確認できませんでした。もう一度お試しください。"
                    .to_string(),
            }),
        )
            .into_response(),
        // ADR-0042 stage B5a: a joining app tells its login screen WHY the
        // issuer's judgment is missing - not reachable (retrying helps) or
        // not verifiable (it does not) - with a `kind` of its own. The own
        // account `503` above keeps its shape and wording.
        LoginOutcome::IdentityUnreachable => identity_unavailable_response(
            IDENTITY_UNREACHABLE_KIND,
            LOGIN_IDENTITY_UNREACHABLE_MESSAGE,
        ),
        LoginOutcome::IdentityUnverified => identity_unavailable_response(
            IDENTITY_UNVERIFIED_KIND,
            LOGIN_IDENTITY_UNVERIFIED_MESSAGE,
        ),
    }
}

async fn logout_handler(State(auth): State<AuthState>, req: Request) -> StatusCode {
    if let Some(token) = request_token(&auth, &req) {
        auth.logout(token);
    }
    StatusCode::OK
}

/// The session behind the request's bearer token, validated the same way
/// [`require_auth`] does (Issue #204) - `check`/`identity` are not behind
/// that middleware, and must not report a revoked session as live.
/// (Takes the token as an owned `String`: a `&Request` held across the
/// `.await` would make the handler future `!Send`.)
///
/// Issue #1351: `check` answers `true` for a session whose account must
/// change its password - it IS logged in, and the screen needs to know that
/// to show the change form (`identity` tells it why nothing else works).
async fn authenticated_session(
    auth: &AuthState,
    token: Option<String>,
) -> Result<Option<AuthenticatedSession>, crate::ApiError> {
    let Some(token) = token else {
        return Ok(None);
    };
    Ok(auth
        .authenticate_gated(&token)
        .await?
        .map(|authorized| authorized.allowing_password_change().0))
}

async fn check_handler(
    State(auth): State<AuthState>,
    req: Request,
) -> Result<Json<bool>, crate::ApiError> {
    let token = request_token(&auth, &req).map(str::to_owned);
    Ok(Json(authenticated_session(&auth, token).await?.is_some()))
}

/// The `GET /api/auth/identity` body (Issue #697): the session as before
/// (`Identity & { kind }`) plus its `permissions` (sorted keys). A
/// response-only type, so [`AuthenticatedSession`] itself gets no field.
///
/// ADR-0042 stage B5a: a joining app's account session also carries
/// `identityLink` (`identity_joiner::IdentityLink`) - whether its last review
/// reached the issuer, and how long ago the issuer last vouched for it. The
/// key is absent for every other session (an own account, a grant) and in a
/// build without the feature `identity`.
#[derive(Serialize)]
struct IdentityResponse {
    #[serde(flatten)]
    session: AuthenticatedSession,
    permissions: SessionPermissions,
    #[cfg(feature = "identity")]
    #[serde(rename = "identityLink", skip_serializing_if = "Option::is_none")]
    identity_link: Option<super::identity_joiner::IdentityLink>,
    /// Issue #1351: `true` while the session's account must change its
    /// password (every route but `check`, `identity`, `change-password` and
    /// `logout` answers `403` [`PASSWORD_CHANGE_REQUIRED_KIND`]). The key is
    /// absent otherwise. `permissions` is empty while it is `true`.
    #[serde(
        rename = "passwordChangeRequired",
        skip_serializing_if = "std::ops::Not::not"
    )]
    password_change_required: bool,
}

/// `GET /api/auth/identity`: the [`AuthenticatedSession`] (serialized as
/// `Identity & { kind }` - the grant kind or `"account"`, ADR-0017) with its
/// `permissions` (Issue #697, for the screen to hide what the user cannot
/// do; the server still decides), or `null`.
///
/// `null` also for a session whose auth-mode generation ended while its
/// permissions were being read (ADR-0034 section 6): the same single
/// authorization as [`require_auth`],
/// [`AuthState::authenticate_with_permissions`].
///
/// Issue #1351: a session whose account must change its password is answered
/// here (it has to learn why everything else is refused):
/// `passwordChangeRequired: true`, and `permissions` empty - it can use none
/// of them until the password is changed, and a client that reads "holds
/// permission X" as "may do X" is not told so in the meantime.
///
/// ADR-0042 stage B5a, a joining app (feature `identity`): the same one
/// authorization, and
/// - a session passing on its last assertion because the issuer is not
///   reachable (outcome 3) answers `200` with `identityLink.state` =
///   `"unreachable"`;
/// - a session whose review could not be verified (outcome 4) is refused as
///   everywhere else, but HERE with `503` and the `kind`
///   [`IDENTITY_UNVERIFIED_KIND`] (`require_auth` keeps answering `500`), so
///   the screen can tell it from any other failure of this route.
async fn identity_handler(State(auth): State<AuthState>, req: Request) -> Response {
    let Some(token) = request_token(&auth, &req).map(str::to_owned) else {
        return Json(None::<IdentityResponse>).into_response();
    };
    #[cfg(feature = "identity")]
    if let Some(checked) = auth.authenticate_external_with_link(&token).await {
        use super::identity_joiner::ExternalRefusal;
        return match checked {
            Ok(Some((session, permissions, identity_link))) => Json(Some(IdentityResponse {
                session,
                permissions,
                identity_link,
                password_change_required: false,
            }))
            .into_response(),
            Ok(None) => Json(None::<IdentityResponse>).into_response(),
            Err(ExternalRefusal::Unverifiable) => identity_unavailable_response(
                IDENTITY_UNVERIFIED_KIND,
                SESSION_IDENTITY_UNVERIFIED_MESSAGE,
            ),
            Err(refusal @ ExternalRefusal::Busy) => crate::ApiError(refusal.into()).into_response(),
        };
    }
    match auth.authorize_gated(&token).await {
        Ok(Some(authorized)) => {
            let ((session, permissions), password_change_required) =
                authorized.allowing_password_change();
            Json(Some(IdentityResponse {
                session,
                permissions,
                #[cfg(feature = "identity")]
                identity_link: None,
                password_change_required,
            }))
            .into_response()
        }
        Ok(None) => Json(None::<IdentityResponse>).into_response(),
        Err(err) => crate::ApiError(err).into_response(),
    }
}

/// Build the `/api/auth/*` routes (spec §11, mirrors `src-tauri`'s
/// `auth_login`/`auth_logout`/`auth_check`/`auth_identity` commands and
/// `packages/admin-core/src/provider.ts::AuthProvider`):
///
/// - `POST /api/auth/login` — `{ username, password, remember? }` -> `{ success, error?, token? }`.
///   The token travels in the JSON body (not a cookie) since a LAN HTTP
///   server has no secure-cookie story; the frontend stores it and attaches
///   it as `Authorization: Bearer <token>` on every other request. Repeated
///   failures are rate-limited to a `429` (spec §11.2, see [`login_handler`]).
///   `remember` (spec M11, defaults to `false` when omitted) issues a
///   long-lived token evaluated against [`AuthState`]'s `remembered_policy`
///   instead of its regular `token_policy` (see [`TokenPolicy::remembered_default`]).
/// - `POST /api/auth/logout` — invalidates the bearer token on the request.
/// - `GET /api/auth/check` — `bool`, whether the bearer token is valid.
/// - `GET /api/auth/identity` — `(Identity & { kind: string }) | null`
///   (`kind` = the grant kind or `"account"`, ADR-0017). A joining app's
///   account session adds `identityLink` (ADR-0042 stage B5a).
///
/// `GET /api/auth/status`
/// and `POST /api/auth/change-password` are NOT here: those need the app
/// crate's `UsersService` directly, so they are composed alongside this
/// router in `admin-template-core::rest::api_router` instead (this crate
/// stays resource/credential-store-agnostic).
pub fn auth_routes(auth: AuthState) -> Router {
    Router::new()
        .route("/api/auth/login", post(login_handler))
        .route("/api/auth/logout", post(logout_handler))
        .route("/api/auth/check", get(check_handler))
        .route("/api/auth/identity", get(identity_handler))
        .with_state(auth)
}
