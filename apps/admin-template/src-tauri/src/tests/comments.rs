//! Issue #1365 (docs/design/record-comments-design.md §4.2-4.3): the
//! `comments_*` commands, the Tauri twins of `/api/comments*` - the same
//! floors, the same writer rule, the same refusals and the same audit rows,
//! `origin` aside (conventions §1). The REST side is tested in
//! `admin-template-core`'s `rest/tests/comments.rs` against the same JSON;
//! the rules themselves in that crate's `comment_wiring/tests.rs`.
//!
//! A command takes `resource` / `resource_id` / `body` / `id` / `version`
//! and nothing else, so there is no argument a caller could put an account
//! id into.

use super::*;
use admin_template_core::comment_wiring::{
    with_comment_interrupt_for_tests, with_comment_refusal_for_tests, CommentAccess, CommentCaller,
    CommentInterrupt,
};
use admin_template_core::users::{PermissionCatalog, PermissionKey};
use banto_core::ListParams;
use serde_json::{json, Value};

const SECRET: &str = "the text of the comment";

/// Accounts `manager` (admin), `alice` and `bob` (editors), `viewer`; items 1
/// and 2, whose deletes go to the trash. Nobody is signed in.
async fn comments_state() -> AppState {
    let mut state = app_state().await;
    state.items = state.items.clone().with_trash();
    state.users = state.users.clone().with_permission_catalog(
        PermissionCatalog::empty()
            .register("notes.use", "perm.notes", "perm.notes_desc")
            .unwrap(),
    );
    for (name, role) in [
        ("manager", Role::Admin),
        ("alice", Role::Editor),
        ("bob", Role::Editor),
        ("viewer", Role::Viewer),
    ] {
        state
            .users
            .create_user(name, "password123", &format!("{name} さん"), role)
            .await
            .expect("create_user");
    }
    // Items 1 and 2 are rows of the sample seed.
    state
}

/// Sign in as the account `name`, as it is in the database now.
async fn sign_in(state: &AppState, name: &str) {
    let user = state
        .users
        .get_by_username(name)
        .await
        .expect("users")
        .expect("the account");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
}

/// A comment the current session writes on `item`: `(id, version)`.
async fn written(state: &AppState, item: &str) -> (i64, i64) {
    let comment = comments_create_body(state, "items", item, SECRET)
        .await
        .expect("a comment");
    (comment.comment.id, comment.comment.version)
}

/// The audit rows of resource `comments`, oldest first, with `detail` parsed.
async fn audit_rows(state: &AppState) -> Vec<Value> {
    let mut rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.retain(|row| row.resource == "comments");
    rows.sort_by_key(|row| row.id);
    rows.iter()
        .map(|row| {
            let mut row = serde_json::to_value(row).unwrap();
            if let Some(detail) = row["detail"].as_str() {
                row["detail"] = serde_json::from_str(detail).unwrap();
            }
            row
        })
        .collect()
}

/// The events sent since the last call, without the ones the items service
/// sends for its own rows (this state's `items` notifies; a test here deletes
/// an item).
fn sent(events: &mut broadcast::Receiver<ServerEvent>) -> Vec<ServerEvent> {
    let mut sent = Vec::new();
    while let Ok(event) = events.try_recv() {
        let of_items = matches!(
            &event,
            ServerEvent::ResourceChanged { resource } if resource == "items" || resource == "trash"
        );
        if !of_items {
            sent.push(event);
        }
    }
    sent
}

async fn stored(state: &AppState) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM record_comments")
        .fetch_one(state.resources.db().as_sqlite().unwrap())
        .await
        .unwrap()
}

fn is_missing_comment(err: &BantoError, id: i64) -> bool {
    matches!(err, BantoError::NotFound { resource, id: found }
        if resource == "comments" && *found == id.to_string())
}

fn is_missing_parent(err: &BantoError, item: &str) -> bool {
    matches!(err, BantoError::NotFound { resource, id } if resource == "items" && id == item)
}

/// What the webview receives for `err`.
fn wire(err: &BantoError) -> String {
    serde_json::to_string(err).expect("an error serializes")
}

/// The floors: no session is `Unauthorized`, a viewer reads and does not
/// write (with a `denied` row), an editor writes. The wire shape of a row is
/// REST's.
#[tokio::test]
async fn comments_floors_and_wire_shape() {
    let state = comments_state().await;
    let mut events = state.events.subscribe();
    sign_in(&state, "alice").await;
    let (id, version) = written(&state, "1").await;
    sent(&mut events);

    state.set_session_for_test(None);
    assert!(matches!(
        comments_list_body(&state, "items", "1", None).await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        comments_create_body(&state, "items", "1", "x").await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        comments_update_body(&state, id, version, "x").await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        comments_delete_body(&state, id, version).await,
        Err(BantoError::Unauthorized)
    ));

    sign_in(&state, "viewer").await;
    let page = comments_list_body(&state, "items", "1", None)
        .await
        .unwrap();
    let page = serde_json::to_value(&page).unwrap();
    assert_eq!(page["hasMore"], false);
    let row = &page["rows"][0];
    assert_eq!(
        row,
        &json!({
            "id": id,
            "resource": "items",
            "resourceId": "1",
            "body": SECRET,
            "authorUsername": "alice",
            "authorName": "alice さん",
            "createdAt": row["createdAt"],
            "updatedAt": null,
            "version": 1,
            "canEdit": false,
            "canDelete": false,
        })
    );
    let before = audit_rows(&state).await.len();
    assert!(matches!(
        comments_create_body(&state, "items", "1", "x").await,
        Err(BantoError::Forbidden)
    ));
    assert!(matches!(
        comments_update_body(&state, id, version, "x").await,
        Err(BantoError::Forbidden)
    ));
    assert!(matches!(
        comments_delete_body(&state, id, version).await,
        Err(BantoError::Forbidden)
    ));
    let rows = audit_rows(&state).await;
    assert_eq!(rows.len(), before + 3);
    assert!(rows[before..].iter().all(|row| row["result"] == "denied"
        && row["actorUsername"] == "viewer"
        && row["origin"] == "tauri"));
    assert!(sent(&mut events).is_empty(), "a refusal sends no event");
    assert_eq!(stored(&state).await, 1);
}

/// The writer edits and deletes; another editor does neither; an admin
/// deletes and does not edit. The audit rows carry the parent and the
/// length, never the text; one event per successful write.
#[tokio::test]
async fn only_the_writer_edits_and_an_admin_may_delete() {
    let state = comments_state().await;
    let mut events = state.events.subscribe();
    sign_in(&state, "alice").await;
    let (id, version) = written(&state, "1").await;
    let alice_uid: String =
        sqlx::query_scalar("SELECT author_uid FROM record_comments WHERE id = ?")
            .bind(id)
            .fetch_one(state.resources.db().as_sqlite().unwrap())
            .await
            .unwrap();
    assert!(!alice_uid.is_empty());

    for other in ["bob", "manager"] {
        sign_in(&state, other).await;
        let refused = comments_update_body(&state, id, version, "x").await;
        assert!(matches!(refused, Err(BantoError::Forbidden)), "{other}");
    }
    sign_in(&state, "bob").await;
    assert!(matches!(
        comments_delete_body(&state, id, version).await,
        Err(BantoError::Forbidden)
    ));

    sign_in(&state, "alice").await;
    let edited = comments_update_body(&state, id, version, "edited")
        .await
        .unwrap();
    assert_eq!(edited.comment.body, "edited");
    assert!(edited.can_edit && edited.can_delete);
    sign_in(&state, "manager").await;
    let listed = comments_list_body(&state, "items", "1", None)
        .await
        .unwrap();
    assert!(!listed.rows[0].can_edit && listed.rows[0].can_delete);
    comments_delete_body(&state, id, edited.comment.version)
        .await
        .unwrap();

    let rows = audit_rows(&state).await;
    let shape: Vec<(&str, &str, &Value)> = rows
        .iter()
        .map(|row| {
            (
                row["action"].as_str().unwrap(),
                row["result"].as_str().unwrap(),
                &row["detail"],
            )
        })
        .collect();
    let parent =
        |chars: usize| json!({ "parentResource": "items", "parentId": "1", "chars": chars });
    let refused = json!({ "commentId": id.to_string(), "reason": "author" });
    assert_eq!(
        shape,
        vec![
            ("create", "ok", &parent(SECRET.chars().count())),
            ("denied", "denied", &refused),
            ("denied", "denied", &refused),
            ("denied", "denied", &refused),
            ("update", "ok", &parent(6)),
            ("delete", "ok", &parent(6)),
        ]
    );
    for row in &rows {
        let detail = row["detail"].to_string();
        assert!(
            !detail.contains(SECRET) && !detail.contains("edited") && !detail.contains(&alice_uid),
            "{detail}"
        );
        assert_eq!(row["origin"], "tauri");
    }
    assert_eq!(rows[0]["entityId"], id.to_string());

    let sent = sent(&mut events);
    assert_eq!(sent.len(), 3, "{sent:?}");
    for event in sent {
        assert!(!serde_json::to_string(&event).unwrap().contains("items"));
        assert!(
            matches!(event, ServerEvent::ResourceChanged { resource } if resource == "comments")
        );
    }
}

/// "The writer" is the account, not the name: a new account that got a
/// deleted account's name is not the writer; the same account under another
/// name is.
#[tokio::test]
async fn the_writer_is_the_account_not_the_name() {
    let state = comments_state().await;
    sign_in(&state, "alice").await;
    let (first, first_version) = written(&state, "1").await;
    sign_in(&state, "bob").await;
    let (second, second_version) = written(&state, "1").await;
    let pool = state.resources.db().as_sqlite().unwrap();

    let alice = state.users.get_by_username("alice").await.unwrap().unwrap();
    state.users.delete_user(alice.id, None).await.unwrap();
    state
        .users
        .create_user("alice", "password456", "alice さん", Role::Editor)
        .await
        .unwrap();
    sign_in(&state, "alice").await;
    let page = comments_list_body(&state, "items", "1", None)
        .await
        .unwrap();
    let row = page
        .rows
        .iter()
        .find(|row| row.comment.id == first)
        .unwrap();
    assert_eq!(row.comment.author_username, "alice");
    assert!(!row.can_edit && !row.can_delete);
    assert!(matches!(
        comments_update_body(&state, first, first_version, "x").await,
        Err(BantoError::Forbidden)
    ));
    assert!(matches!(
        comments_delete_body(&state, first, first_version).await,
        Err(BantoError::Forbidden)
    ));

    sqlx::query(
        "UPDATE users SET username = 'robert', display_name = 'Robert' WHERE username = 'bob'",
    )
    .execute(pool)
    .await
    .unwrap();
    sign_in(&state, "robert").await;
    let edited = comments_update_body(&state, second, second_version, "edited")
        .await
        .unwrap();
    assert_eq!(edited.comment.author_username, "bob");
    comments_delete_body(&state, second, edited.comment.version)
        .await
        .unwrap();
}

/// The no-login desktop session has no account: it writes by the mode's
/// role, but it is not the writer of what it wrote. As `admin` it deletes.
#[tokio::test]
async fn the_no_login_session_cannot_edit_even_what_it_wrote() {
    let state = comments_state().await;
    start_in_no_login_mode(&state, Role::Editor).await;
    let created = comments_create_body(&state, "items", "1", "from the desk")
        .await
        .unwrap();
    assert!(!created.can_edit && !created.can_delete);
    let (id, version) = (created.comment.id, created.comment.version);
    let stored_uid: Option<String> =
        sqlx::query_scalar("SELECT author_uid FROM record_comments WHERE id = ?")
            .bind(id)
            .fetch_one(state.resources.db().as_sqlite().unwrap())
            .await
            .unwrap();
    assert_eq!(stored_uid, None);
    assert!(matches!(
        comments_update_body(&state, id, version, "x").await,
        Err(BantoError::Forbidden)
    ));
    assert!(matches!(
        comments_delete_body(&state, id, version).await,
        Err(BantoError::Forbidden)
    ));

    // The same session kind again, as `admin`: still nobody's writer.
    start_in_no_login_mode(&state, Role::Admin).await;
    let own = comments_create_body(&state, "items", "1", "from the admin desk")
        .await
        .unwrap();
    assert!(!own.can_edit && own.can_delete);
    for target in [id, own.comment.id] {
        assert!(matches!(
            comments_update_body(&state, target, 1, "x").await,
            Err(BantoError::Forbidden)
        ));
    }
    comments_delete_body(&state, id, version).await.unwrap();
    // Recorded as the built-in `admin`'s, which has no account id.
    let rows = audit_rows(&state).await;
    let last = rows.last().unwrap();
    assert_eq!(
        (&last["action"], &last["actorUsername"]),
        (&json!("delete"), &json!("admin"))
    );
    assert!(last["actorUid"].is_null());
}

fn refuse_reading_item_1(
    access: CommentAccess,
    _: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> bool {
    access == CommentAccess::Read && resource == "items" && resource_id == "1"
}

/// The parent: missing, in the trash, not canonical, not supported, hidden by
/// the hook. Walking comment ids tells nothing about parents or texts.
#[tokio::test]
async fn comments_of_a_parent_out_of_reach_answer_like_none() {
    let state = comments_state().await;
    let mut events = state.events.subscribe();
    sign_in(&state, "alice").await;
    let (hidden, hidden_version) = written(&state, "1").await;
    let (trashed, trashed_version) = written(&state, "2").await;
    sent(&mut events);
    let before = audit_rows(&state).await.len();

    for (resource, item) in [("users", "1"), ("items", "01"), ("items", "abc")] {
        let listed = comments_list_body(&state, resource, item, None).await;
        assert!(
            matches!(listed, Err(BantoError::BadRequest(_))),
            "{resource}/{item}"
        );
        let created = comments_create_body(&state, resource, item, "x").await;
        assert!(
            matches!(created, Err(BantoError::BadRequest(_))),
            "{resource}/{item}"
        );
    }
    let missing = "999999999";
    let listed = comments_list_body(&state, "items", missing, None)
        .await
        .unwrap_err();
    assert!(is_missing_parent(&listed, missing), "{listed}");
    let created = comments_create_body(&state, "items", missing, "x")
        .await
        .unwrap_err();
    assert!(is_missing_parent(&created, missing), "{created}");

    state.items.delete_as(2, None, Some("bob")).await.unwrap();
    let listed = comments_list_body(&state, "items", "2", None)
        .await
        .unwrap_err();
    assert!(is_missing_parent(&listed, "2"), "{listed}");
    let created = comments_create_body(&state, "items", "2", "x")
        .await
        .unwrap_err();
    assert!(is_missing_parent(&created, "2"), "{created}");

    with_comment_refusal_for_tests(refuse_reading_item_1, async {
        for (id, version) in [
            (hidden, hidden_version),
            (hidden, hidden_version + 3),
            (trashed, trashed_version),
            (trashed, trashed_version + 3),
            (4242, 1),
        ] {
            for who in ["alice", "manager"] {
                sign_in(&state, who).await;
                let edited = comments_update_body(&state, id, version, "x")
                    .await
                    .unwrap_err();
                assert!(is_missing_comment(&edited, id), "{who} {id}: {edited}");
                assert!(!wire(&edited).contains("current"));
                let removed = comments_delete_body(&state, id, version).await.unwrap_err();
                assert!(is_missing_comment(&removed, id), "{who} {id}: {removed}");
            }
        }
        sign_in(&state, "alice").await;
        let listed = comments_list_body(&state, "items", "1", None)
            .await
            .unwrap_err();
        assert!(is_missing_parent(&listed, "1"), "{listed}");
    })
    .await;

    assert_eq!(stored(&state).await, 2);
    assert!(sent(&mut events).is_empty());
    let rows = audit_rows(&state).await;
    // The hidden comment: 2 versions x 2 callers x 2 commands.
    assert_eq!(rows.len(), before + 8);
    for row in &rows[before..] {
        assert_eq!(row["result"], "denied");
        assert_eq!(
            row["detail"],
            json!({ "commentId": hidden.to_string(), "reason": "parent" })
        );
    }
}

/// A stale version: the writer (and an admin deleting) gets the conflict
/// with the comment as it is now, without an id of the writer; everyone else
/// gets their refusal, without `current`. Nothing of it reaches the audit
/// log.
#[tokio::test]
async fn a_stale_version_conflicts_with_current_only_for_those_who_may_write() {
    let state = comments_state().await;
    let mut events = state.events.subscribe();
    sign_in(&state, "alice").await;
    let (id, version) = written(&state, "1").await;
    sent(&mut events);
    let before = audit_rows(&state).await.len();
    let stale = version + 4;

    let current_of = |err: BantoError| match err {
        BantoError::Conflict { current, .. } => current.expect("the comment as it is now"),
        other => panic!("expected a conflict, got {other}"),
    };
    let conflict = comments_update_body(&state, id, stale, "x")
        .await
        .unwrap_err();
    assert!(!wire(&conflict).to_lowercase().contains("uid"));
    let current = current_of(conflict);
    assert_eq!(current["body"], SECRET);
    assert_eq!(current["version"], version);
    assert_eq!(
        (&current["canEdit"], &current["canDelete"]),
        (&json!(true), &json!(true))
    );

    sign_in(&state, "manager").await;
    let current = current_of(comments_delete_body(&state, id, stale).await.unwrap_err());
    assert_eq!(
        (&current["canEdit"], &current["canDelete"]),
        (&json!(false), &json!(true))
    );
    let refused = comments_update_body(&state, id, stale, "x")
        .await
        .unwrap_err();
    assert!(matches!(refused, BantoError::Forbidden), "{refused}");

    for who in ["bob", "viewer"] {
        sign_in(&state, who).await;
        let refused = comments_update_body(&state, id, stale, "x")
            .await
            .unwrap_err();
        assert!(matches!(refused, BantoError::Forbidden), "{who}: {refused}");
        assert!(!wire(&refused).contains(SECRET));
        let refused = comments_delete_body(&state, id, stale).await.unwrap_err();
        assert!(matches!(refused, BantoError::Forbidden), "{who}: {refused}");
    }
    state.items.delete_as(1, None, Some("bob")).await.unwrap();
    sign_in(&state, "alice").await;
    let gone = comments_update_body(&state, id, stale, "x")
        .await
        .unwrap_err();
    assert!(
        is_missing_comment(&gone, id),
        "the parent went to the trash: {gone}"
    );

    assert!(sent(&mut events).is_empty(), "no write succeeded");
    let rows = audit_rows(&state).await;
    // The conflicts and the not-found record nothing; the five refusals do.
    assert_eq!(rows.len(), before + 5);
    for row in &rows {
        let text = row.to_string();
        assert!(
            !text.contains(SECRET) && !text.contains("current"),
            "{text}"
        );
    }
    assert_eq!(stored(&state).await, 1);
}

/// Stands for a derived app whose parent is for holders of a permission key.
fn refuse_without_the_key(_: CommentAccess, caller: &CommentCaller<'_>, _: &str, _: &str) -> bool {
    !caller
        .permissions
        .has(&PermissionKey::parse("notes.use").unwrap())
}

/// The Tauri twin of the REST test of the same name: a conflict is answered
/// by the session as of then. Here the window may also have been signed in
/// anew as somebody else.
#[tokio::test]
async fn a_conflict_after_the_caller_lost_its_rights_carries_no_text() {
    for lost in ["nothing", "key", "role", "session", "person"] {
        for deleting in [false, true] {
            let state = std::sync::Arc::new(comments_state().await);
            let alice = state
                .users
                .get_by_username("alice")
                .await
                .unwrap()
                .unwrap()
                .id;
            let manager = state
                .users
                .get_by_username("manager")
                .await
                .unwrap()
                .unwrap()
                .id;
            let key = PermissionKey::parse("notes.use").unwrap();
            for id in [alice, manager] {
                state
                    .users
                    .set_permissions(id, std::slice::from_ref(&key), None, "manager")
                    .await
                    .unwrap();
            }
            sign_in(&state, "alice").await;
            let (id, version) = written(&state, "1").await;
            let before = audit_rows(&state).await.len();

            let other = state.clone();
            let interrupt: CommentInterrupt = std::sync::Arc::new(move |judged| {
                let state = other.clone();
                Box::pin(async move {
                    state
                        .comments
                        .update(judged.id, version, SECRET)
                        .await
                        .unwrap();
                    match lost {
                        "key" => {
                            let none = state
                                .users
                                .set_permissions(alice, &[], None, "manager")
                                .await;
                            none.unwrap();
                        }
                        "role" => {
                            let viewer = state
                                .users
                                .update_user(alice, "alice さん", Role::Viewer)
                                .await;
                            viewer.unwrap();
                        }
                        "session" => state.set_session_for_test(None),
                        "person" => sign_in(&state, "manager").await,
                        _ => {}
                    }
                })
            });
            let write = async {
                if deleting {
                    comments_delete_body(&state, id, version).await
                } else {
                    comments_update_body(&state, id, version, "x")
                        .await
                        .map(|_| ())
                }
            };
            let answer = with_comment_refusal_for_tests(
                refuse_without_the_key,
                with_comment_interrupt_for_tests(interrupt, write),
            )
            .await
            .unwrap_err();
            let context = format!("{lost}, deleting={deleting}: {answer}");
            match lost {
                "nothing" => {
                    let BantoError::Conflict { current, .. } = &answer else {
                        panic!("{context}")
                    };
                    assert_eq!(current.as_ref().unwrap()["body"], SECRET);
                }
                "key" => assert!(is_missing_comment(&answer, id), "{context}"),
                // "role" too: a role change ends the account's sessions.
                _ => assert!(matches!(answer, BantoError::Unauthorized), "{context}"),
            }
            if lost != "nothing" {
                assert!(!wire(&answer).contains(SECRET), "{context}");
            }
            let rows = audit_rows(&state).await;
            let denied = usize::from(lost == "key");
            assert_eq!(rows.len(), before + denied, "{context}");
            assert!(rows.iter().all(|row| !row.to_string().contains(SECRET)));
            assert_eq!(stored(&state).await, 1);
        }
    }
}

/// Issue #1351: the comment commands, for a session whose account must change
/// its password (the part of
/// `a_pending_password_change_is_refused_by_every_command_but_the_named_ones`
/// that goes away with the comments).
#[tokio::test]
async fn a_pending_password_change_is_refused_by_the_comment_commands() {
    let state = &app_state().await;
    login_as_marked_admin(state).await;
    let answers = vec![
        (
            "comments_create",
            comments_create_body(state, "items", "1", SECRET)
                .await
                .map(drop),
        ),
        ("comments_delete", comments_delete_body(state, 1, 1).await),
        (
            "comments_list",
            comments_list_body(state, "items", "1", None)
                .await
                .map(drop),
        ),
        (
            "comments_update",
            comments_update_body(state, 1, 1, SECRET).await.map(drop),
        ),
    ];
    assert_eq!(
        assert_all_refused_for_the_pending_change(answers),
        COMMENTS_COMMANDS_CALLED
    );
    assert_the_refusals_left_no_trace(state, "newcomer").await;
}

async fn comments_of(state: &AppState, item: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM record_comments WHERE resource = 'items' AND resource_id = ?",
    )
    .bind(item)
    .fetch_one(state.resources.db().as_sqlite().unwrap())
    .await
    .unwrap()
}

/// The `detail` of the last audit row of `action` on `resource`.
async fn last_detail(state: &AppState, resource: &str, action: &str) -> Value {
    let mut rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.retain(|row| row.resource == resource && row.action == action);
    rows.sort_by_key(|row| row.id);
    let row = rows.last().expect("an audit row");
    serde_json::from_str(row.detail.as_deref().expect("a detail")).unwrap()
}

/// Design §4.4, the twin of REST's test of the same name: a delete that does
/// not go to the trash - single and bulk - takes the comments of those items.
#[tokio::test]
async fn a_delete_without_the_trash_takes_the_items_comments() {
    // Like `comments_state()`, but this state's items do not use the trash.
    let with_trash = comments_state().await;
    let state = AppState {
        items: ItemsService::new(with_trash.resources.db().clone())
            .with_events(with_trash.events.clone()),
        ..with_trash
    };
    sign_in(&state, "alice").await;
    for item in ["1", "1", "2", "3"] {
        written(&state, item).await;
    }
    let mut events = state.events.subscribe();

    assert_eq!(items_delete_body(&state, 1, None).await.unwrap(), None);
    assert_eq!(comments_of(&state, "1").await, 0);
    assert_eq!(comments_of(&state, "2").await, 1);
    let detail = last_detail(&state, "items", "delete").await;
    assert_eq!(detail["commentsRemoved"], json!(2));
    assert!(!detail.to_string().contains(SECRET));
    assert_eq!(
        sent(&mut events),
        [ServerEvent::ResourceChanged {
            resource: "comments".to_string()
        }]
    );

    let target = admin_template_core::items::BulkDeleteTarget::Ids {
        items: vec![admin_template_core::items::BulkDeleteItem {
            id: 2,
            version: None,
        }],
    };
    items_bulk_delete_body(&state, target).await.unwrap();
    assert_eq!(comments_of(&state, "2").await, 0);
    assert_eq!(comments_of(&state, "3").await, 1);
    let detail = last_detail(&state, "items", "bulk_delete").await;
    assert_eq!(detail["commentsRemoved"], json!(1));

    // The sweep fails: the delete has succeeded all the same.
    sqlx::query("ALTER TABLE record_comments RENAME TO record_comments_away")
        .execute(state.resources.db().as_sqlite().unwrap())
        .await
        .unwrap();
    assert_eq!(items_delete_body(&state, 3, None).await.unwrap(), None);
    let detail = last_detail(&state, "items", "delete").await;
    assert!(detail.get("commentsRemoved").is_none());
}

/// Design §4.4, the twin of REST's test of the same name: in the trash the
/// comments stay, a restore shows them again, and the purge takes them.
#[tokio::test]
async fn the_trash_keeps_the_comments_until_the_purge() {
    let state = comments_state().await;
    sign_in(&state, "alice").await;
    for item in ["1", "2"] {
        written(&state, item).await;
    }

    let deleted = items_delete_body(&state, 1, None).await.unwrap();
    let trash_id = deleted.expect("a trash id").trash_id;
    assert_eq!(comments_of(&state, "1").await, 1);
    let detail = last_detail(&state, "items", "delete").await;
    assert!(detail.get("commentsRemoved").is_none());
    let hidden = comments_list_body(&state, "items", "1", None).await;
    assert!(is_missing_parent(&hidden.unwrap_err(), "1"));

    items_restore_body(&state, vec![trash_id]).await.unwrap();
    let page = comments_list_body(&state, "items", "1", None)
        .await
        .unwrap();
    assert_eq!(page.rows.len(), 1);

    let deleted = items_delete_body(&state, 1, None).await.unwrap();
    let trash_id = deleted.expect("a trash id").trash_id;
    sign_in(&state, "manager").await;
    let answer = trash_purge_body(&state, vec![trash_id]).await.unwrap();
    assert_eq!(
        serde_json::to_value(answer).unwrap(),
        json!({ "purged": 1, "attachmentsPending": 0 })
    );
    assert_eq!(comments_of(&state, "1").await, 0);
    assert_eq!(comments_of(&state, "2").await, 1);
    let detail = last_detail(&state, "items", "purge").await;
    assert_eq!(detail["commentsRemoved"], json!(1));
    assert!(!detail.to_string().contains(SECRET));
}
