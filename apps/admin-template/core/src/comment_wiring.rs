//! Record comments (Issue #1365, docs/design/record-comments-design.md §4.2)
//! as both paths use them: the REST handlers (`crate::rest`) and the Tauri
//! commands (`src-tauri`) call the functions at the bottom of this file
//! and nothing of `banto_comments::CommentsService` directly
//! (`pnpm verify:architecture`, rule `comment-guard`), so who may read, write,
//! edit and delete a comment is decided once (conventions §1). The role floor
//! and the audit / event calls stay on each path.
//!
//! # Adding a comment target
//!
//! A comment belongs to a parent record (`resource` + `resource_id`). The
//! three functions a derived app rewrites are next to each other below:
//!
//! - [`COMMENT_PARENTS`] and [`validate_comment_parent`] - which parents a
//!   comment may hang on, and the table each is in.
//! - [`authorize_comment_read`] - who may read a parent's comments.
//! - [`authorize_comment_write`] - who may write, edit or delete them.
//!
//! # The order of the checks
//!
//! 1. the path's role floor (`viewer` to read, `editor` to write);
//! 2. the parent exists and the caller may read it - a parent that is
//!    missing, in the trash or hidden answers the same;
//! 3. the caller may write to the parent;
//! 4. the caller is the writer (edit), or the writer or an `admin` (delete);
//! 5. the comment is still at the version the caller saw.
//!
//! Only a request that passed 1-4 gets the `current` of a `409` - and passes
//! them AGAIN for it, with the session and the permissions as of then
//! ([`answer_conflict`]): the write may have waited for the database while
//! the caller lost the parent, the role or the session.
//!
//! Otherwise a request is judged once, by the session it was authorized
//! with, like the other resources: a permission revoked after that counts
//! from the next request. A page of the list is judged after it was read, so
//! a parent that went to the trash by then shows nothing.
//!
//! # Who "the writer" is
//!
//! The account's never-reused id (`users.account_uid`; in a joining app the
//! assertion's `sub`), taken from the audit actor of the authorized session
//! ([`CommentCaller::uid`]) and never from the request. A session without an
//! account (a grant, the no-login desktop session, the built-in `admin`) has
//! none: it can write, but it is nobody's writer - not even of what it wrote
//! (ADR-0034 and ADR-0042, the addenda of 2027-01-01).
//!
//! # When the parent goes
//!
//! Design §4.4. In the trash the comments stay (a restore shows them again).
//! A parent removed for good takes them along: the purge of a trash row
//! (`trash_wiring`'s sweeps) and a delete that did not go to the trash
//! ([`sweep_items_comments`], from both paths) call
//! [`sweep_record_comments`]. Neither fails the delete. What they leave - and
//! a comment written while its parent was deleted - is a stray:
//! [`sweep_stray_comments`] removes it in the trash's clean-up.

use banto_core::BantoError;
use banto_server::ServerEvent;
use banto_storage::{Db, Dialect};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;

pub use banto_comments::{Comment, CommentsService};
use banto_comments::{CommentAuthor, NewComment};

use crate::items::ItemsService;
use crate::resources::AppResources;
use crate::users::{Role, SessionPermissions};

/// The services the parent checks read. Built in ONE place per path
/// (`rest::comments_api_router`'s callers and `src-tauri`'s
/// `comment_parents`). A resource added by `pnpm banto add resource` is
/// reachable as `parents.resources.<name>`.
#[derive(Clone)]
pub struct CommentParents {
    pub items: ItemsService,
    pub resources: AppResources,
}

impl CommentParents {
    pub fn new(items: ItemsService, resources: AppResources) -> Self {
        Self { items, resources }
    }
}

/// Who is asking, as the path authorized them. Each path builds this in ONE
/// function (`comment_caller` in `rest/comments.rs` and in `src-tauri`), so
/// every handler and command hands over the same session's values
/// (`comment-guard`).
#[derive(Debug, Clone, Copy)]
pub struct CommentCaller<'a> {
    /// The session's name and display name: what a comment keeps as
    /// `authorUsername` / `authorName`.
    pub username: &'a str,
    pub name: &'a str,
    pub role: Role,
    pub permissions: &'a SessionPermissions,
    /// `AuditActor::uid` of the session - the one rule both paths already
    /// share (`AuditActor::attribute`). `None` for every session without an
    /// account.
    pub uid: Option<&'a str>,
    /// A viewer-public session (no login, no name). Decided by the session's
    /// kind, never by its id or name (conventions §10).
    pub public_viewer: bool,
}

impl CommentCaller<'_> {
    // An empty id is no id.
    fn own_uid(&self) -> Option<&str> {
        self.uid.filter(|uid| !uid.is_empty())
    }
}

/// The `resource` of the comments themselves: what their routes are audited
/// under and what `ServerEvent::ResourceChanged` names.
pub const RESOURCE: &str = "comments";

/// How a parent's id column compares with `record_comments.resource_id`,
/// which is text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParentId {
    /// An integer key, written as canonical decimal text.
    Integer,
    /// A text key, stored as it is.
    Text,
}

/// One kind of parent: its `resource` and where its rows are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommentParent {
    pub resource: &'static str,
    /// The table and its key column: written into SQL as they are, so never
    /// from input.
    pub table: &'static str,
    pub id_column: &'static str,
    pub id: ParentId,
}

/// THE list of what a comment may hang on. The template: items only.
///
/// [`validate_comment_parent`] refuses every resource that is not here, and
/// [`sweep_stray_comments`] removes the comments of these resources whose
/// parent is gone. Comments of a resource that is NOT here are never removed
/// by it (an app that took a target out keeps its rows until it removes them
/// itself).
pub const COMMENT_PARENTS: &[CommentParent] = &[CommentParent {
    resource: "items",
    table: "items",
    id_column: "id",
    id: ParentId::Integer,
}];

/// A derived app that adds a target adds a line to [`COMMENT_PARENTS`] and
/// its existence check here (a test fails when one is there without the
/// other).
///
/// "Exists" means: has a row in its own table now, so a parent in the trash
/// is `NotFound` here. [`create_comment`] runs this a second time once the
/// comment is stored, so it must answer the same whoever asks and must only
/// read.
pub async fn validate_comment_parent(
    parents: &CommentParents,
    resource: &str,
    resource_id: &str,
) -> Result<(), BantoError> {
    if !COMMENT_PARENTS
        .iter()
        .any(|parent| parent.resource == resource)
    {
        return Err(BantoError::BadRequest(format!(
            "unsupported comment resource: {resource}"
        )));
    }
    match resource {
        "items" => {
            let id = resource_id
                .parse::<i64>()
                .map_err(|_| BantoError::BadRequest("invalid items comment id".to_string()))?;
            if id.to_string() != resource_id {
                return Err(BantoError::BadRequest(
                    "non-canonical items comment id".to_string(),
                ));
            }
            parents.items.get(id).await?;
            Ok(())
        }
        // In `COMMENT_PARENTS` without a check above.
        _ => Err(BantoError::Storage(format!(
            "{MISSING_PARENT_CHECK}: {resource}"
        ))),
    }
}

const MISSING_PARENT_CHECK: &str = "no existence check for the comment resource";

/// HOOK: may `caller` read the comments of the parent `resource` /
/// `resource_id`? Runs after [`validate_comment_parent`]. `Ok(false)`
/// refuses; `Err` is for a failed lookup only.
///
/// The template shows them to every signed-in caller who can see the item,
/// and not to a viewer-public session: a comment is free text under a
/// person's name (design K11). An app that wants them public returns
/// `Ok(true)`; one whose parent has per-record visibility decides it here, by
/// the rule the parent's own read path uses.
pub async fn authorize_comment_read(
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    let _ = (parents, resource, resource_id);
    Ok(!caller.public_viewer)
}

/// HOOK: may `caller` write to the parent `resource` / `resource_id` - add a
/// comment, and edit or delete one where the writer rule allows it? Runs
/// after the path's `editor`+ floor and after [`authorize_comment_read`].
/// Same contract as that hook.
///
/// The template allows it for every parent: any `editor` may edit any item.
pub async fn authorize_comment_write(
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    let _ = (parents, caller, resource, resource_id);
    Ok(true)
}

// --- Not meant to be rewritten per app --------------------------------------

/// The answer for a comment the caller may not reach - what
/// `CommentsService::get` gives for an id that does not exist, so walking the
/// (sequential) ids tells nothing about the parents.
pub fn comment_not_found(id: i64) -> BantoError {
    BantoError::NotFound {
        resource: "comments".to_string(),
        id: id.to_string(),
    }
}

/// The answer for a parent the caller may not reach - what
/// [`validate_comment_parent`] gives for a parent that does not exist.
pub fn comment_parent_not_found(resource: &str, resource_id: &str) -> BantoError {
    BantoError::NotFound {
        resource: resource.to_string(),
        id: resource_id.to_string(),
    }
}

/// A comment as a response carries it: the row (without `author_uid`) and
/// what this caller may do with it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentView {
    #[serde(flatten)]
    pub comment: Comment,
    pub can_edit: bool,
    pub can_delete: bool,
}

/// One page of [`list_comments`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentPageView {
    pub rows: Vec<CommentView>,
    pub has_more: bool,
}

/// A successful write: the comment and the audit `detail` of its entry.
#[derive(Debug)]
pub struct CommentWritten {
    pub comment: CommentView,
    pub detail: Value,
}

/// A write that did not happen. `denied` is the `detail` of the `denied`
/// audit entry the path records when a rule refused the caller; `None` when
/// nothing was refused (not found, a conflict, invalid input, a failure).
///
/// `conflict` is set when `error` is a `Conflict`, which then carries no
/// `current`: the path authorizes the session anew and hands both to
/// [`answer_conflict`]. A path that did not would answer without the text.
#[derive(Debug)]
pub struct CommentRefusal {
    pub error: BantoError,
    pub denied: Option<Value>,
    pub conflict: Option<Box<CommentConflict>>,
}

/// The write [`answer_conflict`] judges again, and who asked for it.
#[derive(Debug)]
pub struct CommentConflict {
    id: i64,
    need: Need,
    message: String,
    uid: Option<String>,
    username: String,
}

impl From<BantoError> for CommentRefusal {
    fn from(error: BantoError) -> Self {
        Self {
            error,
            denied: None,
            conflict: None,
        }
    }
}

/// Audit `detail` of a comment's `create` / `update` / `delete` entry: the
/// parent (the reserved keys of conventions §1) and the length. Never the
/// text.
pub fn comment_audit_detail(comment: &Comment) -> Value {
    json!({
        "parentResource": comment.resource,
        "parentId": comment.resource_id,
        "chars": comment.body.chars().count(),
    })
}

// The keys are deliberately not `parentResource` / `parentId`: a refusal is
// not part of the history of a record the caller may not write to.
fn create_denied_detail(resource: &str, resource_id: &str) -> Value {
    json!({ "resource": resource, "resourceId": resource_id, "reason": "parent" })
}

// Only the id the caller sent.
fn comment_denied_detail(id: i64, reason: &str) -> Value {
    json!({ "commentId": id.to_string(), "reason": reason })
}

/// Which hook is about to be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentAccess {
    Read,
    Write,
}

/// A refusal injected by a test:
/// `(access, caller, resource, resource_id) -> refuse?`.
pub type CommentTestRefusal = fn(CommentAccess, &CommentCaller<'_>, &str, &str) -> bool;

tokio::task_local! {
    static TEST_REFUSAL: CommentTestRefusal;
}

/// TESTS ONLY: runs `future` with `refuse` consulted before the hooks, so the
/// template's tests can see both paths refuse although its hooks allow. It
/// can only add refusals, and only for the future it wraps.
pub async fn with_comment_refusal_for_tests<F: std::future::Future>(
    refuse: CommentTestRefusal,
    future: F,
) -> F::Output {
    TEST_REFUSAL.scope(refuse, future).await
}

/// What [`with_comment_interrupt_for_tests`] runs: given the comment.
pub type CommentInterrupt = std::sync::Arc<
    dyn Fn(Comment) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
        + Send
        + Sync,
>;

tokio::task_local! {
    static TEST_INTERRUPT: CommentInterrupt;
}

/// TESTS ONLY: runs `future` with `interrupt` called inside a write, at the
/// moment something else may happen: in [`create_comment`] after the comment
/// is stored and before the parent is looked at again; in [`update_comment`]
/// and [`delete_comment`] after the checks and before the write.
pub async fn with_comment_interrupt_for_tests<F: std::future::Future>(
    interrupt: CommentInterrupt,
    future: F,
) -> F::Output {
    TEST_INTERRUPT.scope(interrupt, future).await
}

async fn interrupt_for_tests(comment: &Comment) {
    if let Ok(interrupt) = TEST_INTERRUPT.try_with(|interrupt| interrupt.clone()) {
        interrupt(comment.clone()).await;
    }
}

async fn access_allowed(
    access: CommentAccess,
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    let refused_by_test = TEST_REFUSAL
        .try_with(|refuse| refuse(access, caller, resource, resource_id))
        .unwrap_or(false);
    if refused_by_test {
        return Ok(false);
    }
    match access {
        CommentAccess::Read => authorize_comment_read(parents, caller, resource, resource_id).await,
        CommentAccess::Write => {
            authorize_comment_write(parents, caller, resource, resource_id).await
        }
    }
}

/// What `caller` may do with `comment`, given whether they may write to its
/// parent. The one place the writer rule is written: the responses'
/// `canEdit` / `canDelete` and the two writes both read it.
///
/// An `admin` deletes anybody's comment and edits only their own.
fn view_for(caller: &CommentCaller<'_>, parent_writable: bool, comment: Comment) -> CommentView {
    let own = comment.is_author(caller.own_uid());
    CommentView {
        can_edit: parent_writable && own,
        can_delete: parent_writable && (own || caller.role == Role::Admin),
        comment,
    }
}

/// Whether `caller` may write to the parent: the floor again (the list runs
/// under `viewer`), then the hook.
async fn parent_writable(
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    if !caller.role.at_least(Role::Editor) {
        return Ok(false);
    }
    access_allowed(CommentAccess::Write, parents, caller, resource, resource_id).await
}

/// One page of a parent's comments, newest first. A parent that does not
/// exist, is in the trash, or that `caller` may not read (every parent, for a
/// viewer-public session) answers [`comment_parent_not_found`] - no rows, no
/// count, no names. The page is read first and judged after: a parent that
/// went away in between discards it.
pub async fn list_comments(
    comments: &CommentsService,
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
    before: Option<i64>,
) -> Result<CommentPageView, BantoError> {
    let page = comments
        .list_for_record(resource, resource_id, before)
        .await?;
    validate_comment_parent(parents, resource, resource_id).await?;
    if !access_allowed(CommentAccess::Read, parents, caller, resource, resource_id).await? {
        return Err(comment_parent_not_found(resource, resource_id));
    }
    let writable = parent_writable(parents, caller, resource, resource_id).await?;
    Ok(CommentPageView {
        rows: page
            .rows
            .into_iter()
            .map(|comment| view_for(caller, writable, comment))
            .collect(),
        has_more: page.has_more,
    })
}

/// Adds a comment to a parent, under the path's `editor`+ floor.
///
/// Once the comment is stored the parent is **looked at again**
/// ([`validate_comment_parent`]), like an attachment's upload: the parent may
/// be deleted meanwhile, by this process or another. Gone: the comment is
/// taken back and the answer is [`comment_parent_not_found`] (no audit entry,
/// no event). If it cannot be taken back, the clean-up is told
/// ([`CommentLeftovers`]). The second look itself fails: the comment is kept
/// and returned.
pub async fn create_comment(
    comments: &CommentsService,
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
    body: &str,
) -> Result<CommentWritten, CommentRefusal> {
    validate_comment_parent(parents, resource, resource_id).await?;
    if !access_allowed(CommentAccess::Read, parents, caller, resource, resource_id).await?
        || !parent_writable(parents, caller, resource, resource_id).await?
    {
        return Err(CommentRefusal {
            error: comment_parent_not_found(resource, resource_id),
            denied: Some(create_denied_detail(resource, resource_id)),
            conflict: None,
        });
    }
    // Until the parent is seen again, a comment that is stored may be a stray:
    // the request may be dropped, and the comment may not go away.
    let leftover = CommentLeftovers::possible(&parents.items);
    let created = match comments
        .create(NewComment {
            resource: resource.to_string(),
            resource_id: resource_id.to_string(),
            body: body.to_string(),
            author: CommentAuthor {
                uid: caller.own_uid().map(str::to_string),
                username: caller.username.to_string(),
                name: caller.name.to_string(),
            },
        })
        .await
    {
        Ok(created) => created,
        Err(err) => {
            // Refused, so nothing was stored; a storage error may be one of
            // the commit's answer.
            if !matches!(err, BantoError::Storage(_)) {
                leftover.none();
            }
            return Err(err.into());
        }
    };
    interrupt_for_tests(&created).await;
    match validate_comment_parent(parents, resource, resource_id).await {
        Ok(()) => leftover.none(),
        Err(BantoError::NotFound { .. }) => {
            // Logged by id, with `Display` (never `{:?}`, which prints a
            // conflict's `current`): no text of a comment.
            match comments.delete(created.id, created.version).await {
                Ok(_) => leftover.none(),
                Err(err) => eprintln!(
                    "banto: コメント {} の親（{resource}/{resource_id}）が保存の間に無くなりましたが、コメントを消せませんでした（次の掃除でやり直します）: {err}",
                    created.id
                ),
            }
            return Err(comment_parent_not_found(resource, resource_id).into());
        }
        Err(err) => eprintln!(
            "banto: コメント {} を保存したあと、親（{resource}/{resource_id}）を確かめ直せませんでした。コメントは残します: {err}",
            created.id
        ),
    }
    Ok(CommentWritten {
        detail: comment_audit_detail(&created),
        comment: view_for(caller, true, created),
    })
}

/// What the writer rule asks of the caller of a write to a stored comment.
#[derive(Debug, Clone, Copy)]
enum Need {
    Edit,
    Delete,
}

impl Need {
    fn met_by(self, view: &CommentView) -> bool {
        match self {
            Need::Edit => view.can_edit,
            Need::Delete => view.can_delete,
        }
    }
}

/// Checks 2-4 of the module doc for comment `id`: the comment if `caller`
/// may do `need` to it.
///
/// The parent is the stored one, never one from the request. A parent that
/// is gone or in the trash is "no such comment" without an audit entry (no
/// rule was asked); a hook's refusal is the same answer with a `denied`
/// entry; a caller who reads the comment but is not its writer is
/// `Forbidden`.
async fn writable_comment(
    comments: &CommentsService,
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    id: i64,
    need: Need,
) -> Result<Comment, CommentRefusal> {
    let comment = comments.get(id).await?;
    let (resource, resource_id) = (comment.resource.as_str(), comment.resource_id.as_str());
    match validate_comment_parent(parents, resource, resource_id).await {
        Ok(()) => {}
        Err(BantoError::NotFound { .. } | BantoError::BadRequest(_)) => {
            return Err(comment_not_found(id).into())
        }
        Err(err) => return Err(err.into()),
    }
    if !access_allowed(CommentAccess::Read, parents, caller, resource, resource_id).await?
        || !parent_writable(parents, caller, resource, resource_id).await?
    {
        return Err(CommentRefusal {
            error: comment_not_found(id),
            denied: Some(comment_denied_detail(id, "parent")),
            conflict: None,
        });
    }
    let view = view_for(caller, true, comment);
    if !need.met_by(&view) {
        return Err(CommentRefusal {
            error: BantoError::Forbidden,
            denied: Some(comment_denied_detail(id, "author")),
            conflict: None,
        });
    }
    Ok(view.comment)
}

/// The error of a conditional write whose caller passed [`writable_comment`].
/// The service's own `current` is dropped (see [`answer_conflict`]).
fn write_refusal(
    caller: &CommentCaller<'_>,
    id: i64,
    need: Need,
    err: BantoError,
) -> CommentRefusal {
    let BantoError::Conflict { message, .. } = err else {
        return err.into();
    };
    CommentRefusal {
        error: BantoError::Conflict {
            message: message.clone(),
            current: None,
        },
        denied: None,
        conflict: Some(Box::new(CommentConflict {
            id,
            need,
            message,
            uid: caller.own_uid().map(str::to_string),
            username: caller.username.to_string(),
        })),
    }
}

/// Answers a conflict. `caller` is the same session, authorized **anew** by
/// the path once the write had failed - role floor, permissions and audit
/// actor as of now, not the ones the request began with. The comment is read
/// and judged from the start: passed, the `Conflict` gets its `current` in
/// the shape of a list row (`canEdit` / `canDelete`, no `author_uid`);
/// refused, that refusal. Another person's session (a desktop window signed
/// in anew meanwhile) is `Unauthorized`.
pub async fn answer_conflict(
    comments: &CommentsService,
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    conflict: Box<CommentConflict>,
) -> CommentRefusal {
    // By the account where there is one; a username may have been changed.
    let same_caller = match (conflict.uid.as_deref(), caller.own_uid()) {
        (None, None) => conflict.username == caller.username,
        (before, now) => before == now,
    };
    if !same_caller {
        return BantoError::Unauthorized.into();
    }
    match writable_comment(comments, parents, caller, conflict.id, conflict.need).await {
        Ok(fresh) => BantoError::Conflict {
            message: conflict.message,
            current: serde_json::to_value(view_for(caller, true, fresh)).ok(),
        }
        .into(),
        Err(refusal) => refusal,
    }
}

/// Replaces the text of comment `id` if it is still at `version`, under the
/// path's `editor`+ floor. Only the writer may: not another `editor`, not an
/// `admin`.
pub async fn update_comment(
    comments: &CommentsService,
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    id: i64,
    version: i64,
    body: &str,
) -> Result<CommentWritten, CommentRefusal> {
    let judged = writable_comment(comments, parents, caller, id, Need::Edit).await?;
    interrupt_for_tests(&judged).await;
    match comments.update(id, version, body).await {
        Ok(updated) => Ok(CommentWritten {
            detail: comment_audit_detail(&updated),
            comment: view_for(caller, true, updated),
        }),
        Err(err) => Err(write_refusal(caller, id, Need::Edit, err)),
    }
}

/// Removes comment `id` if it is still at `version`, under the path's
/// `editor`+ floor: the writer, or an `admin`. Returns the audit `detail` of
/// the `delete` entry.
pub async fn delete_comment(
    comments: &CommentsService,
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    id: i64,
    version: i64,
) -> Result<Value, CommentRefusal> {
    let judged = writable_comment(comments, parents, caller, id, Need::Delete).await?;
    interrupt_for_tests(&judged).await;
    match comments.delete(id, version).await {
        Ok(deleted) => Ok(comment_audit_detail(&deleted)),
        Err(err) => Err(write_refusal(caller, id, Need::Delete, err)),
    }
}

/// What [`sweep_record_comments`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CommentSweep {
    pub removed: u64,
    /// A record's comments could not be removed (logged). They are strays
    /// now, or - for a row in the trash - the next clean-up's.
    pub failed: bool,
}

/// Removes every comment of the records `resource` / `resource_ids`, which
/// are gone for good. The one place `CommentsService::delete_for_record` is
/// called from (`comment-guard`). Never an error: the records are gone either
/// way, so a failure is logged (by the record's id; no text, no writer) and
/// reported in the result.
pub async fn sweep_record_comments(
    comments: &CommentsService,
    resource: &str,
    resource_ids: &[String],
) -> CommentSweep {
    let mut sweep = CommentSweep::default();
    for resource_id in resource_ids {
        match comments.delete_for_record(resource, resource_id).await {
            Ok(removed) => sweep.removed += removed,
            Err(err) => {
                eprintln!(
                    "banto: {resource} {resource_id} のコメントを消せませんでした（次の掃除でやり直します）: {err}"
                );
                sweep.failed = true;
            }
        }
    }
    sweep
}

/// Comments that MAY be left without a parent. Dropped before
/// [`CommentLeftovers::none`], it sends the `comments` event: that is how the
/// trash's clean-up (`TrashWiring::run`) learns of strays, and it remembers
/// them until they are gone. So a request that is dropped half-way (the
/// client went away) tells it like one that failed.
///
/// Make it BEFORE the write that may leave them: no `await` may come between
/// that write's commit and this.
#[must_use = "dropped at once, it announces leftovers before the write"]
pub struct CommentLeftovers {
    db: Db,
    events: Option<broadcast::Sender<ServerEvent>>,
    possible: bool,
}

impl CommentLeftovers {
    pub fn possible(items: &ItemsService) -> Self {
        Self::on(items.db(), items.events())
    }

    /// The same for the parent of another resource: its service's database
    /// and event channel.
    pub fn on(db: &Db, events: Option<&broadcast::Sender<ServerEvent>>) -> Self {
        Self {
            db: db.clone(),
            events: events.cloned(),
            possible: true,
        }
    }

    /// There are none: nothing was written, or the parent is there (also: in
    /// the trash).
    pub fn none(mut self) {
        self.possible = false;
    }
}

impl Drop for CommentLeftovers {
    fn drop(&mut self) {
        if !self.possible {
            return;
        }
        if let Some(events) = &self.events {
            let _ = events.send(ServerEvent::ResourceChanged {
                resource: RESOURCE.to_string(),
            });
        }
    }
}

/// [`sweep_parent_comments`] for the items `ids`.
pub async fn sweep_items_comments(
    leftovers: CommentLeftovers,
    ids: &[i64],
    detail: Value,
) -> Value {
    let ids: Vec<String> = ids.iter().map(i64::to_string).collect();
    sweep_parent_comments(leftovers, "items", &ids, detail).await
}

/// The comments of the just-deleted records `resource` / `resource_ids`, for
/// a delete that did NOT go to the trash (a single delete or a bulk delete,
/// on both paths; in the trash the comments stay until the purge). Returns the audit `detail` of
/// the delete with `commentsRemoved` added when it is not 0.
///
/// `leftovers` is made before the delete, so that a request dropped between
/// the two is not forgotten. A delete that is refused drops it too: one
/// `comments` event too many, and no harm.
///
/// Best-effort like the attachments' sweep: the delete has succeeded. The
/// `comments` event is sent once when something was removed and ALSO when the
/// sweep failed ([`CommentLeftovers`]).
pub async fn sweep_parent_comments(
    leftovers: CommentLeftovers,
    resource: &str,
    resource_ids: &[String],
    mut detail: Value,
) -> Value {
    let comments = CommentsService::new(leftovers.db.clone());
    let sweep = sweep_record_comments(&comments, resource, resource_ids).await;
    if sweep.removed > 0 {
        detail["commentsRemoved"] = json!(sweep.removed);
    }
    if sweep.removed == 0 && !sweep.failed {
        leftovers.none();
    }
    detail
}

/// The predicate "this row of `parent.table` is the comment's parent".
fn parent_match(parent: &CommentParent, dialect: Dialect) -> String {
    let key = format!("{}.{}", parent.table, parent.id_column);
    match (parent.id, dialect) {
        (ParentId::Text, _) => format!("{key} = record_comments.resource_id"),
        // The text must be the key's own spelling (`7`, not `07`). SQLite
        // looks the row up by the number first - its cast never fails - so
        // the table is not read through once per comment.
        (ParentId::Integer, Dialect::Sqlite) => format!(
            "{key} = CAST(record_comments.resource_id AS INTEGER) \
             AND CAST({key} AS TEXT) = record_comments.resource_id"
        ),
        // PostgreSQL's cast of a text that is no number is an error.
        (ParentId::Integer, Dialect::Postgres) => {
            format!("CAST({key} AS TEXT) = record_comments.resource_id")
        }
    }
}

/// The ONE statement that removes the strays of `parent`: the comments whose
/// parent is neither in its table nor in the trash. A row of the trash table
/// counts while it is there, marked for purging or not (the purge removes
/// the comments of a marked row itself).
///
/// One statement on purpose: a restore takes the row out of the trash and
/// puts the parent back in one transaction, so a single statement sees the
/// parent in one of the two places, never in neither.
fn stray_comments_sql(parent: &CommentParent, dialect: Dialect) -> String {
    format!(
        "DELETE FROM record_comments \
         WHERE resource = {resource} \
         AND NOT EXISTS (SELECT 1 FROM {table} WHERE {parent_match}) \
         AND NOT EXISTS (SELECT 1 FROM trash \
         WHERE trash.resource = {trash_resource} \
         AND trash.resource_id = record_comments.resource_id)",
        resource = dialect.placeholder(1),
        table = parent.table,
        parent_match = parent_match(parent, dialect),
        trash_resource = dialect.placeholder(2),
    )
}

/// Removes the strays of every resource in [`COMMENT_PARENTS`] and returns
/// how many there were. Safe to repeat and to run twice at once. Runs in the
/// trash's clean-up (`trash_wiring`), so at startup, before the trash is
/// listed, and after the events that clean-up follows.
pub async fn sweep_stray_comments(db: &Db) -> Result<u64, BantoError> {
    let mut removed = 0;
    for parent in COMMENT_PARENTS {
        let sql = stray_comments_sql(parent, db.dialect());
        let done = match db {
            Db::Sqlite(pool) => sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(parent.resource)
                .bind(parent.resource)
                .execute(pool)
                .await
                .map(|done| done.rows_affected()),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(parent.resource)
                .bind(parent.resource)
                .execute(pool)
                .await
                .map(|done| done.rows_affected()),
        };
        removed += done.map_err(|err| BantoError::Storage(err.to_string()))?;
    }
    Ok(removed)
}

#[cfg(test)]
mod cleanup_tests;
#[cfg(test)]
mod tests;
