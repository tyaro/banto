//! The session list and the single revocation (Issue #1363).

use std::net::Ipv4Addr;

use banto_core::datetime::system_time_from_iso_datetime;

use super::*;

const LAN_IP: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 23));

async fn login_from(auth: &AuthState, ip: IpAddr, username: &str, remember: bool) -> String {
    match auth
        .login_rate_limited(Some(ip), username, "pw", remember)
        .await
    {
        LoginOutcome::Success(token) => token,
        other => panic!("expected Success, got {other:?}"),
    }
}

async fn listed(auth: &AuthState, current: Option<&str>) -> SessionList {
    auth.list_sessions(current).await.expect("the list")
}

fn names(list: &SessionList) -> Vec<(&str, &str)> {
    let mut names: Vec<(&str, &str)> = list
        .sessions
        .iter()
        .map(|entry| (entry.username.as_str(), entry.kind.as_str()))
        .collect();
    names.sort();
    names
}

fn entry_of<'a>(list: &'a SessionList, username: &str) -> &'a SessionEntry {
    let mut found = list.sessions.iter().filter(|e| e.username == username);
    let entry = found.next().expect("a session of that user");
    assert!(
        found.next().is_none(),
        "more than one session of {username}"
    );
    entry
}

fn seconds_between(earlier: &str, later: &str) -> u64 {
    let earlier = system_time_from_iso_datetime(earlier).expect("a timestamp");
    let later = system_time_from_iso_datetime(later).expect("a timestamp");
    later.duration_since(earlier).unwrap().as_secs()
}

#[tokio::test]
async fn the_list_describes_each_session_and_carries_no_token() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    store.put("bob", "editor", 2, 0);
    let auth = store.auth();
    let alice = login_from(&auth, LAN_IP, "alice", false).await;
    auth.advance(Duration::from_secs(120));
    // An IPv4-mapped address is shown as the IPv4 address it is.
    let mapped: IpAddr = "::ffff:192.168.1.40".parse().unwrap();
    let bob = login_from(&auth, mapped, "bob", true).await;
    auth.advance(Duration::from_secs(60));
    // bob's last request is 60 s after his login; alice's is her login.
    assert!(is_live(&auth, &bob).await);
    auth.advance(Duration::from_secs(30));

    let list = listed(&auth, Some(&alice)).await;
    assert_eq!(list.public_viewers, 0);
    assert_eq!(names(&list), [("alice", "account"), ("bob", "account")]);
    // Oldest first.
    assert_eq!(list.sessions[0].username, "alice");

    let a = entry_of(&list, "alice");
    assert_eq!(
        (a.display_name.as_str(), a.role.as_str(), a.remembered),
        ("alice name", "admin", false)
    );
    assert_eq!(a.ip.as_deref(), Some("192.168.1.23"));
    assert!(a.current);
    assert_eq!(a.started_at, a.last_active_at);

    let b = entry_of(&list, "bob");
    assert_eq!((b.role.as_str(), b.remembered), ("editor", true));
    assert_eq!(b.ip.as_deref(), Some("192.168.1.40"));
    assert!(!b.current);
    assert_eq!(seconds_between(&a.started_at, &b.started_at), 120);
    assert_eq!(seconds_between(&b.started_at, &b.last_active_at), 60);
    // `YYYY-MM-DD HH:MM:SS`, like the other timestamps of the API.
    assert_eq!(a.started_at.len(), 19);

    // Nothing of a token is in the answer: not the token, not a part of it.
    // Only its 8 and 12 digit groups are looked for: a group of 4 is in the
    // answer by chance now and then (an entry's own random id, the year).
    let wire = serde_json::to_string(&list).unwrap();
    for token in [&alice, &bob] {
        assert!(!wire.contains(token.as_str()));
        let parts: Vec<&str> = token.split('-').filter(|part| part.len() >= 8).collect();
        assert_eq!(parts.len(), 2, "the shape of a token changed");
        for part in parts {
            assert!(!wire.contains(part), "a part of a token is on the wire");
        }
    }
    assert_ne!(a.id, alice);
    assert_ne!(a.id, b.id);
    let keys: Vec<&str> = serde_json::to_value(a)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .into_iter()
        .map(|key| match key {
            "id" | "username" | "accountId" | "displayName" | "role" | "kind" | "startedAt"
            | "lastActiveAt" | "remembered" | "ip" | "current" => "known",
            other => panic!("unexpected key {other}"),
        })
        .collect();
    assert_eq!(keys.len(), 11);
}

#[tokio::test]
async fn a_session_without_a_known_address_has_a_null_ip() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    let auth = store.auth();
    // What an app's own sign-in route does (`issue_account_token`).
    auth.issue_account_token(store.get("alice").unwrap(), false);
    let list = listed(&auth, None).await;
    let entry = entry_of(&list, "alice");
    assert_eq!(entry.ip, None);
    assert!(!entry.current);
    assert_eq!(
        serde_json::to_value(entry).unwrap()["ip"],
        serde_json::Value::Null
    );
}

#[tokio::test]
async fn reading_the_list_does_not_slide_the_idle_window_of_the_listed_sessions() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    store.put("bob", "viewer", 2, 0);
    let auth = store.auth();
    let alice = login_token(&auth, "alice", false).await;
    let bob = login_token(&auth, "bob", false).await;
    let idle = TokenPolicy::default().idle_ttl;

    auth.advance(idle - Duration::from_secs(60));
    // The administrator's own request is use of ITS session, as always.
    assert!(is_live(&auth, &alice).await);
    let before = listed(&auth, Some(&alice)).await;
    assert_eq!(names(&before), [("alice", "account"), ("bob", "account")]);
    let bob_before = entry_of(&before, "bob");
    assert_eq!(bob_before.started_at, bob_before.last_active_at);

    auth.advance(Duration::from_secs(30));
    let again = listed(&auth, Some(&alice)).await;
    // Still the instant of his login: the first read did not count as use.
    let bob_again = entry_of(&again, "bob");
    assert_eq!(bob_again.started_at, bob_again.last_active_at);
    let alice_again = entry_of(&again, "alice");
    assert_eq!(
        seconds_between(&alice_again.started_at, &alice_again.last_active_at),
        (idle - Duration::from_secs(60)).as_secs()
    );

    auth.advance(Duration::from_secs(31));
    // bob's window ran out although the list was read twice meanwhile.
    let after = listed(&auth, Some(&alice)).await;
    assert_eq!(names(&after), [("alice", "account")]);
    assert!(!is_live(&auth, &bob).await);
    assert!(is_live(&auth, &alice).await);
}

#[tokio::test]
async fn expired_stale_and_deleted_sessions_are_not_listed() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    store.put("bob", "editor", 2, 0);
    store.put("carol", "viewer", 3, 0);
    store.put("dave", "viewer", 4, 0);
    let auth = store.auth();
    let _alice = login_token(&auth, "alice", true).await;
    let _bob = login_token(&auth, "bob", true).await;
    let _carol = login_token(&auth, "carol", true).await;
    // Not remembered: the regular policy applies to it.
    let _dave = login_token(&auth, "dave", false).await;
    assert_eq!(listed(&auth, None).await.sessions.len(), 4);

    // bob's epoch moved (his sessions end at their next request); carol was
    // deleted; dave's token ran past the regular absolute lifetime.
    store.put("bob", "editor", 2, 1);
    store.remove("carol");
    auth.advance(TokenPolicy::default().absolute_ttl + Duration::from_secs(1));
    let lookups = store.lookups.load(Ordering::SeqCst);
    let list = listed(&auth, None).await;
    assert_eq!(names(&list), [("alice", "account")]);
    // One read per account that still has a token in memory.
    assert_eq!(store.lookups.load(Ordering::SeqCst), lookups + 3);
    // The list removed nothing and decided nothing for the sessions.
    assert_eq!(auth.session_count(), 4);

    // A recreated account does not show the old account's session.
    store.put("carol", "viewer", 30, 0);
    assert_eq!(names(&listed(&auth, None).await), [("alice", "account")]);
}

#[tokio::test]
async fn the_current_role_and_name_are_shown_and_each_account_is_read_once() {
    let store = FakeStore::default();
    store.put("alice", "viewer", 1, 0);
    let auth = store.auth();
    let _one = login_token(&auth, "alice", false).await;
    let _two = login_token(&auth, "alice", true).await;
    // A change that keeps the stamp (the fake store's display data).
    store
        .accounts
        .lock()
        .unwrap()
        .get_mut("alice")
        .unwrap()
        .identity
        .role = "admin".to_string();
    let lookups = store.lookups.load(Ordering::SeqCst);
    let list = listed(&auth, None).await;
    assert_eq!(list.sessions.len(), 2);
    assert!(list.sessions.iter().all(|entry| entry.role == "admin"));
    assert_eq!(store.lookups.load(Ordering::SeqCst), lookups + 1);
}

#[tokio::test]
async fn a_store_failure_fails_the_whole_list() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    let auth = store.auth();
    let token = login_token(&auth, "alice", false).await;
    store.failing.store(true, Ordering::SeqCst);
    assert!(auth.list_sessions(Some(&token)).await.is_err());
    store.failing.store(false, Ordering::SeqCst);
    assert_eq!(listed(&auth, Some(&token)).await.sessions.len(), 1);
}

/// Start `list_sessions` and hold its (first) lookup in flight.
async fn list_held_in_lookup(
    store: &FakeStore,
    auth: &AuthState,
) -> (
    tokio::task::JoinHandle<Result<SessionList, BantoError>>,
    tokio::sync::oneshot::Sender<()>,
) {
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    *store.lookup_gate.lock().unwrap() = Some((entered_tx, release_rx));
    let pending = {
        let auth = auth.clone();
        tokio::spawn(async move { auth.list_sessions(None).await })
    };
    entered_rx.await.expect("the lookup started");
    (pending, release_tx)
}

#[tokio::test]
async fn a_session_that_ended_while_the_accounts_were_read_is_not_listed() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    let auth = store.auth();
    let gone = login_token(&auth, "alice", false).await;
    let stays = login_token(&auth, "alice", false).await;
    let stays_id = {
        let list = listed(&auth, Some(&stays)).await;
        list.sessions.iter().find(|e| e.current).unwrap().id.clone()
    };

    let (pending, release) = list_held_in_lookup(&store, &auth).await;
    // No lock is held while the account is read: a logout goes through.
    auth.logout(&gone);
    release.send(()).unwrap();
    let list = pending.await.unwrap().unwrap();
    assert_eq!(list.sessions.len(), 1);
    assert_eq!(list.sessions[0].id, stays_id);
}

#[tokio::test]
async fn a_session_rebound_while_the_accounts_were_read_is_judged_by_one_more_read() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    let auth = store.auth();
    let keeps = login_token(&auth, "alice", false).await;
    let ends = login_token(&auth, "alice", false).await;
    let stamp = store.get("alice").unwrap().stamp;

    // The held lookup read the account BEFORE its password change.
    let (pending, release) = list_held_in_lookup(&store, &auth).await;
    *store.stale_answer.lock().unwrap() = store.get("alice");
    store.put("alice", "admin", 1, 1);
    assert!(auth.rotate_session_epoch(&keeps, stamp, 1));
    release.send(()).unwrap();
    let list = pending.await.unwrap().unwrap();
    // The session that changed the password is live; the other one is not.
    assert_eq!(list.sessions.len(), 1);
    assert!(is_live(&auth, &keeps).await);
    assert!(!is_live(&auth, &ends).await);
    let current = listed(&auth, Some(&keeps)).await;
    assert_eq!(current.sessions[0].id, list.sessions[0].id);
}

#[tokio::test]
async fn unstamped_tokens_are_not_listed_once_a_lookup_is_installed() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    let auth = store.auth();
    auth.issue_token(store.get("alice").unwrap().identity);
    assert!(listed(&auth, None).await.sessions.is_empty());

    // Without a lookup there is nothing to check them against: listed as is.
    let plain = store.auth_without_revocation();
    plain.issue_token(store.get("alice").unwrap().identity);
    assert_eq!(names(&listed(&plain, None).await), [("alice", "account")]);
}

fn device_spec() -> GrantSpec {
    GrantSpec::new(
        GrantKind::new("device_panel").unwrap(),
        Identity {
            id: "panel-1".to_string(),
            name: "操作盤 1".to_string(),
            role: "viewer".to_string(),
            account_id: None,
        },
        always_true(),
    )
}

#[tokio::test]
async fn grant_sessions_are_rows_and_public_viewers_are_only_counted() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    let auth = store.auth();
    let alice = login_token(&auth, "alice", false).await;
    let viewer = public_viewer_spec();
    let _v1 = issue(&auth, &viewer);
    let _v2 = issue(&auth, &viewer);
    let device = device_spec();
    let _panel = auth
        .issue_grant_for_peer(&device, auth.grant_generation(&device.kind), Some(LAN_IP))
        .unwrap();
    let _commissioning = issue(&auth, &commissioning_spec());

    let lookups = store.lookups.load(Ordering::SeqCst);
    let list = listed(&auth, Some(&alice)).await;
    assert_eq!(list.public_viewers, 2);
    assert_eq!(
        names(&list),
        [
            ("alice", "account"),
            ("commissioning", "commissioning"),
            ("panel-1", "device_panel"),
        ]
    );
    let panel = entry_of(&list, "panel-1");
    assert_eq!(panel.ip.as_deref(), Some("192.168.1.23"));
    assert_eq!(panel.display_name, "操作盤 1");
    assert_eq!(entry_of(&list, "commissioning").ip, None);
    // Only an account session names an account.
    assert_eq!(entry_of(&list, "alice").account_id, Some(1));
    assert_eq!(panel.account_id, None);
    // Only the account was read from the store.
    assert_eq!(store.lookups.load(Ordering::SeqCst), lookups + 1);
    let wire = serde_json::to_value(&list).unwrap();
    assert_eq!(wire["publicViewers"], 2);
    assert_eq!(wire["sessions"].as_array().unwrap().len(), 3);

    // No-login mode: account sessions are gone, grant sessions stay.
    auth.switch_auth_mode(AuthMode::NoLogin);
    let list = listed(&auth, None).await;
    assert_eq!(list.public_viewers, 2);
    assert_eq!(
        names(&list),
        [
            ("commissioning", "commissioning"),
            ("panel-1", "device_panel")
        ]
    );
}

fn id_of(list: &SessionList, current: bool, username: &str) -> String {
    list.sessions
        .iter()
        .find(|e| e.username == username && e.current == current)
        .expect("that session")
        .id
        .clone()
}

#[tokio::test]
async fn revoking_one_session_ends_only_that_one() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    store.put("bob", "editor", 2, 0);
    let auth = store.auth();
    let admin = login_token(&auth, "alice", false).await;
    let admin_other = login_token(&auth, "alice", true).await;
    let bob = login_from(&auth, LAN_IP, "bob", false).await;
    let bob_other = login_token(&auth, "bob", false).await;

    let list = listed(&auth, Some(&bob)).await;
    let bob_id = id_of(&list, true, "bob");
    let list = listed(&auth, Some(&admin)).await;
    let admin_other_id = id_of(&list, false, "alice");

    let revoked = auth.revoke_session(&bob_id, Some(&admin)).unwrap();
    assert_eq!(
        (revoked.username.as_str(), revoked.kind.as_str()),
        ("bob", "account")
    );
    assert_eq!(revoked.started_at.len(), 19);
    // What goes to the audit row has no address and no token in it.
    let debug = format!("{revoked:?}");
    assert!(!debug.contains("192.168.1.23") && !debug.contains(bob.as_str()));

    assert!(!is_live(&auth, &bob).await);
    for token in [&admin, &admin_other, &bob_other] {
        assert!(is_live(&auth, token).await);
    }
    // One's own OTHER session can be ended.
    auth.revoke_session(&admin_other_id, Some(&admin)).unwrap();
    assert!(!is_live(&auth, &admin_other).await);
    assert!(is_live(&auth, &admin).await);
    assert_eq!(listed(&auth, Some(&admin)).await.sessions.len(), 2);
}

#[tokio::test]
async fn an_id_that_ended_is_not_found_and_never_names_a_later_session() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    store.put("bob", "editor", 2, 0);
    let auth = store.auth();
    let admin = login_token(&auth, "alice", false).await;
    let bob = login_token(&auth, "bob", false).await;
    let old_id = id_of(&listed(&auth, Some(&admin)).await, false, "bob");

    auth.revoke_session(&old_id, Some(&admin)).unwrap();
    let not_found = |err: BantoError| match err {
        BantoError::NotFound { resource, id } => {
            assert_eq!(resource, "sessions");
            // What the caller sent is not echoed back.
            assert_eq!(id, "");
        }
        other => panic!("expected NotFound, got {other:?}"),
    };
    not_found(auth.revoke_session(&old_id, Some(&admin)).unwrap_err());

    // bob logs in again, from the same place: a new session, a new id.
    let bob_again = login_token(&auth, "bob", false).await;
    let new_id = id_of(&listed(&auth, Some(&admin)).await, false, "bob");
    assert_ne!(new_id, old_id);
    not_found(auth.revoke_session(&old_id, Some(&admin)).unwrap_err());
    assert!(is_live(&auth, &bob_again).await);
    assert!(!is_live(&auth, &bob).await);

    // A logged-out session's id is gone too, and so is an expired one's.
    auth.logout(&bob_again);
    not_found(auth.revoke_session(&new_id, Some(&admin)).unwrap_err());
    let carol_like = login_token(&auth, "bob", false).await;
    let expiring = id_of(&listed(&auth, Some(&admin)).await, false, "bob");
    auth.advance(TokenPolicy::default().idle_ttl - Duration::from_secs(1));
    assert!(is_live(&auth, &admin).await);
    auth.advance(Duration::from_secs(2));
    not_found(auth.revoke_session(&expiring, Some(&admin)).unwrap_err());
    assert!(!is_live(&auth, &carol_like).await);

    // A token is never an id (nor is anything else).
    for bogus in [admin.as_str(), "", "no-such-id"] {
        not_found(auth.revoke_session(bogus, Some(&admin)).unwrap_err());
    }
    assert!(is_live(&auth, &admin).await);
}

#[tokio::test]
async fn the_current_session_and_grant_sessions_are_refused() {
    let store = FakeStore::default();
    store.put("alice", "admin", 1, 0);
    let auth = store.auth();
    let admin = login_token(&auth, "alice", false).await;
    let device = device_spec();
    let panel = auth
        .issue_grant_for_peer(&device, auth.grant_generation(&device.kind), Some(LAN_IP))
        .unwrap();
    let list = listed(&auth, Some(&admin)).await;
    let own = id_of(&list, true, "alice");
    let panel_id = id_of(&list, false, "panel-1");

    let refused = |err: BantoError, message: &str| {
        assert!(
            matches!(&err, BantoError::Other(m) if m == message),
            "{err:?}"
        )
    };
    refused(
        auth.revoke_session(&own, Some(&admin)).unwrap_err(),
        REVOKE_CURRENT_SESSION_MESSAGE,
    );
    refused(
        auth.revoke_session(&panel_id, Some(&admin)).unwrap_err(),
        REVOKE_GRANT_SESSION_MESSAGE,
    );
    assert!(is_live(&auth, &admin).await);
    assert!(is_live(&auth, &panel).await);
    assert_eq!(auth.session_count(), 2);

    // A caller that is not one of these sessions (the desktop window) may
    // end any account session, this one included.
    auth.revoke_session(&own, None).unwrap();
    assert!(!is_live(&auth, &admin).await);
}

/// The row names the account its session was made for. An account deleted and
/// made again under the same name has another id: the old session is not
/// listed any more, and the new one carries the new id (review of PR #1439).
#[tokio::test]
async fn a_row_carries_the_id_of_its_own_account_not_of_a_namesake() {
    let store = FakeStore::default();
    store.put("alice", "editor", 7, 0);
    let auth = store.auth();
    let _old = login_token(&auth, "alice", false).await;
    assert_eq!(listed(&auth, None).await.sessions[0].account_id, Some(7));

    store.put("alice", "editor", 12, 0);
    assert!(listed(&auth, None).await.sessions.is_empty());
    let _new = login_token(&auth, "alice", false).await;
    let list = listed(&auth, None).await;
    assert_eq!(list.sessions.len(), 1);
    assert_eq!(list.sessions[0].account_id, Some(12));
}
