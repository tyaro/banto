//! Opt-in API credentials (#1295). Management uses the ordinary admin
//! guards. Only a business route that explicitly opts in accepts a token.
use super::*;
pub use banto_admin_services::machine_tokens::{
    IssuedMachineToken, MachineTokenInfo, MachineTokenInput, MACHINE_TOKEN_PREFIX,
};

const RESOURCE: &str = "machine_tokens";

#[derive(Serialize)]
pub struct MachineTokenList {
    pub enabled: bool,
    pub tokens: Vec<MachineTokenInfo>,
}

#[derive(Clone)]
pub struct MachineTokens {
    settings: SettingsService,
    enabled: bool,
}

impl MachineTokens {
    pub fn from_env(settings: &SettingsService) -> Self {
        Self::new(
            settings,
            std::env::var("BANTO_MACHINE_TOKENS").as_deref() == Ok("1"),
        )
    }

    pub fn new(settings: &SettingsService, enabled: bool) -> Self {
        Self {
            settings: settings.clone(),
            enabled,
        }
    }

    // Only authenticated administrators manage keys. This excludes grants
    // and the desktop's no-login session, even with an admin role.
    pub fn for_account(mut self, is_account: bool) -> Self {
        self.enabled &= is_account;
        self
    }

    pub async fn list(&self) -> Result<MachineTokenList, BantoError> {
        let enabled = self.enabled;
        let tokens = if enabled {
            self.settings.machine_tokens().await?
        } else {
            Vec::new()
        };
        Ok(MachineTokenList { enabled, tokens })
    }

    async fn check(
        &self,
        actor: &AuditActor,
        audit: &AuditLogService,
        origin: &str,
    ) -> Result<(), BantoError> {
        if self.enabled {
            return Ok(());
        }
        record_denied_as(audit, actor, origin, RESOURCE, None).await;
        Err(BantoError::Forbidden)
    }

    pub async fn issue(
        &self,
        actor: &AuditActor,
        audit: &AuditLogService,
        origin: &str,
        input: MachineTokenInput,
    ) -> Result<IssuedMachineToken, BantoError> {
        self.check(actor, audit, origin).await?;
        let issued = self.settings.issue_machine_token(input).await?;
        let detail = json!({
            "name": issued.info.name,
            "role": issued.info.role,
            "expiresAt": issued.info.expires_at
        });
        record_write_as(
            audit,
            Some(actor),
            origin,
            "create",
            RESOURCE,
            Some(&issued.info.id),
            Some(detail),
        )
        .await;
        Ok(issued)
    }

    pub async fn revoke(
        &self,
        actor: &AuditActor,
        audit: &AuditLogService,
        origin: &str,
        id: &str,
    ) -> Result<(), BantoError> {
        self.check(actor, audit, origin).await?;
        self.settings.revoke_machine_token(id).await?;
        record_write_as(
            audit,
            Some(actor),
            origin,
            "delete",
            RESOURCE,
            Some(id),
            None,
        )
        .await;
        Ok(())
    }

    /// Only for a route with an explicit machine allowlist. No entry is
    /// created in the account/grant session table. No SSE or UI credentials.
    pub async fn authenticate(
        &self,
        token: &str,
    ) -> Result<(AuthenticatedSession, AuditActor), BantoError> {
        if !self.enabled {
            return Err(BantoError::Unauthorized);
        }
        let (name, role) = self
            .settings
            .use_machine_token(token)
            .await?
            .ok_or(BantoError::Unauthorized)?;
        let actor = AuditActor {
            username: name.clone(),
            role: role.to_string(),
            kind: "machine".into(),
            id: None,
            uid: None,
        };
        let session = AuthenticatedSession {
            identity: Identity {
                id: name.clone(),
                name,
                role: role.to_string(),
                account_id: None,
            },
            grant: Some(crate::GrantKind::new("machine")?),
            stamp: None,
            audit_as_builtin_admin: false,
        };
        Ok((session, actor))
    }
}

/// State of [`require_auth_or_machine`]: the ordinary auth state, the machine
/// credentials, and the routes of this router a machine may call.
#[derive(Clone)]
pub struct MachineAccess {
    pub auth: AuthState,
    pub tokens: MachineTokens,
    /// `(method, MatchedPath)` pairs, e.g. `("GET", "/api/items/{id}")`.
    pub routes: &'static [(&'static str, &'static str)],
}

/// [`require_auth`] that also accepts a machine token on the routes listed in
/// [`MachineAccess::routes`]. A bearer starting with `bmt_` is answered `401`
/// on any other method or path, when the request has no
/// [`MatchedPath`](axum::extract::MatchedPath), and while the feature is
/// disabled; a store failure is an error. Every other request is handled by
/// [`require_auth`] unchanged.
///
/// An accepted token inserts [`AuditActor`] and [`AuthenticatedSession`], so
/// [`require_role_at_least`] and [`record_write`] work behind it. It inserts
/// no [`SessionPermissions`] and no SSE binding.
pub async fn require_auth_or_machine(
    State(access): State<MachineAccess>,
    mut req: axum::extract::Request,
    next: middleware::Next,
) -> Result<Response, ApiError> {
    let Some(token) =
        bearer_token(req.headers()).filter(|token| token.starts_with(MACHINE_TOKEN_PREFIX))
    else {
        return Ok(require_auth(State(access.auth), req, next).await);
    };
    let method = req.method().as_str();
    let allowed = req
        .extensions()
        .get::<axum::extract::MatchedPath>()
        .is_some_and(|path| access.routes.contains(&(method, path.as_str())));
    if !allowed {
        return Err(BantoError::Unauthorized.into());
    }
    let (session, actor) = access.tokens.authenticate(token).await?;
    req.extensions_mut().insert(actor);
    req.extensions_mut().insert(session);
    Ok(next.run(req).await)
}

#[derive(Clone)]
struct Management {
    tokens: MachineTokens,
    audit: AuditLogService,
}
async fn list(
    State(s): State<Management>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
) -> Result<Json<MachineTokenList>, ApiError> {
    Ok(Json(
        s.tokens.for_account(session.grant.is_none()).list().await?,
    ))
}
async fn issue(
    State(s): State<Management>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Json(input): Json<MachineTokenInput>,
) -> Result<Response, ApiError> {
    let issued = s
        .tokens
        .for_account(session.grant.is_none())
        .issue(&actor, &s.audit, "rest", input)
        .await?;
    Ok((
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(issued),
    )
        .into_response())
}
async fn revoke(
    State(s): State<Management>,
    axum::Extension(session): axum::Extension<AuthenticatedSession>,
    axum::Extension(actor): axum::Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    s.tokens
        .for_account(session.grant.is_none())
        .revoke(&actor, &s.audit, "rest", &id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn machine_tokens_router(
    tokens: MachineTokens,
    audit: AuditLogService,
    auth: AuthState,
) -> Router {
    Router::new()
        .route("/api/machine-tokens", get(list).post(issue))
        .route("/api/machine-tokens/{id}", axum::routing::delete(revoke))
        .with_state(Management {
            tokens,
            audit: audit.clone(),
        })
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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use banto_storage::Db;
    use tower::ServiceExt;

    const ROUTES: &[(&str, &str)] = &[("GET", "/api/things/{id}")];

    struct Setup {
        db: Db,
        settings: SettingsService,
        auth: AuthState,
        token: String,
    }

    /// In-memory SQLite with the one table the check reads (the app owns the
    /// migrations) and one viewer token.
    async fn setup() -> Setup {
        let db = Db::connect_sqlite_memory().await.expect("in-memory sqlite");
        sqlx::query(
            "CREATE TABLE machine_tokens (
                id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL UNIQUE,
                role TEXT NOT NULL, verifier TEXT NOT NULL UNIQUE,
                expires_at INTEGER, last_used_at INTEGER,
                revoked BOOLEAN NOT NULL DEFAULT FALSE
            )",
        )
        .execute(db.as_sqlite().expect("sqlite handle"))
        .await
        .expect("create machine_tokens");
        let settings = SettingsService::new(db.clone());
        let input = serde_json::from_value(json!({"name": "reader", "role": "viewer"}))
            .expect("token input");
        let token = settings
            .issue_machine_token(input)
            .await
            .expect("issue")
            .token;
        let auth = AuthState::new(
            |_, _| Box::pin(async { None }),
            SessionValidation::DisabledNoRevocation,
        );
        Setup {
            db,
            settings,
            auth,
            token,
        }
    }

    async fn whoami(session: axum::Extension<AuthenticatedSession>) -> String {
        session.identity.id.clone()
    }

    async fn actor(actor: axum::Extension<AuditActor>) -> String {
        format!("{}:{}:{}", actor.kind, actor.username, actor.role)
    }

    /// One allowed route, a disallowed method on it, a disallowed path, and a
    /// fallback (a request without `MatchedPath`).
    fn router(setup: &Setup, enabled: bool) -> Router {
        let access = MachineAccess {
            auth: setup.auth.clone(),
            tokens: MachineTokens::new(&setup.settings, enabled),
            routes: ROUTES,
        };
        Router::new()
            .route("/api/things/{id}", get(actor).delete(whoami))
            .route("/api/others/{id}", get(whoami))
            .fallback(whoami)
            .layer(middleware::from_fn_with_state(
                access,
                require_auth_or_machine,
            ))
    }

    async fn call(router: Router, method: &str, path: &str, token: &str) -> (StatusCode, String) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("Authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .expect("request");
        let response = router.oneshot(request).await.expect("response");
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn a_machine_token_passes_only_the_listed_method_and_path() {
        let setup = setup().await;
        let router = router(&setup, true);
        assert_eq!(
            call(router.clone(), "GET", "/api/things/1", &setup.token).await,
            (StatusCode::OK, "machine:reader:viewer".to_string())
        );
        for (method, path) in [
            ("DELETE", "/api/things/1"),
            ("GET", "/api/others/1"),
            // No `MatchedPath`: the fallback.
            ("GET", "/api/unknown"),
        ] {
            let (status, _) = call(router.clone(), method, path, &setup.token).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        }
        let (status, _) = call(router, "GET", "/api/things/1", "bmt_unknown").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    /// Two resources of one app: the token of the opted-in one is refused by
    /// the one that keeps plain `require_auth`.
    #[tokio::test]
    async fn a_machine_token_is_refused_by_a_router_that_did_not_opt_in() {
        let setup = setup().await;
        let plain = Router::new().route("/api/plain/{id}", get(whoami)).layer(
            middleware::from_fn_with_state(setup.auth.clone(), require_auth),
        );
        let opted_in = Router::new().route("/api/things/{id}", get(actor)).layer(
            middleware::from_fn_with_state(
                MachineAccess {
                    auth: setup.auth.clone(),
                    tokens: MachineTokens::new(&setup.settings, true),
                    routes: ROUTES,
                },
                require_auth_or_machine,
            ),
        );
        let app = opted_in.merge(plain);
        let (status, _) = call(app.clone(), "GET", "/api/things/1", &setup.token).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = call(app, "GET", "/api/plain/1", &setup.token).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn disabled_or_a_store_failure_lets_no_machine_token_through() {
        let setup = setup().await;
        let (status, _) = call(router(&setup, false), "GET", "/api/things/1", &setup.token).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        setup.db.as_sqlite().expect("sqlite handle").close().await;
        let (status, _) = call(router(&setup, true), "GET", "/api/things/1", &setup.token).await;
        assert!(status.is_server_error(), "{status}");
    }

    #[tokio::test]
    async fn an_ordinary_session_is_handled_by_require_auth() {
        let setup = setup().await;
        let session = setup.auth.issue_token(Identity {
            id: "eve".into(),
            name: "Eve".into(),
            role: "editor".into(),
            account_id: None,
        });
        // The list and the switch concern machine tokens only.
        let router = router(&setup, false);
        for (method, path) in [("DELETE", "/api/things/1"), ("GET", "/api/others/1")] {
            assert_eq!(
                call(router.clone(), method, path, &session).await,
                (StatusCode::OK, "eve".to_string()),
                "{method} {path}"
            );
        }
        let (status, _) = call(router, "GET", "/api/things/1", "not-a-session").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}
