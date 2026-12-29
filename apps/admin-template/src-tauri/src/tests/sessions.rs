//! Issue #1363: the session list of the embedded server, ending one session
//! and ending every session of an account, from the desktop - the twins of
//! REST's `GET /api/sessions`, `DELETE /api/sessions/{id}` and
//! `POST /api/users/{id}/end-sessions`.

use super::*;

/// An `AppState` whose session is a fresh account of `role`. Its own copy:
/// the parent module's goes away with the items screens (scaffold).
async fn state_as(role: Role) -> AppState {
    let state = app_state().await;
    let user = state
        .users
        .create_user("actor", "password123", "操作者", role)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
    state
}

async fn rows_of(state: &AppState, resource: &str, action: &str) -> Vec<serde_json::Value> {
    let mut rows: Vec<serde_json::Value> = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows
        .iter()
        .filter(|r| r.action == action && r.resource == resource)
        .map(|r| serde_json::to_value(r).expect("audit row"))
        .collect();
    rows.sort_by_key(|row| row["id"].as_i64());
    rows
}

async fn id_of(state: &AppState, username: &str) -> i64 {
    state
        .users
        .get_by_username(username)
        .await
        .unwrap()
        .unwrap()
        .id
}

fn ids_of(list: &banto_server::SessionList, username: &str) -> Vec<String> {
    list.sessions
        .iter()
        .filter(|entry| entry.username == username)
        .map(|entry| entry.id.clone())
        .collect()
}

async fn window_is_live(state: &AppState) -> bool {
    current_session(state).await.unwrap().is_some()
}

/// The list is the embedded server's (`rest_auth`): LAN sessions only, never
/// this window, never a token; one of them is ended by its id.
#[tokio::test]
async fn the_desktop_lists_the_lan_sessions_and_ends_one_like_rest() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    let server = serve_account_routes(&operator_desktop).await;
    let target = rest_token(&operator_desktop, "target", false).await;
    let target_remembered = rest_token(&operator_desktop, "target", true).await;
    let bystander = rest_token(&operator_desktop, "bystander", false).await;
    let operator_lan = rest_token(&operator_desktop, "operator", false).await;

    let list = sessions_list_body(&operator_desktop).await.unwrap();
    assert_eq!(list.public_viewers, 0);
    assert_eq!(list.sessions.len(), 4);
    // The window is not a row, so nothing is "this session".
    assert!(list.sessions.iter().all(|entry| !entry.current));
    let wire = serde_json::to_string(&list).unwrap();
    for token in [&target, &target_remembered, &bystander, &operator_lan] {
        assert!(!wire.contains(token.as_str()));
    }
    let remembered = list
        .sessions
        .iter()
        .find(|entry| entry.username == "target" && entry.remembered)
        .expect("the remembered session");
    let started_at = remembered.started_at.clone();

    sessions_revoke_body(&operator_desktop, &remembered.id)
        .await
        .unwrap();
    assert!(!rest_session_is_live(&server, &target_remembered).await);
    for token in [&target, &bystander, &operator_lan] {
        assert!(rest_session_is_live(&server, token).await);
    }
    assert!(window_is_live(&operator_desktop).await);
    // Already ended: NotFound, with nothing of the request echoed.
    let err = sessions_revoke_body(&operator_desktop, &remembered.id)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, BantoError::NotFound { resource, id } if resource == "sessions" && id.is_empty()),
        "{err:?}"
    );
    // The desktop is not one of the LAN sessions, so even the operator's
    // own LAN session can be ended from here.
    let own_lan = ids_of(
        &sessions_list_body(&operator_desktop).await.unwrap(),
        "operator",
    )
    .remove(0);
    sessions_revoke_body(&operator_desktop, &own_lan)
        .await
        .unwrap();
    assert!(!rest_session_is_live(&server, &operator_lan).await);

    // The same audit rows as REST, from `tauri`.
    let revoked = rows_of(&operator_desktop, "sessions", "revoke").await;
    assert_eq!(revoked.len(), 2, "{revoked:?}");
    assert_eq!(
        detail_of(&revoked[0]),
        serde_json::json!({ "username": "target", "kind": "account", "startedAt": started_at })
    );
    for row in &revoked {
        assert_eq!(row["actorUsername"], "operator");
        assert_eq!(row["origin"], "tauri");
        assert_eq!(row["result"], "ok");
        assert_eq!(row["entityId"], serde_json::Value::Null);
    }
    let all = serde_json::to_string(&revoked).unwrap();
    assert!(!all.contains(target_remembered.as_str()) && !all.contains("\"ip\""));
    server.stop().await;
}

/// A login over a real connection is listed with the address it came from
/// (S1); the address is in no audit row.
#[tokio::test]
async fn a_lan_login_is_listed_with_its_client_address() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    let server = serve_account_routes(&operator_desktop).await;
    let login = serde_json::json!({ "username": "target", "password": REVOCATION_PASSWORD });
    let (status, body) = http(&server, "POST", "/api/auth/login", None, Some(login)).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"success\":true"), "{body}");

    let list = sessions_list_body(&operator_desktop).await.unwrap();
    assert_eq!(list.sessions.len(), 1);
    assert_eq!(list.sessions[0].username, "target");
    assert_eq!(list.sessions[0].ip.as_deref(), Some("127.0.0.1"));

    sessions_revoke_body(&operator_desktop, &list.sessions[0].id)
        .await
        .unwrap();
    let rows = operator_desktop
        .audit
        .list(ListParams::default())
        .await
        .unwrap()
        .rows;
    let text = serde_json::to_string(&rows).unwrap();
    assert!(text.contains("revoke"), "{text}");
    assert!(!text.contains("127.0.0.1"), "{text}");
    server.stop().await;
}

/// A grant session of the embedded server is a row (or a count) and is
/// refused by `sessions_revoke`.
#[tokio::test]
async fn the_desktop_refuses_to_end_a_grant_session() {
    let state = state_as(Role::Admin).await;
    let device = GrantSpec::new(
        GrantKind::new("device_panel").unwrap(),
        banto_server::Identity {
            id: "panel-1".to_string(),
            name: "操作盤".to_string(),
            role: "viewer".to_string(),
            account_id: None,
        },
        std::sync::Arc::new(|| Box::pin(async { Ok(true) })),
    );
    let viewer = GrantSpec::public_viewer(state.settings.clone());
    for spec in [&device, &viewer] {
        state
            .rest_auth
            .issue_grant_token(spec, state.rest_auth.grant_generation(&spec.kind))
            .expect("a grant token");
    }
    let list = sessions_list_body(&state).await.unwrap();
    assert_eq!(list.public_viewers, 1);
    assert_eq!(list.sessions.len(), 1);
    assert_eq!(list.sessions[0].kind, "device_panel");

    let err = sessions_revoke_body(&state, &list.sessions[0].id)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, BantoError::Other(m) if m == banto_server::REVOKE_GRANT_SESSION_MESSAGE),
        "{err:?}"
    );
    assert_eq!(state.rest_auth.session_count(), 2);
    assert!(rows_of(&state, "sessions", "revoke").await.is_empty());
}

/// Below the admin floor: `Forbidden` and one `denied` row per call, like
/// REST. Nobody logged in: `Unauthorized`, nothing recorded.
#[tokio::test]
async fn the_three_commands_are_admin_only_and_their_refusals_are_recorded() {
    for role in [Role::Viewer, Role::Editor] {
        let state = state_as(role).await;
        let victim = state
            .users
            .create_user("victim", "password123", "対象", Role::Admin)
            .await
            .unwrap();
        let lan = match state
            .rest_auth
            .login_rate_limited(None, "victim", "password123", false)
            .await
        {
            LoginOutcome::Success(token) => token,
            other => panic!("LAN login failed: {other:?}"),
        };
        let epoch = victim.auth_epoch;

        let answers = [
            sessions_list_body(&state).await.map(drop),
            sessions_revoke_body(&state, "anything").await,
            users_end_sessions_body(&state, victim.id).await.map(drop),
        ];
        for answer in answers {
            assert!(
                matches!(answer, Err(BantoError::Forbidden)),
                "{role:?}: {answer:?}"
            );
        }
        let denied_sessions = rows_of(&state, "sessions", "denied").await;
        let denied_users = rows_of(&state, "users", "denied").await;
        assert_eq!(
            (denied_sessions.len(), denied_users.len()),
            (2, 1),
            "{role:?}"
        );
        for row in denied_sessions.iter().chain(&denied_users) {
            assert_eq!(row["actorUsername"], "actor");
            assert_eq!(row["origin"], "tauri");
            assert_eq!(row["result"], "denied");
        }
        // Nothing happened.
        assert!(state.rest_auth.authenticate(&lan).await.unwrap().is_some());
        let now = state
            .users
            .get_by_username("victim")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(now.auth_epoch, epoch);
        assert!(rows_of(&state, "users", "end_sessions").await.is_empty());
    }

    let nobody = app_state().await;
    assert_unauthorized(sessions_list_body(&nobody).await, "list");
    assert_unauthorized(sessions_revoke_body(&nobody, "anything").await, "revoke");
    assert_unauthorized(users_end_sessions_body(&nobody, 1).await, "end");
}

/// The no-login session below the admin floor is refused the same way (the
/// desktop has no grant session; this is its session without an account).
#[tokio::test]
async fn the_no_login_session_below_admin_is_refused() {
    let state = app_state().await;
    start_in_no_login_mode(&state, Role::Viewer).await;
    let session = current_session(&state).await.unwrap();
    assert!(
        matches!(session, Some(DesktopSession::AuthDisabledLocal(_))),
        "{session:?}"
    );
    assert!(matches!(
        sessions_list_body(&state).await,
        Err(BantoError::Forbidden)
    ));
    assert!(matches!(
        sessions_revoke_body(&state, "anything").await,
        Err(BantoError::Forbidden)
    ));
    assert!(matches!(
        users_end_sessions_body(&state, 1).await,
        Err(BantoError::Forbidden)
    ));
    assert_eq!(rows_of(&state, "sessions", "denied").await.len(), 2);
    assert_eq!(rows_of(&state, "users", "denied").await.len(), 1);
}

/// Ending an account's sessions from one desktop ends them on the LAN, on
/// another server and in another desktop window; nobody else is touched.
#[tokio::test]
async fn ending_an_accounts_sessions_from_the_desktop_reaches_every_place() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    let target_desktop = app_state_in(&dir).await;
    let bystander_desktop = app_state_in(&dir).await;
    let target_id = seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    desktop_login(&target_desktop, "target").await;
    desktop_login(&bystander_desktop, "bystander").await;
    let server = serve_account_routes(&operator_desktop).await;
    let target_lan = rest_token(&operator_desktop, "target", true).await;
    // Another process's server (its own `AuthState`) over the same database.
    let target_elsewhere = rest_token(&target_desktop, "target", false).await;
    let bystander_lan = rest_token(&operator_desktop, "bystander", false).await;
    let before = operator_desktop.users.list_users().await.unwrap();
    let seq_before = operator_desktop.auth.lock().unwrap().seq;

    let result = users_end_sessions_body(&operator_desktop, target_id)
        .await
        .unwrap();
    // Somebody else's sessions: the operator's slot was not written.
    assert_eq!(result.seq, seq_before);
    assert!(!rest_session_is_live(&server, &target_lan).await);
    assert!(target_desktop
        .rest_auth
        .authenticate(&target_elsewhere)
        .await
        .unwrap()
        .is_none());
    assert!(!window_is_live(&target_desktop).await);
    assert_unauthorized(
        users_list_body(&target_desktop).await,
        "the target's window",
    );
    assert!(window_is_live(&operator_desktop).await);
    assert!(window_is_live(&bystander_desktop).await);
    assert!(rest_session_is_live(&server, &bystander_lan).await);
    assert_eq!(operator_desktop.users.list_users().await.unwrap(), before);
    // Not a lock-out.
    desktop_login(&target_desktop, "target").await;
    assert!(window_is_live(&target_desktop).await);

    let ended = rows_of(&operator_desktop, "users", "end_sessions").await;
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert_eq!(ended[0]["actorUsername"], "operator");
    assert_eq!(ended[0]["origin"], "tauri");
    assert_eq!(ended[0]["entityId"], target_id.to_string());
    assert_eq!(
        detail_of(&ended[0]),
        serde_json::json!({ "username": "target", "role": "admin" })
    );

    // The built-in row and an unknown id.
    let builtin = before
        .iter()
        .find(|user| user.username == "admin")
        .expect("the built-in row");
    let err = users_end_sessions_body(&operator_desktop, builtin.id)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden), "{err:?}");
    let err = users_end_sessions_body(&operator_desktop, 9999)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::NotFound { .. }), "{err:?}");
    server.stop().await;
}

/// Done to oneself from the desktop: this window stays (its slot is re-bound
/// and `seq` advances), every other session of the account ends.
#[tokio::test]
async fn ending_ones_own_sessions_from_the_desktop_keeps_only_this_window() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    let operator_other_desktop = app_state_in(&dir).await;
    seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    desktop_login(&operator_other_desktop, "operator").await;
    let server = serve_account_routes(&operator_desktop).await;
    let operator_lan = rest_token(&operator_desktop, "operator", true).await;
    let target_lan = rest_token(&operator_desktop, "target", false).await;
    let operator_id = id_of(&operator_desktop, "operator").await;
    let seq_before = operator_desktop.auth.lock().unwrap().seq;

    let result = users_end_sessions_body(&operator_desktop, operator_id)
        .await
        .unwrap();
    assert_eq!(result.seq, seq_before + 1);
    assert!(window_is_live(&operator_desktop).await);
    assert!(users_list_body(&operator_desktop).await.is_ok());
    assert!(!rest_session_is_live(&server, &operator_lan).await);
    assert!(!window_is_live(&operator_other_desktop).await);
    assert!(rest_session_is_live(&server, &target_lan).await);

    // Once more, from the re-bound window.
    let result = users_end_sessions_body(&operator_desktop, operator_id)
        .await
        .unwrap();
    assert_eq!(result.seq, seq_before + 2);
    assert!(window_is_live(&operator_desktop).await);
    server.stop().await;
}

/// The same from the LAN: the asking LAN session stays, the account's
/// desktop window ends.
#[tokio::test]
async fn ending_ones_own_sessions_over_rest_ends_the_desktop_window() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    let server = serve_account_routes(&operator_desktop).await;
    let asking = rest_token(&operator_desktop, "operator", false).await;
    let other = rest_token(&operator_desktop, "operator", true).await;
    let operator_id = id_of(&operator_desktop, "operator").await;

    let path = format!("/api/users/{operator_id}/end-sessions");
    let (status, body) = http(&server, "POST", &path, Some(&asking), None).await;
    assert_eq!(status, 200, "{body}");
    assert!(rest_session_is_live(&server, &asking).await);
    assert!(!rest_session_is_live(&server, &other).await);
    assert!(!window_is_live(&operator_desktop).await);
    server.stop().await;
}

#[derive(Debug, Clone, Copy)]
enum Interleaved {
    Reset,
    RoleChange,
    Disable,
}

/// The window is kept only when the new epoch is exactly one past the epoch
/// the command was authorized with. Another administrator's change of the
/// same account between the authorization and the write makes it two past:
/// nothing is re-bound, and this window ends with the others - the newer
/// epoch is never adopted to keep it.
#[tokio::test]
async fn an_account_change_in_between_ends_the_asking_window_too() {
    for interleaved in [
        Interleaved::Reset,
        Interleaved::RoleChange,
        Interleaved::Disable,
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let operator_desktop = app_state_in(&dir).await;
        let target_desktop = app_state_in(&dir).await;
        let target_id = seed_revocation_accounts(&operator_desktop).await;
        desktop_login(&operator_desktop, "operator").await;
        desktop_login(&target_desktop, "target").await;
        let seq_before = target_desktop.auth.lock().unwrap().seq;

        // `target` (an administrator) asks to end its own sessions ...
        let acting = require_role(&target_desktop, Role::Admin, "users")
            .await
            .unwrap();
        // ... and before its write, `operator` changes the account.
        match interleaved {
            Interleaved::Reset => {
                users_reset_password_body(&operator_desktop, target_id, "resetpassword1", false)
                    .await
                    .unwrap();
            }
            Interleaved::RoleChange => {
                users_update_body(
                    &operator_desktop,
                    target_id,
                    "対象",
                    Role::Editor,
                    None,
                    None,
                )
                .await
                .unwrap();
            }
            Interleaved::Disable => {
                users_set_disabled_body(&operator_desktop, target_id, true, None)
                    .await
                    .unwrap();
            }
        }
        let result = users_end_sessions_as(&target_desktop, &acting, target_id)
            .await
            .unwrap();
        assert_eq!(result.seq, seq_before, "{interleaved:?}: not re-bound");
        assert!(!window_is_live(&target_desktop).await, "{interleaved:?}");
        assert_unauthorized(users_list_body(&target_desktop).await, "the asking window");
        assert!(window_is_live(&operator_desktop).await, "{interleaved:?}");
    }
}

/// The window kept is the one session the command was authorized as. When it
/// logged out and the same account logged in again before the write, the slot
/// holds the same id and epoch but another session: it ends with the others
/// (cross-review of PR #1438). REST tells them apart by the token.
#[tokio::test]
async fn a_new_login_in_between_is_not_kept_in_place_of_the_asking_session() {
    let dir = tempfile::tempdir().expect("tempdir");
    let desktop = app_state_in(&dir).await;
    seed_revocation_accounts(&desktop).await;
    desktop_login(&desktop, "operator").await;
    let id = id_of(&desktop, "operator").await;

    let acting = require_role(&desktop, Role::Admin, "users").await.unwrap();
    logout_body(&desktop).await.unwrap();
    desktop_login(&desktop, "operator").await;
    let seq_before = desktop.auth.lock().unwrap().seq;

    let result = users_end_sessions_as(&desktop, &acting, id).await.unwrap();
    assert_eq!(result.seq, seq_before, "not re-bound");
    assert!(!window_is_live(&desktop).await);
}

/// The same rule where the password change uses it (`change_own_password`):
/// only the slot the command was authorized with, only one epoch on.
#[tokio::test]
async fn rebinding_needs_the_authorized_slot_and_the_next_epoch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let desktop = app_state_in(&dir).await;
    seed_revocation_accounts(&desktop).await;
    desktop_login(&desktop, "operator").await;
    let Some((DesktopSession::Account(me), _, seq)) =
        session_allowing_password_change(&desktop).await.unwrap()
    else {
        panic!("no account session");
    };
    let next = me.auth_epoch + 1;

    assert_eq!(rebind_own_session(&desktop, &me, seq, next + 1), seq);
    assert_eq!(rebind_own_session(&desktop, &me, seq + 1, next), seq);
    assert_eq!(rebind_own_session(&desktop, &me, seq, next), seq + 1);
}
