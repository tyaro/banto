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
