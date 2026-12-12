use super::*;
use axum::Extension;
use banto_admin_services::ui_settings::{UiSetting, UiSettingRevision, UiSettingsOwner};

/// `PUT /api/ui-settings/{key}` body (Issue #786, plan §4.4). `ifRevision`
/// left out = unconditional (the last write wins); `"0"` = only when nothing
/// is stored yet; a revision = only while the stored row still has it.
#[derive(Debug, Deserialize)]
struct UiSettingSetRequest {
    value: String,
    #[serde(rename = "ifRevision", default)]
    if_revision: Option<String>,
}

/// `DELETE /api/ui-settings/{key}?ifRevision=` (a query parameter: a DELETE
/// carries no body). Same meaning as [`UiSettingSetRequest::if_revision`].
#[derive(Debug, Deserialize)]
struct UiSettingDeleteQuery {
    #[serde(rename = "ifRevision", default)]
    if_revision: Option<String>,
}

/// The state of the routes: the service, and the [`AuthState`] that
/// authorized the session - only to know which kind of account sessions it
/// issues ([`owner_of`]).
#[derive(Clone)]
struct UiSettingsState {
    settings: SettingsService,
    auth: AuthState,
}

/// Whose settings the request touches (ADR-0034 §8, ADR-0042 段 B6d), from
/// the session `require_auth` authorized and put into the request's
/// extensions - nothing is looked up again, and nothing comes from the
/// request itself:
///
/// - a grant session: its kind (`grant:<kind>`), also when its audit rows
///   are attributed to the built-in `admin`, and in a joining app too;
/// - an account session of this app's own accounts: the `users.id` it is
///   bound to ([`SessionStamp::account_id`], `acct:<users.id>`). NOT the
///   username - a new account with a reused name must not read the deleted
///   account's values. NOT [`Identity::account_id`] either: that is the
///   key of a joining app's person, and an own account never owns `sub:`
///   rows;
/// - an account session without a stamp (an `AuthState` built without a
///   session lookup - tests, a public-viewer-only server) has no account row
///   to own a value: refused like a request without a session (fail closed);
/// - an account session of a joining app (`SessionValidation::External`,
///   decided by the state that authorized it, never by what the session
///   carries): the `sub` of the assertion behind it (`sub:<account_uid>`,
///   [`Identity::account_id`]). Such a session has no `users.id`, and one
///   without a `sub` is refused (fail closed) - it never falls back to the
///   name or to a shared owner.
pub(crate) fn owner_of(
    auth: &AuthState,
    session: &AuthenticatedSession,
) -> Result<UiSettingsOwner, BantoError> {
    if let Some(kind) = &session.grant {
        return Ok(UiSettingsOwner::Grant(kind.as_str().to_string()));
    }
    if auth.accounts_are_external() {
        return match session.identity.account_id.as_deref() {
            Some(sub) if !sub.is_empty() => Ok(UiSettingsOwner::Subject(sub.to_string())),
            _ => Err(BantoError::Unauthorized),
        };
    }
    session
        .stamp
        .map(|stamp| UiSettingsOwner::Account(stamp.account_id))
        .ok_or(BantoError::Unauthorized)
}

/// `GET /api/ui-settings/{key}` -> `{ value, revision }` (`value: null`,
/// `revision: "0"` when nothing is stored).
async fn ui_settings_get(
    State(state): State<UiSettingsState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(key): Path<String>,
) -> Result<Json<UiSetting>, ApiError> {
    let owner = owner_of(&state.auth, &session)?;
    Ok(Json(state.settings.ui_get(&owner, &key).await?))
}

/// `PUT /api/ui-settings/{key}` -> `{ revision }`. A failed `ifRevision` is
/// `409` with the `conflict` error body, whose `current` is the stored
/// `{ value, revision }` now.
async fn ui_settings_set(
    State(state): State<UiSettingsState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(key): Path<String>,
    Json(body): Json<UiSettingSetRequest>,
) -> Result<Json<UiSettingRevision>, ApiError> {
    let owner = owner_of(&state.auth, &session)?;
    let revision = state
        .settings
        .ui_put(&owner, &key, &body.value, body.if_revision.as_deref())
        .await?;
    Ok(Json(revision))
}

/// `DELETE /api/ui-settings/{key}` -> `{ revision: "0" }`. Conflicts as for
/// the PUT.
async fn ui_settings_delete(
    State(state): State<UiSettingsState>,
    Extension(session): Extension<AuthenticatedSession>,
    Path(key): Path<String>,
    Query(query): Query<UiSettingDeleteQuery>,
) -> Result<Json<UiSettingRevision>, ApiError> {
    let owner = owner_of(&state.auth, &session)?;
    let revision = state
        .settings
        .ui_delete(&owner, &key, query.if_revision.as_deref())
        .await?;
    Ok(Json(revision))
}

/// `/api/ui-settings/*` (spec M12, Issue #786): `require_auth` only, no
/// [`require_role_at_least`] floor - see `admin-template-core::rest`'s
/// module doc comment for why (every route here only ever touches the
/// caller's OWN rows). Not audited (each owner's own screen memory). The
/// same for a joining app's sessions (ADR-0042 段 B6d): `auth` is the state
/// that authorizes them, and it also tells [`owner_of`] whose accounts the
/// sessions are.
pub fn ui_settings_router(settings: SettingsService, auth: AuthState) -> Router {
    Router::new()
        .route(
            "/api/ui-settings/{key}",
            get(ui_settings_get)
                .put(ui_settings_set)
                .delete(ui_settings_delete),
        )
        .with_state(UiSettingsState {
            settings,
            auth: auth.clone(),
        })
        .layer(middleware::from_fn_with_state(auth, require_auth))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account_session(
        account_id: Option<&str>,
        stamp: Option<SessionStamp>,
    ) -> AuthenticatedSession {
        AuthenticatedSession {
            identity: Identity {
                id: "alice".to_string(),
                name: "Alice".to_string(),
                role: "viewer".to_string(),
                account_id: account_id.map(str::to_string),
            },
            grant: None,
            stamp,
            audit_as_builtin_admin: false,
        }
    }

    fn own_accounts(validation: SessionValidation) -> AuthState {
        AuthState::new(|_, _| Box::pin(async { None }), validation)
    }

    /// ADR-0042 段 B6d: a state with its own accounts never makes a `sub:`
    /// owner, whatever the session carries. Its account session owns
    /// `acct:<users.id>` (the stamp), also when the identity has an
    /// `account_uid` - and without a stamp it owns nothing, also then.
    #[test]
    fn an_own_account_session_never_owns_sub_rows() {
        let lookup = own_accounts(SessionValidation::lookup(|_| Box::pin(async { Ok(None) })));
        let stamp = SessionStamp {
            account_id: 7,
            auth_epoch: 0,
        };
        for account_id in [None, Some("uid-alice"), Some("7")] {
            assert_eq!(
                owner_of(&lookup, &account_session(account_id, Some(stamp))).unwrap(),
                UiSettingsOwner::Account(7),
                "accountId {account_id:?}"
            );
        }

        for auth in [
            lookup,
            own_accounts(SessionValidation::DisabledNoRevocation),
        ] {
            for account_id in [None, Some("uid-alice"), Some("")] {
                let refused = owner_of(&auth, &account_session(account_id, None));
                assert!(
                    matches!(refused, Err(BantoError::Unauthorized)),
                    "accountId {account_id:?}: got {refused:?}"
                );
            }
        }
    }
}
