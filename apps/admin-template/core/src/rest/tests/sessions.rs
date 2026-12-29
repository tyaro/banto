//! Issue #1363: `GET /api/sessions`, `DELETE /api/sessions/{id}` and
//! `POST /api/users/{id}/end-sessions` as this app mounts them, over the
//! real `UsersService` and the production `user_auth_state`.

use super::*;
use banto_server::routes::{end_user_sessions, user_session_lookup};
use banto_server::{GrantKind, GrantSpec, LoginOutcome};

async fn call(router: &Router, request: HttpRequest<Body>) -> (StatusCode, serde_json::Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, body)
}

async fn sessions_of(router: &Router, token: &str) -> serde_json::Value {
    let (status, body) = call(router, get_auth("/api/sessions", token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// The list ids of `username`'s sessions that are not the asking one.
fn other_ids(list: &serde_json::Value, username: &str) -> Vec<String> {
    list["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["username"] == username && row["current"] == false)
        .map(|row| row["id"].as_str().unwrap().to_string())
        .collect()
}

fn detail_of(row: &serde_json::Value) -> serde_json::Value {
    serde_json::from_str(row["detail"].as_str().expect("a detail")).unwrap()
}

fn public_viewer_token(auth: &AuthState) -> String {
    let spec = GrantSpec::new(
        GrantKind::public_viewer(),
        Identity {
            id: "public".to_string(),
            name: "public".to_string(),
            role: "viewer".to_string(),
            account_id: None,
        },
        Arc::new(|| Box::pin(async { Ok(true) })),
    );
    auth.issue_grant_token(&spec, auth.grant_generation(&spec.kind))
        .expect("a grant token")
}

async fn id_of(users: &UsersService, username: &str) -> i64 {
    users.get_by_username(username).await.unwrap().unwrap().id
}

#[tokio::test]
async fn the_session_list_is_admin_only_uncached_and_carries_no_token() {
    let bench = user_sessions_bench().await;
    let router = &bench.router;
    let operator = rest_login(router, "operator", REVOCATION_PASSWORD, false).await;
    let target = rest_login(router, "target", REVOCATION_PASSWORD, true).await;
    let bystander = rest_login(router, "bystander", REVOCATION_PASSWORD, false).await;
    let viewer = public_viewer_token(&bench.auth);

    let response = router
        .clone()
        .oneshot(get_auth("/api/sessions", &operator))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    let text = String::from_utf8(
        axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    for token in [&operator, &target, &bystander, &viewer] {
        assert!(!text.contains(token.as_str()), "a token is in the list");
    }
    let list: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(list["publicViewers"], 1);
    let rows = list["sessions"].as_array().unwrap();
    let mut seen: Vec<(String, String, bool, bool)> = rows
        .iter()
        .map(|row| {
            (
                row["username"].as_str().unwrap().to_string(),
                row["role"].as_str().unwrap().to_string(),
                row["remembered"].as_bool().unwrap(),
                row["current"].as_bool().unwrap(),
            )
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        [
            ("bystander".to_string(), "editor".to_string(), false, false),
            ("operator".to_string(), "admin".to_string(), false, true),
            ("target".to_string(), "admin".to_string(), true, false),
        ]
    );
    for row in rows {
        assert_eq!(row["kind"], "account");
        assert_eq!(row["startedAt"].as_str().unwrap().len(), 19);
        assert_eq!(row["lastActiveAt"].as_str().unwrap().len(), 19);
        // `oneshot` has no peer address: the origin is not known.
        assert_eq!(row["ip"], serde_json::Value::Null);
        // The id `POST /api/users/{id}/end-sessions` takes.
        let username = row["username"].as_str().unwrap();
        assert_eq!(row["accountId"], id_of(&bench.users, username).await);
        let mut keys: Vec<&str> = row
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "accountId",
                "current",
                "displayName",
                "id",
                "ip",
                "kind",
                "lastActiveAt",
                "remembered",
                "role",
                "startedAt",
                "username"
            ]
        );
    }

    // An editor, the anonymous viewer and nobody at all.
    for token in [&bystander, &viewer] {
        let (status, body) = call(router, get_auth("/api/sessions", token)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["kind"], "forbidden");
        let (status, _) = call(router, delete_auth("/api/sessions/anything", token)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, _) = call(router, get("/api/sessions")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // The refusals are recorded; reading the list is not.
    let rows = audit_rows_as(router, &operator).await;
    let on_sessions: Vec<_> = rows
        .iter()
        .filter(|r| r["resource"] == "sessions")
        .collect();
    assert_eq!(on_sessions.len(), 4, "{on_sessions:?}");
    for row in &on_sessions {
        assert_eq!(
            (&row["action"], &row["result"]),
            (&json!("denied"), &json!("denied"))
        );
    }
    let mut kinds: Vec<&str> = on_sessions
        .iter()
        .map(|row| row["actorKind"].as_str().unwrap())
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds, ["account", "grant:publicViewer"]);
}

#[tokio::test]
async fn one_session_is_ended_by_its_id_and_only_that_one() {
    let bench = user_sessions_bench().await;
    let router = &bench.router;
    let operator = rest_login(router, "operator", REVOCATION_PASSWORD, false).await;
    let operator_other = rest_login(router, "operator", REVOCATION_PASSWORD, true).await;
    let target = rest_login(router, "target", REVOCATION_PASSWORD, false).await;
    let bystander = rest_login(router, "bystander", REVOCATION_PASSWORD, false).await;
    let viewer = public_viewer_token(&bench.auth);

    let list = sessions_of(router, &operator).await;
    let target_id = other_ids(&list, "target").remove(0);
    let own_other = other_ids(&list, "operator").remove(0);
    let own = list["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["current"] == true)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let started_at = list["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == target_id.as_str())
        .unwrap()["startedAt"]
        .clone();

    let path = format!("/api/sessions/{target_id}");
    let (status, _) = call(router, delete_auth(&path, &operator)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!rest_check(router, &target).await);
    assert_eq!(
        status_of(router, get_auth("/api/users", &target)).await,
        StatusCode::UNAUTHORIZED
    );
    for token in [&operator, &operator_other, &bystander, &viewer] {
        assert!(rest_check(router, token).await);
    }
    // Not a lock-out: the person logs in again, as a NEW session.
    let target_again = rest_login(router, "target", REVOCATION_PASSWORD, false).await;

    // Already ended: 404, and the old id does not end the new session.
    let (status, body) = call(router, delete_auth(&path, &operator)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        body,
        json!({ "kind": "not_found", "resource": "sessions", "id": "" })
    );
    assert!(rest_check(router, &target_again).await);
    let again = sessions_of(router, &operator).await;
    assert!(!other_ids(&again, "target").contains(&target_id));
    // A token is not an id.
    let by_token = format!("/api/sessions/{target_again}");
    let (status, body) = call(router, delete_auth(&by_token, &operator)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!body.to_string().contains(&target_again));
    assert!(rest_check(router, &target_again).await);

    // The asking session itself is refused; one's other device is not.
    let (status, body) = call(
        router,
        delete_auth(&format!("/api/sessions/{own}"), &operator),
    )
    .await;
    assert!(!status.is_success(), "{status}");
    assert_eq!(
        body["message"],
        banto_server::REVOKE_CURRENT_SESSION_MESSAGE
    );
    assert!(rest_check(router, &operator).await);
    let (status, _) = call(
        router,
        delete_auth(&format!("/api/sessions/{own_other}"), &operator),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!rest_check(router, &operator_other).await);
    assert!(rest_check(router, &operator).await);

    // The audit rows: who, what kind, since when - no address, no token.
    let rows = audit_rows_as(router, &operator).await;
    let revoked: Vec<_> = rows
        .iter()
        .filter(|r| r["resource"] == "sessions" && r["action"] == "revoke")
        .collect();
    assert_eq!(revoked.len(), 2, "{rows:?}");
    let mut details: Vec<serde_json::Value> = revoked.iter().map(|row| detail_of(row)).collect();
    details.sort_by_key(|detail| detail["username"].as_str().unwrap().to_string());
    assert_eq!(
        details[1],
        json!({ "username": "target", "kind": "account", "startedAt": started_at })
    );
    assert_eq!(details[0]["username"], "operator");
    for row in &revoked {
        assert_eq!(
            (&row["actorUsername"], &row["result"]),
            (&json!("operator"), &json!("ok"))
        );
        assert_eq!(row["entityId"], serde_json::Value::Null);
        let mut keys: Vec<String> = detail_of(row)
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        keys.sort();
        assert_eq!(keys, ["kind", "startedAt", "username"]);
    }
    let all = serde_json::to_string(&rows).unwrap();
    for token in [&operator, &operator_other, &target, &target_again] {
        assert!(!all.contains(token.as_str()));
    }
}

#[tokio::test]
async fn ending_every_session_of_an_account_reaches_other_servers_too() {
    let bench = user_sessions_bench().await;
    let router = &bench.router;
    let users = &bench.users;
    // Another server process over the same database.
    let other_server = user_auth_state(users.clone(), bench.audit.clone());
    let elsewhere = |username: &'static str| {
        let other_server = other_server.clone();
        async move {
            match other_server
                .login_rate_limited(None, username, REVOCATION_PASSWORD, true)
                .await
            {
                LoginOutcome::Success(token) => token,
                other => panic!("login failed: {other:?}"),
            }
        }
    };
    let operator = rest_login(router, "operator", REVOCATION_PASSWORD, false).await;
    let bystander = rest_login(router, "bystander", REVOCATION_PASSWORD, false).await;
    let target_here = rest_login(router, "target", REVOCATION_PASSWORD, false).await;
    let target_remembered = rest_login(router, "target", REVOCATION_PASSWORD, true).await;
    let target_elsewhere = elsewhere("target").await;
    let bystander_elsewhere = elsewhere("bystander").await;
    let target_id = id_of(users, "target").await;
    let before = users.list_users().await.unwrap();

    // The admin floor, an unknown id and the built-in row.
    let path = format!("/api/users/{target_id}/end-sessions");
    let empty = || json!({});
    let (status, body) = call(router, post_json_auth(&path, &bystander, empty())).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["kind"], "forbidden");
    let (status, _) = call(
        router,
        post_json_auth("/api/users/9999/end-sessions", &operator, empty()),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let builtin = before.iter().find(|user| user.username == "admin").unwrap();
    let (status, _) = call(
        router,
        post_json_auth(
            &format!("/api/users/{}/end-sessions", builtin.id),
            &operator,
            empty(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(rest_check(router, &target_here).await, "nothing ended yet");

    let (status, body) = call(router, post_json_auth(&path, &operator, empty())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "success": true }));
    for token in [&target_here, &target_remembered] {
        assert!(!rest_check(router, token).await);
        assert_eq!(
            status_of(router, get_auth("/api/users", token)).await,
            StatusCode::UNAUTHORIZED
        );
    }
    assert!(other_server
        .authenticate(&target_elsewhere)
        .await
        .unwrap()
        .is_none());
    // Everybody else stays, here and there.
    assert!(rest_check(router, &operator).await);
    assert!(rest_check(router, &bystander).await);
    assert!(other_server
        .authenticate(&bystander_elsewhere)
        .await
        .unwrap()
        .is_some());
    // The rows are as they were (no version, no timestamp moved), and the
    // list no longer shows the ended sessions.
    assert_eq!(users.list_users().await.unwrap(), before);
    let list = sessions_of(router, &operator).await;
    assert!(other_ids(&list, "target").is_empty(), "{list}");
    // Not a lock-out.
    let back = rest_login(router, "target", REVOCATION_PASSWORD, false).await;
    assert!(rest_check(router, &back).await);

    let rows = audit_rows_as(router, &operator).await;
    let ended: Vec<_> = rows
        .iter()
        .filter(|r| r["action"] == "end_sessions")
        .collect();
    assert_eq!(ended.len(), 1, "{rows:?}");
    assert_eq!(
        (
            &ended[0]["resource"],
            &ended[0]["actorUsername"],
            &ended[0]["result"],
            &ended[0]["entityId"]
        ),
        (
            &json!("users"),
            &json!("operator"),
            &json!("ok"),
            &json!(target_id.to_string())
        )
    );
    assert_eq!(
        detail_of(ended[0]),
        json!({ "username": "target", "role": "admin" })
    );
    let denied: Vec<_> = rows
        .iter()
        .filter(|r| r["action"] == "denied" && r["resource"] == "users")
        .collect();
    assert_eq!(denied.len(), 1, "{rows:?}");
    assert_eq!(denied[0]["actorUsername"], "bystander");
}

#[tokio::test]
async fn ending_ones_own_sessions_keeps_only_the_session_that_asked() {
    let bench = user_sessions_bench().await;
    let router = &bench.router;
    let other_server = user_auth_state(bench.users.clone(), bench.audit.clone());
    let operator = rest_login(router, "operator", REVOCATION_PASSWORD, false).await;
    let operator_other = rest_login(router, "operator", REVOCATION_PASSWORD, true).await;
    let operator_elsewhere = match other_server
        .login_rate_limited(None, "operator", REVOCATION_PASSWORD, false)
        .await
    {
        LoginOutcome::Success(token) => token,
        other => panic!("login failed: {other:?}"),
    };
    let target = rest_login(router, "target", REVOCATION_PASSWORD, false).await;
    let operator_id = id_of(&bench.users, "operator").await;

    let path = format!("/api/users/{operator_id}/end-sessions");
    let (status, body) = call(router, post_json_auth(&path, &operator, json!({}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // The asking session goes on, on every kind of route.
    assert!(rest_check(router, &operator).await);
    assert_eq!(
        status_of(router, get_auth("/api/users", &operator)).await,
        StatusCode::OK
    );
    assert!(!rest_check(router, &operator_other).await);
    assert!(other_server
        .authenticate(&operator_elsewhere)
        .await
        .unwrap()
        .is_none());
    assert!(rest_check(router, &target).await);
    let list = sessions_of(router, &operator).await;
    assert!(other_ids(&list, "operator").is_empty(), "{list}");

    // And again: the kept session is bound to the epoch it was moved to.
    let second = rest_login(router, "operator", REVOCATION_PASSWORD, false).await;
    let (status, _) = call(router, post_json_auth(&path, &operator, json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(rest_check(router, &operator).await);
    assert!(!rest_check(router, &second).await);
}

/// What another administrator does to the caller's account between the
/// moment the caller's request was validated and its own "end my sessions".
#[derive(Debug, Clone, Copy)]
enum Interleaved {
    Reset,
    RoleChange,
    Disable,
}

/// The session that asked is kept ONLY when the new epoch is exactly one past
/// the epoch the request was validated with. Here another administrator's
/// change lands in between, so the asking session ends with the others: the
/// newer epoch is never adopted just to keep it. Driven through the pieces
/// the handler is made of (`require_auth`'s stamp, `end_user_sessions`,
/// `EndUserSessions::keep_session`), because the interleaving has to happen
/// between them.
#[tokio::test]
async fn an_account_change_in_between_ends_the_asking_session_too() {
    for interleaved in [
        Interleaved::Reset,
        Interleaved::RoleChange,
        Interleaved::Disable,
    ] {
        let bench = user_sessions_bench().await;
        let router = &bench.router;
        let users = &bench.users;
        let operator = rest_login(router, "operator", REVOCATION_PASSWORD, false).await;
        let target = rest_login(router, "target", REVOCATION_PASSWORD, false).await;
        let target_id = id_of(users, "target").await;
        let operator_id = id_of(users, "operator").await;

        // `target` (an administrator) asks to end its own sessions; this is
        // the stamp its request was validated with.
        let validated = bench
            .auth
            .authenticate(&target)
            .await
            .unwrap()
            .expect("a live session")
            .stamp;
        match interleaved {
            Interleaved::Reset => users
                .reset_password(target_id, "resetpassword1")
                .await
                .unwrap(),
            Interleaved::RoleChange => {
                users
                    .update_user(target_id, "対象", Role::Editor)
                    .await
                    .unwrap();
            }
            Interleaved::Disable => {
                users
                    .set_disabled(target_id, true, Some(operator_id), None)
                    .await
                    .unwrap();
            }
        }
        let outcome = end_user_sessions(users, target_id).await.unwrap();
        assert_eq!(
            outcome.rebind_for(validated.unwrap()),
            None,
            "{interleaved:?}"
        );
        assert!(
            !outcome.keep_session(&bench.auth, &target, validated),
            "{interleaved:?}"
        );
        assert!(!rest_check(router, &target).await, "{interleaved:?}");
        assert_eq!(
            status_of(router, get_auth("/api/ui-settings/theme", &target)).await,
            StatusCode::UNAUTHORIZED,
            "{interleaved:?}"
        );
        assert!(rest_check(router, &operator).await, "{interleaved:?}");
    }

    // Without anything in between the same pieces keep the session, and
    // another account's stamp never does.
    let bench = user_sessions_bench().await;
    let target = rest_login(&bench.router, "target", REVOCATION_PASSWORD, false).await;
    let operator = rest_login(&bench.router, "operator", REVOCATION_PASSWORD, false).await;
    let stamp_of = |token: String| {
        let auth = bench.auth.clone();
        async move { auth.authenticate(&token).await.unwrap().unwrap().stamp }
    };
    let target_stamp = stamp_of(target.clone()).await;
    let operator_stamp = stamp_of(operator.clone()).await;
    let target_id = id_of(&bench.users, "target").await;
    let outcome = end_user_sessions(&bench.users, target_id).await.unwrap();
    assert!(!outcome.keep_session(&bench.auth, &operator, operator_stamp));
    assert!(!outcome.keep_session(&bench.auth, &target, None));
    assert!(outcome.keep_session(&bench.auth, &target, target_stamp));
    assert!(rest_check(&bench.router, &target).await);
    assert!(rest_check(&bench.router, &operator).await);
}

/// A login whose password is being verified while the account's sessions are
/// ended does not get in: the epoch was read before the verification.
#[tokio::test]
async fn a_login_under_way_when_the_sessions_were_ended_does_not_get_in() {
    let bench = user_sessions_bench().await;
    let users = bench.users.clone();
    let target_id = id_of(&users, "target").await;
    let verify_users = users.clone();
    // The production lookup, and a verifier that is "stopped" after it found
    // the password right: the sessions are ended at that very point.
    let auth = AuthState::new(
        move |username: String, password: String| {
            let users = verify_users.clone();
            Box::pin(async move {
                let found = users.verify(&username, &password).await.ok().flatten()?;
                users
                    .end_sessions(target_id)
                    .await
                    .expect("end the sessions");
                Some(Identity {
                    id: found.username.clone(),
                    name: found.display_name.clone(),
                    role: found.role.as_str().to_string(),
                    account_id: found.account_uid.clone(),
                })
            })
        },
        SessionValidation::lookup(user_session_lookup(users.clone())),
    );
    let outcome = auth
        .login_rate_limited(None, "target", REVOCATION_PASSWORD, false)
        .await;
    let LoginOutcome::Success(token) = outcome else {
        panic!("the password was right: {outcome:?}");
    };
    // Not shown as a session, and refused at its first request.
    assert!(auth.list_sessions(None).await.unwrap().sessions.is_empty());
    assert!(auth.authenticate(&token).await.unwrap().is_none());
}

/// A change-pending administrator (Issue #1351) gets none of the three
/// routes, and its sessions are shown to another administrator as rows.
#[tokio::test]
async fn a_pending_password_change_is_refused_and_its_session_is_still_listed() {
    let bench = user_sessions_bench().await;
    let router = &bench.router;
    let users = &bench.users;
    let operator = rest_login(router, "operator", REVOCATION_PASSWORD, false).await;
    let operator_id = id_of(users, "operator").await;
    let target_id = id_of(users, "target").await;
    users
        .set_must_change_password(target_id, true, Some(operator_id), None)
        .await
        .unwrap();
    let pending = rest_login(router, "target", REVOCATION_PASSWORD, false).await;

    for request in [
        get_auth("/api/sessions", &pending),
        delete_auth("/api/sessions/anything", &pending),
        post_json_auth(
            &format!("/api/users/{operator_id}/end-sessions"),
            &pending,
            json!({}),
        ),
    ] {
        let (status, body) = call(router, request).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["kind"], "password_change_required", "{body}");
    }
    assert!(rest_check(router, &operator).await);

    let list = sessions_of(router, &operator).await;
    assert_eq!(other_ids(&list, "target").len(), 1, "{list}");
}
