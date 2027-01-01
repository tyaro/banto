//! The rules of `comment_wiring`, on the real migration. What the two paths
//! add (floors, audit rows, events, wire shapes) is tested on each path:
//! `rest/tests/comments.rs` and `src-tauri`'s `tests/comments.rs`.

use super::*;
use crate::items::ItemInput;
use banto_storage::Db;

// A `static`: `SessionPermissions::none()` is not a `const fn`.
static NO_PERMISSIONS: std::sync::LazyLock<SessionPermissions> =
    std::sync::LazyLock::new(SessionPermissions::none);

fn caller(username: &'static str, role: Role, uid: Option<&'static str>) -> CommentCaller<'static> {
    CommentCaller {
        username,
        name: username,
        role,
        permissions: &NO_PERMISSIONS,
        uid,
        public_viewer: false,
    }
}

struct Bench {
    comments: CommentsService,
    parents: CommentParents,
}

/// Items 1 and 2 exist; deletes go to the trash.
async fn bench() -> Bench {
    let db = crate::db::migrate_memory().await.unwrap();
    bench_over(db).await
}

async fn bench_over(db: Db) -> Bench {
    let (events, _rx) = tokio::sync::broadcast::channel(1);
    let parents = CommentParents::new(
        ItemsService::new(db.clone()).with_trash(),
        AppResources::new(&db, &events),
    );
    for name in ["one", "two"] {
        parents
            .items
            .create(ItemInput {
                name: name.to_string(),
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .unwrap();
    }
    Bench {
        comments: CommentsService::new(db),
        parents,
    }
}

impl Bench {
    async fn write(&self, by: &CommentCaller<'_>, item: &str, body: &str) -> CommentView {
        create_comment(&self.comments, &self.parents, by, "items", item, body)
            .await
            .expect("a comment")
            .comment
    }

    async fn list(
        &self,
        by: &CommentCaller<'_>,
        item: &str,
    ) -> Result<CommentPageView, BantoError> {
        list_comments(&self.comments, &self.parents, by, "items", item, None).await
    }

    async fn edit(
        &self,
        by: &CommentCaller<'_>,
        id: i64,
        version: i64,
    ) -> Result<CommentWritten, CommentRefusal> {
        let done = update_comment(&self.comments, &self.parents, by, id, version, "edited").await;
        self.answered(by, done).await
    }

    async fn remove(
        &self,
        by: &CommentCaller<'_>,
        id: i64,
        version: i64,
    ) -> Result<Value, CommentRefusal> {
        let done = delete_comment(&self.comments, &self.parents, by, id, version).await;
        self.answered(by, done).await
    }

    /// What a path does with a conflict, for a session that is still `by`.
    async fn answered<T>(
        &self,
        by: &CommentCaller<'_>,
        done: Result<T, CommentRefusal>,
    ) -> Result<T, CommentRefusal> {
        match done {
            Err(CommentRefusal {
                conflict: Some(conflict),
                error,
                denied,
            }) => {
                assert!(
                    matches!(error, BantoError::Conflict { current: None, .. }),
                    "no text before the session is authorized anew"
                );
                assert!(denied.is_none());
                Err(answer_conflict(&self.comments, &self.parents, by, conflict).await)
            }
            done => done,
        }
    }

    async fn stored(&self) -> i64 {
        let mut total = 0;
        for item in ["1", "2"] {
            total += self
                .comments
                .list_for_record("items", item, None)
                .await
                .unwrap()
                .rows
                .len() as i64;
        }
        total
    }
}

fn is_missing_comment(err: &BantoError, id: i64) -> bool {
    matches!(err, BantoError::NotFound { resource, id: found }
        if resource == "comments" && *found == id.to_string())
}

fn is_missing_parent(err: &BantoError, item: &str) -> bool {
    matches!(err, BantoError::NotFound { resource, id } if resource == "items" && id == item)
}

fn denied_reason(refusal: &CommentRefusal) -> Option<&str> {
    refusal.denied.as_ref()?.get("reason")?.as_str()
}

/// Comments are stripped, then every run of whitespace is one space.
fn statements(sql: &str) -> String {
    sql.lines()
        .map(|line| line.split("--").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The ```` ```sql ```` blocks of the crate doc, in order (SQLite, PostgreSQL).
fn contract_blocks() -> Vec<String> {
    let doc = include_str!("../../../../../crates/banto-comments/src/lib.rs");
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in doc.lines() {
        let Some(text) = line.strip_prefix("//!") else {
            break;
        };
        let text = text.trim();
        match (&mut current, text) {
            (None, "```sql") => current = Some(String::new()),
            (Some(_), "```") => blocks.push(current.take().unwrap()),
            (Some(block), text) => {
                block.push_str(text);
                block.push('\n');
            }
            (None, _) => {}
        }
    }
    blocks
}

/// The table `banto_comments` documents as its contract is the one the four
/// migrations create - statement for statement.
#[test]
fn the_migrations_are_the_crates_table_contract() {
    let blocks = contract_blocks();
    assert_eq!(
        blocks.len(),
        2,
        "the crate doc states SQLite and PostgreSQL"
    );
    let (sqlite, postgres) = (statements(&blocks[0]), statements(&blocks[1]));
    assert!(sqlite.contains("AUTOINCREMENT") && postgres.contains("IDENTITY"));
    for (file, migration, contract) in [
        (
            "migrations-sqlite/0027",
            include_str!("../../migrations-sqlite/0027_record_comments.sql"),
            &sqlite,
        ),
        (
            "migrations-joiner-sqlite/0012",
            include_str!("../../migrations-joiner-sqlite/0012_record_comments.sql"),
            &sqlite,
        ),
        (
            "migrations-postgres/0027",
            include_str!("../../migrations-postgres/0027_record_comments.sql"),
            &postgres,
        ),
        (
            "migrations-joiner-postgres/0012",
            include_str!("../../migrations-joiner-postgres/0012_record_comments.sql"),
            &postgres,
        ),
    ] {
        assert_eq!(&statements(migration), contract, "{file}");
    }
}

/// A database that stopped one migration earlier gets the table on the next
/// start, next to the rows it already had.
#[tokio::test]
async fn the_table_arrives_on_a_database_of_the_previous_version() {
    let db = Db::connect_sqlite_memory().await.unwrap();
    let pool = db.as_sqlite().unwrap();
    let mut before = sqlx::migrate!("./migrations-sqlite");
    before.migrations = before
        .migrations
        .iter()
        .filter(|m| m.version < 27)
        .cloned()
        .collect::<Vec<_>>()
        .into();
    before.run(pool).await.expect("the previous version");
    sqlx::query("INSERT INTO items (name, price, stock, updated_at) VALUES ('kept', 1, 1, 'x')")
        .execute(pool)
        .await
        .unwrap();
    let missing = CommentsService::new(db.clone())
        .list_for_record("items", "1", None)
        .await;
    assert!(missing.is_err(), "no table before the migration");

    sqlx::migrate!("./migrations-sqlite")
        .run(pool)
        .await
        .expect("the new migration on an existing database");

    let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(kept, 1);
    let (events, _rx) = tokio::sync::broadcast::channel(1);
    let bench = Bench {
        comments: CommentsService::new(db.clone()),
        parents: CommentParents::new(
            ItemsService::new(db.clone()),
            AppResources::new(&db, &events),
        ),
    };
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    bench.write(&alice, "1", "after the upgrade").await;
    assert_eq!(bench.list(&alice, "1").await.unwrap().rows.len(), 1);
}

/// Which parents a comment may name: a supported resource, a canonical id,
/// an existing row. The list and the write answer alike, and nothing is
/// stored.
#[tokio::test]
async fn the_parent_is_checked_before_anything_else() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));

    for (resource, id) in [
        ("users", "1"),
        ("items", "01"),
        ("items", "x"),
        ("items", " 1"),
    ] {
        let listed = list_comments(&bench.comments, &bench.parents, &alice, resource, id, None)
            .await
            .unwrap_err();
        assert!(
            matches!(listed, BantoError::BadRequest(_)),
            "{resource}/{id}"
        );
        let written = create_comment(&bench.comments, &bench.parents, &alice, resource, id, "x")
            .await
            .unwrap_err();
        assert!(
            matches!(written.error, BantoError::BadRequest(_)) && written.denied.is_none(),
            "{resource}/{id}"
        );
    }

    let listed = bench.list(&alice, "999").await.unwrap_err();
    assert!(is_missing_parent(&listed, "999"), "{listed}");
    let written = create_comment(&bench.comments, &bench.parents, &alice, "items", "999", "x")
        .await
        .unwrap_err();
    assert!(is_missing_parent(&written.error, "999") && written.denied.is_none());
    assert_eq!(bench.stored().await, 0);
}

/// A parent in the trash answers like one that never existed, for every
/// operation; restoring it brings the comments back untouched.
#[tokio::test]
async fn a_parent_in_the_trash_hides_its_comments() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    let admin = caller("root", Role::Admin, Some("uid-root"));
    let note = bench.write(&alice, "1", "before the delete").await.comment;

    let deleted = bench
        .parents
        .items
        .delete_as(1, None, Some("alice"))
        .await
        .unwrap();
    let trash_id = deleted.trash_id.expect("the item went to the trash");

    let listed = bench.list(&alice, "1").await.unwrap_err();
    assert!(is_missing_parent(&listed, "1"), "{listed}");
    let written = create_comment(&bench.comments, &bench.parents, &alice, "items", "1", "x")
        .await
        .unwrap_err();
    assert!(is_missing_parent(&written.error, "1") && written.denied.is_none());
    // By id: the writer, and an admin, get what an unused id gets - with a
    // stale version too, so no `current` tells that the comment is there.
    for by in [&alice, &admin] {
        for version in [note.version, note.version + 5] {
            let edited = bench.edit(by, note.id, version).await.unwrap_err();
            assert!(is_missing_comment(&edited.error, note.id) && edited.denied.is_none());
            let removed = bench.remove(by, note.id, version).await.unwrap_err();
            assert!(is_missing_comment(&removed.error, note.id) && removed.denied.is_none());
        }
    }
    let unused = bench.edit(&alice, 4242, 1).await.unwrap_err();
    assert!(is_missing_comment(&unused.error, 4242) && unused.denied.is_none());

    bench.parents.items.restore(&[trash_id]).await.unwrap();
    let back = bench.list(&alice, "1").await.unwrap();
    assert_eq!(back.rows.len(), 1);
    assert_eq!(back.rows[0].comment, note);
}

fn refuse_reading_item_1(
    access: CommentAccess,
    _: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> bool {
    access == CommentAccess::Read && resource == "items" && resource_id == "1"
}

fn refuse_writing_item_1(
    access: CommentAccess,
    _: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> bool {
    access == CommentAccess::Write && resource == "items" && resource_id == "1"
}

/// A parent the read hook hides: the same answers as a parent that does not
/// exist, and a comment id of it tells nothing - not even to its writer at a
/// stale version.
#[tokio::test]
async fn a_hidden_parent_answers_like_a_missing_one() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    let hidden = bench.write(&alice, "1", "on the hidden item").await.comment;
    let open = bench.write(&alice, "2", "on the open item").await.comment;

    with_comment_refusal_for_tests(refuse_reading_item_1, async {
        let listed = bench.list(&alice, "1").await.unwrap_err();
        assert!(is_missing_parent(&listed, "1"), "{listed}");
        let written = create_comment(&bench.comments, &bench.parents, &alice, "items", "1", "x")
            .await
            .unwrap_err();
        assert!(is_missing_parent(&written.error, "1"));
        assert_eq!(denied_reason(&written), Some("parent"));

        for version in [hidden.version, hidden.version + 1] {
            let edited = bench.edit(&alice, hidden.id, version).await.unwrap_err();
            assert!(
                is_missing_comment(&edited.error, hidden.id),
                "{}",
                edited.error
            );
            assert_eq!(denied_reason(&edited), Some("parent"));
            // Only the id the caller sent: not the parent.
            assert_eq!(
                edited.denied,
                Some(json!({ "commentId": hidden.id.to_string(), "reason": "parent" }))
            );
            let removed = bench.remove(&alice, hidden.id, version).await.unwrap_err();
            assert!(is_missing_comment(&removed.error, hidden.id));
        }

        // The other parent is not affected.
        assert_eq!(bench.list(&alice, "2").await.unwrap().rows.len(), 1);
        bench.edit(&alice, open.id, open.version).await.unwrap();
    })
    .await;
    assert_eq!(bench.stored().await, 2, "nothing was removed or added");
}

/// A parent the caller reads but may not write to: the comments are listed
/// without `canEdit` / `canDelete`, and every write is refused.
#[tokio::test]
async fn a_read_only_parent_lists_without_rights_and_refuses_writes() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    let admin = caller("root", Role::Admin, Some("uid-root"));
    let own = bench.write(&alice, "1", "mine").await;
    assert!(own.can_edit && own.can_delete);

    with_comment_refusal_for_tests(refuse_writing_item_1, async {
        for by in [&alice, &admin] {
            let page = bench.list(by, "1").await.unwrap();
            assert_eq!(page.rows.len(), 1);
            assert!(!page.rows[0].can_edit && !page.rows[0].can_delete);
        }
        let written = create_comment(&bench.comments, &bench.parents, &alice, "items", "1", "x")
            .await
            .unwrap_err();
        assert!(is_missing_parent(&written.error, "1"));
        assert_eq!(denied_reason(&written), Some("parent"));
        for version in [own.comment.version, own.comment.version + 1] {
            let edited = bench
                .edit(&alice, own.comment.id, version)
                .await
                .unwrap_err();
            assert!(is_missing_comment(&edited.error, own.comment.id));
            assert_eq!(denied_reason(&edited), Some("parent"));
            let removed = bench
                .remove(&admin, own.comment.id, version)
                .await
                .unwrap_err();
            assert!(is_missing_comment(&removed.error, own.comment.id));
            assert_eq!(denied_reason(&removed), Some("parent"));
        }
    })
    .await;
    assert_eq!(bench.stored().await, 1);
}

/// A viewer-public session reads no comment of any parent, and the answer
/// carries nothing of them. A signed-in viewer reads, without rights.
#[tokio::test]
async fn a_public_viewer_reads_nothing_and_a_viewer_reads_without_rights() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    bench.write(&alice, "1", "not for the public").await;

    let public = CommentCaller {
        public_viewer: true,
        ..caller("public", Role::Viewer, None)
    };
    let refused = bench.list(&public, "1").await.unwrap_err();
    assert!(is_missing_parent(&refused, "1"), "{refused}");
    let shown = format!("{refused} {refused:?}");
    assert!(!shown.contains("not for the public") && !shown.contains("alice"));
    // The same answer as for an item without comments and for no item.
    assert!(is_missing_parent(
        &bench.list(&public, "2").await.unwrap_err(),
        "2"
    ));
    assert!(is_missing_parent(
        &bench.list(&public, "9").await.unwrap_err(),
        "9"
    ));

    // Not decided by the name: an account called `public` reads.
    let named_public = caller("public", Role::Viewer, Some("uid-public"));
    let page = bench.list(&named_public, "1").await.unwrap();
    assert_eq!(page.rows.len(), 1);
    assert!(!page.rows[0].can_edit && !page.rows[0].can_delete);
}

/// Who may edit and delete: the writer by the account's id, never by the
/// name; an admin deletes and does not edit; a session without an id is
/// nobody's writer.
#[tokio::test]
async fn only_the_writer_edits_and_the_writer_or_an_admin_deletes() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    let bob = caller("bob", Role::Editor, Some("uid-bob"));
    let admin = caller("root", Role::Admin, Some("uid-root"));
    // The name `alice` given to a new account after the first was deleted.
    let second_alice = caller("alice", Role::Editor, Some("uid-alice-2"));
    // The same account after it was renamed.
    let renamed = caller("alicia", Role::Editor, Some("uid-alice"));

    let note = bench.write(&alice, "1", "first").await.comment;
    assert_eq!(note.author_uid.as_deref(), Some("uid-alice"));

    for other in [&bob, &second_alice, &admin] {
        let refused = bench.edit(other, note.id, note.version).await.unwrap_err();
        assert!(
            matches!(refused.error, BantoError::Forbidden),
            "{}",
            other.username
        );
        assert_eq!(
            refused.denied,
            Some(json!({ "commentId": note.id.to_string(), "reason": "author" }))
        );
    }
    for other in [&bob, &second_alice] {
        let refused = bench
            .remove(other, note.id, note.version)
            .await
            .unwrap_err();
        assert!(matches!(refused.error, BantoError::Forbidden));
        assert_eq!(denied_reason(&refused), Some("author"));
    }
    // What each of them is told in the list.
    let rights = |page: CommentPageView| (page.rows[0].can_edit, page.rows[0].can_delete);
    assert_eq!(rights(bench.list(&alice, "1").await.unwrap()), (true, true));
    assert_eq!(
        rights(bench.list(&renamed, "1").await.unwrap()),
        (true, true)
    );
    assert_eq!(rights(bench.list(&bob, "1").await.unwrap()), (false, false));
    assert_eq!(
        rights(bench.list(&second_alice, "1").await.unwrap()),
        (false, false)
    );
    assert_eq!(
        rights(bench.list(&admin, "1").await.unwrap()),
        (false, true)
    );

    let edited = bench.edit(&renamed, note.id, note.version).await.unwrap();
    assert_eq!(edited.comment.comment.body, "edited");
    // The names stay as they were when it was written.
    assert_eq!(edited.comment.comment.author_username, "alice");
    assert_eq!(
        edited.detail,
        json!({ "parentResource": "items", "parentId": "1", "chars": 6 })
    );

    let detail = bench
        .remove(&admin, note.id, edited.comment.comment.version)
        .await
        .unwrap();
    assert_eq!(detail["parentId"], "1");
    assert_eq!(bench.stored().await, 0);
}

/// Sessions without an account id write, but are the writer of nothing - not
/// of their own comment, and not of another id-less session's with the same
/// name. An empty id is no id.
#[tokio::test]
async fn a_session_without_an_account_id_is_nobodys_writer() {
    let bench = bench().await;
    let device = caller("panel", Role::Editor, None);
    let local_admin = caller("local", Role::Admin, None);
    let empty = caller("ghost", Role::Editor, Some(""));

    let by_device = bench.write(&device, "1", "from the panel").await;
    assert_eq!(by_device.comment.author_uid, None);
    assert!(!by_device.can_edit && !by_device.can_delete);
    let by_empty = bench.write(&empty, "1", "from an empty id").await;
    assert_eq!(
        by_empty.comment.author_uid, None,
        "an empty id is not stored"
    );
    let by_admin = bench
        .write(&local_admin, "1", "from the no-login admin")
        .await;
    assert!(!by_admin.can_edit, "not the writer of its own comment");
    assert!(by_admin.can_delete, "an admin deletes");

    for (by, id, version) in [
        (&device, by_device.comment.id, by_device.comment.version),
        (&empty, by_empty.comment.id, by_empty.comment.version),
        (&empty, by_device.comment.id, by_device.comment.version),
        (&local_admin, by_admin.comment.id, by_admin.comment.version),
    ] {
        let refused = bench.edit(by, id, version).await.unwrap_err();
        assert!(
            matches!(refused.error, BantoError::Forbidden),
            "{}",
            by.username
        );
    }
    let refused = bench
        .remove(&device, by_device.comment.id, by_device.comment.version)
        .await
        .unwrap_err();
    assert!(matches!(refused.error, BantoError::Forbidden));

    // A row whose stored id is empty matches no caller either.
    sqlx::query("UPDATE record_comments SET author_uid = '' WHERE id = ?")
        .bind(by_empty.comment.id)
        .execute(bench.parents.resources.db().as_sqlite().unwrap())
        .await
        .unwrap();
    let refused = bench
        .edit(&empty, by_empty.comment.id, by_empty.comment.version)
        .await
        .unwrap_err();
    assert!(matches!(refused.error, BantoError::Forbidden));

    bench
        .remove(
            &local_admin,
            by_device.comment.id,
            by_device.comment.version,
        )
        .await
        .unwrap();
    assert_eq!(bench.stored().await, 2);
}

/// A `409` carries the comment as it is now - to a caller who passed every
/// check, in the shape of a list row. A caller who did not pass gets its
/// refusal, with nothing of the text, whatever version it sent.
#[tokio::test]
async fn the_current_of_a_conflict_goes_only_to_a_caller_who_may_write() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    let bob = caller("bob", Role::Editor, Some("uid-bob"));
    let admin = caller("root", Role::Admin, Some("uid-root"));
    let note = bench.write(&alice, "1", "the secret text").await.comment;
    let stale = note.version + 7;

    let current_of = |refusal: CommentRefusal| match refusal.error {
        BantoError::Conflict { current, .. } => {
            assert!(refusal.denied.is_none(), "a conflict is not a denial");
            current.expect("the comment as it is now")
        }
        other => panic!("expected a conflict, got {other}"),
    };
    let to_writer = current_of(bench.edit(&alice, note.id, stale).await.unwrap_err());
    assert_eq!(to_writer["body"], "the secret text");
    assert_eq!(to_writer["version"], note.version);
    assert_eq!(
        (&to_writer["canEdit"], &to_writer["canDelete"]),
        (&json!(true), &json!(true))
    );
    let to_admin = current_of(bench.remove(&admin, note.id, stale).await.unwrap_err());
    assert_eq!(
        (&to_admin["canEdit"], &to_admin["canDelete"]),
        (&json!(false), &json!(true))
    );
    for current in [&to_writer, &to_admin] {
        let text = current.to_string();
        assert!(!text.contains("uid"), "{text}");
        // The same keys as a row of the list.
        let row = serde_json::to_value(&bench.list(&alice, "1").await.unwrap().rows[0]).unwrap();
        let keys = |value: &Value| {
            value
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(current), keys(&row));
    }

    for refusal in [
        bench.edit(&bob, note.id, stale).await.unwrap_err(),
        bench.edit(&admin, note.id, stale).await.unwrap_err(),
        bench.remove(&bob, note.id, stale).await.unwrap_err(),
    ] {
        assert!(
            matches!(refusal.error, BantoError::Forbidden),
            "{}",
            refusal.error
        );
        let shown = format!("{:?} {:?}", refusal.error, refusal.denied);
        assert!(!shown.contains("secret"), "{shown}");
    }
    assert_eq!(bench.stored().await, 1);

    // An invalid text is judged after the writer rule, too.
    let refused = update_comment(
        &bench.comments,
        &bench.parents,
        &bob,
        note.id,
        note.version,
        "",
    )
    .await
    .unwrap_err();
    assert!(matches!(refused.error, BantoError::Forbidden));
    let refused = update_comment(
        &bench.comments,
        &bench.parents,
        &alice,
        note.id,
        note.version,
        "",
    )
    .await
    .unwrap_err();
    assert!(matches!(refused.error, BantoError::Validation { .. }));
}

tokio::task_local! {
    static READS_ASKED: std::cell::Cell<u32>;
}

/// Lets the first look at the parent pass and refuses every later one.
fn refuse_after_the_first_look(
    access: CommentAccess,
    _: &CommentCaller<'_>,
    _: &str,
    _: &str,
) -> bool {
    access == CommentAccess::Read
        && READS_ASKED.with(|asked| {
            asked.set(asked.get() + 1);
            asked.get() > 1
        })
}

/// The parent is asked about again before a `409` is answered: a caller who
/// lost it since the first check gets "no such comment", not the text.
#[tokio::test]
async fn a_conflict_after_the_parent_was_lost_carries_no_text() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    let note = bench.write(&alice, "1", "the secret text").await.comment;
    let stale = note.version + 7;
    for removing in [false, true] {
        let refusal = READS_ASKED
            .scope(
                std::cell::Cell::new(0),
                with_comment_refusal_for_tests(refuse_after_the_first_look, async {
                    let refusal = if removing {
                        bench.remove(&alice, note.id, stale).await.unwrap_err()
                    } else {
                        bench.edit(&alice, note.id, stale).await.unwrap_err()
                    };
                    assert_eq!(READS_ASKED.with(std::cell::Cell::get), 2);
                    refusal
                }),
            )
            .await;
        assert!(is_missing_comment(&refusal.error, note.id));
        assert_eq!(denied_reason(&refusal), Some("parent"));
        assert!(!format!("{refusal:?}").contains("secret"));
    }
    assert_eq!(bench.stored().await, 1);
}

/// A conflict is answered to the session that asked, not to one signed in
/// meanwhile, and by what that session may do now.
#[tokio::test]
async fn a_conflict_is_judged_by_the_session_as_of_then() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    let note = bench.write(&alice, "1", "the secret text").await.comment;
    let answer_to = async |now: CommentCaller<'_>| {
        let refusal = update_comment(
            &bench.comments,
            &bench.parents,
            &alice,
            note.id,
            note.version + 7,
            "edited",
        )
        .await
        .unwrap_err();
        let conflict = refusal.conflict.expect("a conflict to answer");
        answer_conflict(&bench.comments, &bench.parents, &now, conflict).await
    };
    for other in [
        caller("root", Role::Admin, Some("uid-root")),
        caller("alice", Role::Editor, Some("uid-alice-2")),
        caller("alice", Role::Editor, None),
    ] {
        let refusal = answer_to(other).await;
        assert!(matches!(refusal.error, BantoError::Unauthorized));
    }
    let demoted = answer_to(caller("alice", Role::Viewer, Some("uid-alice"))).await;
    assert!(is_missing_comment(&demoted.error, note.id));
    // The same account under a new name is the same person.
    let renamed = answer_to(caller("alice.k", Role::Editor, Some("uid-alice"))).await;
    assert!(matches!(
        renamed.error,
        BantoError::Conflict {
            current: Some(_),
            ..
        }
    ));
}

/// The parent goes to the trash while the comment is being stored: the
/// comment is taken back and the answer is the one of a missing parent.
#[tokio::test]
async fn a_comment_stored_while_its_parent_is_deleted_is_taken_back() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    let items = bench.parents.items.clone();
    let interrupt: CommentInterrupt = std::sync::Arc::new(move |stored: Comment| {
        let items = items.clone();
        Box::pin(async move {
            assert_eq!(stored.resource_id, "1");
            items.delete_as(1, None, Some("bob")).await.unwrap();
        })
    });
    let refused = with_comment_interrupt_for_tests(
        interrupt,
        create_comment(
            &bench.comments,
            &bench.parents,
            &alice,
            "items",
            "1",
            "too late",
        ),
    )
    .await
    .unwrap_err();
    assert!(is_missing_parent(&refused.error, "1"), "{}", refused.error);
    assert!(refused.denied.is_none());
    assert_eq!(bench.stored().await, 0, "the comment was taken back");
}

/// The rows a page returns and the `before` cursor pass through the guard.
#[tokio::test]
async fn the_list_pages_by_the_id_cursor() {
    let bench = bench().await;
    let alice = caller("alice", Role::Editor, Some("uid-alice"));
    for n in 0..(banto_comments::COMMENTS_PAGE_SIZE + 2) {
        bench.write(&alice, "1", &format!("note {n}")).await;
    }
    let first = bench.list(&alice, "1").await.unwrap();
    assert_eq!(first.rows.len(), banto_comments::COMMENTS_PAGE_SIZE);
    assert!(first.has_more);
    let last = first.rows.last().unwrap().comment.id;
    let rest = list_comments(
        &bench.comments,
        &bench.parents,
        &alice,
        "items",
        "1",
        Some(last),
    )
    .await
    .unwrap();
    assert_eq!(rest.rows.len(), 2);
    assert!(!rest.has_more);
    let wire = serde_json::to_value(&rest).unwrap();
    assert!(wire.get("hasMore").is_some() && wire["rows"][0].get("canEdit").is_some());
    assert!(!wire.to_string().contains("uid"));
}
