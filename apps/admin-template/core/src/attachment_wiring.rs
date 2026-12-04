//! Attachment-related wiring shared by the REST handlers (`crate::rest`) and
//! the Tauri commands (`src-tauri`), so both paths decide access by the same
//! rules and produce the same audit `detail` (conventions §1). This builds
//! audit details and applies per-parent access rules, so it lives here in the
//! wiring layer and not in `banto_attachments` (conventions §2); the role
//! check and the `record_write`/`record_ok` calls stay on each path.
//!
//! # Adding an attachment target (docs/recipes/add-attachment-target.md)
//!
//! An attachment belongs to a parent record (`resource` + `resource_id`).
//! The four functions a derived app rewrites are next to each other below:
//!
//! - [`validate_attachment_parent`] - which parents an upload may name.
//! - [`authorize_attachment_upload`] - who may attach a file to a parent.
//! - [`authorize_attachment_read`] - who may list / download / see the
//!   thumbnail of a parent's attachments.
//! - [`authorize_attachment_delete`] - who may delete them.
//!
//! All four receive [`AttachmentParents`], the bundle of the services a
//! parent check reads. Both paths call them only through the guards further
//! down ([`uploadable_attachment_parent`], [`list_attachments`],
//! [`read_attachment_body`], [`read_attachment_thumbnail`],
//! [`deletable_attachment`]), never the `AttachmentsService` reads directly,
//! and never `upload` / `delete` before the guard
//! (`pnpm verify:architecture`, rule `attachment-guard`).

use banto_attachments::{AttachmentMeta, AttachmentsService};
use banto_core::BantoError;
use serde_json::{json, Value};

use crate::items::ItemsService;
use crate::resources::AppResources;
use crate::users::{Role, SessionPermissions};

/// The services the parent checks of this module read: what
/// [`validate_attachment_parent`] and the three `authorize_attachment_*`
/// hooks need to look a parent record up.
///
/// Built in ONE place per path - `rest::api_router` and `src-tauri`'s
/// `attachment_parents` - from handles both already hold, so a check that
/// needs another service does not add a parameter to every `Services` /
/// `AppState` call site. A resource added by `pnpm banto add resource` is
/// already reachable as `parents.resources.<name>`; a service written by hand
/// outside [`AppResources`] gets a field here and one argument in [`Self::new`].
#[derive(Clone)]
pub struct AttachmentParents {
    pub items: ItemsService,
    pub resources: AppResources,
}

impl AttachmentParents {
    pub fn new(items: ItemsService, resources: AppResources) -> Self {
        Self { items, resources }
    }
}

/// Who is asking, as the path authorized them (REST: the session
/// `require_auth` validated; Tauri: the caller `require_role` returned).
/// `username` is the value uploads store as `AttachmentMeta.created_by`.
/// A session issued without an account (a grant such as viewer-public, the
/// no-login desktop session) carries that session's fixed name here.
///
/// `permissions` are the per-user permission keys of that same session, read
/// as part of the same authorization (Issue #1140) - for a parent whose own
/// read / write rule is a permission key rather than the role. The template
/// registers no permission and its hooks do not read them.
///
/// Each path builds this in ONE function (`attachment_caller` in
/// `rest/attachments.rs` and in `src-tauri`), so a field added here reaches
/// every guard call of both paths (`pnpm verify:architecture`, rule
/// `attachment-guard`).
#[derive(Debug, Clone, Copy)]
pub struct AttachmentCaller<'a> {
    pub username: &'a str,
    pub role: Role,
    pub permissions: &'a SessionPermissions,
}

/// The template wires attachments to items only. A derived app that adds an
/// attachment target must extend this allowlist and its existence check -
/// and, when the new parent is not visible to (or editable by) everyone, the
/// three `authorize_*` hooks below.
///
/// This is the existence check only - it does not know who is asking. The
/// paths do not call it directly: [`uploadable_attachment_parent`] runs it
/// and then [`authorize_attachment_upload`], after the route/command's role
/// check and before the file or the audit detail is written, so untrusted
/// target text cannot redirect record history. A parent that does not exist
/// should be `NotFound { resource, id: resource_id }` (what `ItemsService::get`
/// answers), because that is what a refused upload answers too.
pub async fn validate_attachment_parent(
    parents: &AttachmentParents,
    resource: &str,
    resource_id: &str,
) -> Result<(), BantoError> {
    if resource != "items" {
        return Err(BantoError::BadRequest(format!(
            "unsupported attachment resource: {resource}"
        )));
    }
    let id = resource_id
        .parse::<i64>()
        .map_err(|_| BantoError::BadRequest("invalid items attachment id".to_string()))?;
    if id.to_string() != resource_id {
        return Err(BantoError::BadRequest(
            "non-canonical items attachment id".to_string(),
        ));
    }
    parents.items.get(id).await?;
    Ok(())
}

/// HOOK: may `caller` attach a file to the parent `resource` /
/// `resource_id`? Runs after the path's `editor`+ role check and after
/// [`validate_attachment_parent`] (so the parent is a supported, existing
/// one). `Ok(false)` refuses; `Err` is for a failed lookup only.
///
/// The template allows it for every parent: any `editor` may edit any item.
/// A derived app whose parent is editable by some callers only (a draft only
/// its author edits, ...) decides it here, by the same rule the parent's own
/// write path uses - the role floor alone would let any `editor` attach a
/// file to a record they can neither see nor edit.
pub async fn authorize_attachment_upload(
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    let _ = (parents, caller, resource, resource_id);
    Ok(true)
}

/// HOOK: may `caller` read the attachments of the parent `resource` /
/// `resource_id` (list, download, thumbnail)? `Ok(false)` refuses; `Err` is
/// for a failed lookup only (it reaches the client as that error).
///
/// The template allows every signed-in caller: `items` are visible to all
/// roles, so their attachments are too. A derived app whose parent has
/// per-record visibility (a draft only its author sees, ...) decides it here,
/// by the same rule the parent's own read path uses. A parent that is hidden
/// and a parent that does not exist should both be `Ok(false)`: the guards
/// turn a refusal into the answer a missing attachment gets.
pub async fn authorize_attachment_read(
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    let _ = (parents, caller, resource, resource_id);
    Ok(true)
}

/// HOOK: may `caller` delete an attachment of the parent `resource` /
/// `resource_id`? Runs after the path's `editor`+ role check. Same contract
/// as [`authorize_attachment_read`].
///
/// The template allows it for every parent, including the unsupported or
/// deleted parent of legacy metadata (see [`attachment_delete_audit_detail`]:
/// its cleanup stays possible). A derived app that restricts reads per record
/// normally refuses the delete to whoever cannot read (or edit) the parent.
pub async fn authorize_attachment_delete(
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    let _ = (parents, caller, resource, resource_id);
    Ok(true)
}

// --- Guards: the only way the two paths upload, read or delete --------------
//
// Not meant to be rewritten per app: they fix WHERE the hooks run and what a
// refusal looks like, identically on REST and Tauri (conventions §1).

/// The answer for an attachment the caller may not see - the same value
/// `AttachmentsService::get` gives for an id that does not exist, so a
/// refusal does not tell a caller walking the (sequential) ids which of them
/// are in use.
pub fn attachment_not_found(id: i64) -> BantoError {
    BantoError::NotFound {
        resource: "attachments".to_string(),
        id: id.to_string(),
    }
}

/// The answer for an upload to a parent the caller may not attach to - the
/// same value a parent that does not exist gets from
/// [`validate_attachment_parent`], so a refusal does not tell the caller
/// which (sequential) parent ids are in use.
pub fn attachment_parent_not_found(resource: &str, resource_id: &str) -> BantoError {
    BantoError::NotFound {
        resource: resource.to_string(),
        id: resource_id.to_string(),
    }
}

/// Which of the three hooks a guard is about to ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentAccess {
    Upload,
    Read,
    Delete,
}

/// A refusal injected by a test: `(access, resource, resource_id) -> refuse?`.
pub type AttachmentTestRefusal = fn(AttachmentAccess, &str, &str) -> bool;

tokio::task_local! {
    static TEST_REFUSAL: AttachmentTestRefusal;
}

/// TESTS ONLY: runs `future` with `refuse` consulted before the hooks, so the
/// template's tests can see both paths refuse although its hooks allow
/// everything. It can only add refusals (never allow what a hook refuses) and
/// only for the future it wraps; nothing in the app calls it.
pub async fn with_attachment_refusal_for_tests<F: std::future::Future>(
    refuse: AttachmentTestRefusal,
    future: F,
) -> F::Output {
    TEST_REFUSAL.scope(refuse, future).await
}

async fn access_allowed(
    access: AttachmentAccess,
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    let refused_by_test = TEST_REFUSAL
        .try_with(|refuse| refuse(access, resource, resource_id))
        .unwrap_or(false);
    if refused_by_test {
        return Ok(false);
    }
    match access {
        AttachmentAccess::Upload => {
            authorize_attachment_upload(parents, caller, resource, resource_id).await
        }
        AttachmentAccess::Read => {
            authorize_attachment_read(parents, caller, resource, resource_id).await
        }
        AttachmentAccess::Delete => {
            authorize_attachment_delete(parents, caller, resource, resource_id).await
        }
    }
}

/// The guard of an upload: `Ok(true)` when `resource` / `resource_id` is a
/// parent attachments may hang on ([`validate_attachment_parent`]; its `Err`
/// passes through) AND `caller` may attach to it
/// ([`authorize_attachment_upload`]). On `Ok(false)` the path writes nothing,
/// records a `denied` entry with [`attachment_upload_denied_detail`] and
/// answers [`attachment_parent_not_found`] - the same shape as a refused
/// delete ([`deletable_attachment`]).
pub async fn uploadable_attachment_parent(
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    validate_attachment_parent(parents, resource, resource_id).await?;
    access_allowed(
        AttachmentAccess::Upload,
        parents,
        caller,
        resource,
        resource_id,
    )
    .await
}

/// Metadata of attachment `id` if `caller` may read it; otherwise
/// [`attachment_not_found`], like an id that does not exist.
async fn readable_attachment(
    attachments: &AttachmentsService,
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    id: i64,
) -> Result<AttachmentMeta, BantoError> {
    let meta = attachments.get(id).await?;
    let allowed = access_allowed(
        AttachmentAccess::Read,
        parents,
        caller,
        &meta.resource,
        &meta.resource_id,
    )
    .await?;
    if allowed {
        Ok(meta)
    } else {
        Err(attachment_not_found(id))
    }
}

/// Guarded `AttachmentsService::list_for_record`: the attachments of one
/// parent, or an empty list when `caller` may not read that parent - what a
/// parent without attachments (or one that does not exist) answers.
pub async fn list_attachments(
    attachments: &AttachmentsService,
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<Vec<AttachmentMeta>, BantoError> {
    let allowed = access_allowed(
        AttachmentAccess::Read,
        parents,
        caller,
        resource,
        resource_id,
    )
    .await?;
    if !allowed {
        return Ok(Vec::new());
    }
    attachments.list_for_record(resource, resource_id).await
}

/// Guarded `AttachmentsService::read_body`: the parent is looked up from the
/// stored metadata (never from the request) and judged before the file is read.
pub async fn read_attachment_body(
    attachments: &AttachmentsService,
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    id: i64,
) -> Result<(AttachmentMeta, Vec<u8>), BantoError> {
    readable_attachment(attachments, parents, caller, id).await?;
    attachments.read_body(id).await
}

/// Guarded `AttachmentsService::read_thumbnail` (see [`read_attachment_body`]).
pub async fn read_attachment_thumbnail(
    attachments: &AttachmentsService,
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    id: i64,
) -> Result<Vec<u8>, BantoError> {
    readable_attachment(attachments, parents, caller, id).await?;
    attachments.read_thumbnail(id).await
}

/// The guard of a delete: `Ok(Some(meta))` when `caller` may delete
/// attachment `id` (the path then calls `AttachmentsService::delete`),
/// `Ok(None)` when [`authorize_attachment_delete`] refuses. On `None` the
/// path records a `denied` entry with [`attachment_delete_denied_detail`] and
/// answers [`attachment_not_found`]. An id that does not exist is the
/// service's own `NotFound` (nothing was refused, so nothing is recorded).
pub async fn deletable_attachment(
    attachments: &AttachmentsService,
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    id: i64,
) -> Result<Option<AttachmentMeta>, BantoError> {
    let meta = attachments.get(id).await?;
    let allowed = access_allowed(
        AttachmentAccess::Delete,
        parents,
        caller,
        &meta.resource,
        &meta.resource_id,
    )
    .await?;
    Ok(allowed.then_some(meta))
}

/// Audit `detail` of the `denied` entry for a delete the parent rule refused
/// (the same on both paths). Only the id the caller sent: the parent of an
/// attachment they may not see is not copied into the row.
pub fn attachment_delete_denied_detail(id: i64) -> Value {
    json!({ "attachmentId": id.to_string(), "reason": "parent" })
}

/// Audit `detail` of the `denied` entry for an upload the parent rule refused
/// (the same on both paths). The parent is the one the caller named, already
/// checked by [`validate_attachment_parent`] (so it is not free text). The
/// keys are deliberately not `parentResource` / `parentId`: a refusal does
/// not belong to the history of a record the caller may not edit.
pub fn attachment_upload_denied_detail(resource: &str, resource_id: &str) -> Value {
    json!({ "resource": resource, "resourceId": resource_id, "reason": "parent" })
}

/// Audit `detail` of an attachment `create`/`delete` entry.
pub fn attachment_audit_detail(meta: &AttachmentMeta) -> Value {
    json!({
        "fileName": meta.file_name,
        "sizeBytes": meta.size_bytes,
        "parentResource": meta.resource,
        "parentId": meta.resource_id,
    })
}

/// Legacy metadata may point to a deleted or unsupported parent. Allow its
/// cleanup, but do not redirect the delete audit row to an unverified record.
pub async fn attachment_delete_audit_detail(
    parents: &AttachmentParents,
    meta: &AttachmentMeta,
) -> Value {
    match validate_attachment_parent(parents, &meta.resource, &meta.resource_id).await {
        Err(BantoError::NotFound { .. } | BantoError::BadRequest(_)) => {
            json!({ "fileName": meta.file_name, "sizeBytes": meta.size_bytes })
        }
        // A transient DB failure cannot prove the stored relationship is
        // invalid. Preserve it rather than silently losing a valid history row.
        _ => attachment_audit_detail(meta),
    }
}

/// Removes the attachments left pointing at the just-deleted item `id` and
/// returns the audit `detail` of its `delete` entry (`None` when nothing was
/// removed).
///
/// Best-effort (`docs/design/attachments-plan.md` §3.8): a storage hiccup here
/// must not turn an already-successful item delete into an error (the item is
/// gone either way; a stray attachment row is a cleanup nit, not data loss), so
/// a failure is logged and counts as zero removed.
pub async fn sweep_item_attachments(attachments: &AttachmentsService, id: i64) -> Option<Value> {
    let attachments_removed = match attachments
        .delete_for_record("items", &id.to_string())
        .await
    {
        Ok(count) => count,
        Err(err) => {
            eprintln!(
                "banto: item {id} の添付ファイル削除に失敗しました（item自体の削除は完了済み）: {err}"
            );
            0
        }
    };
    (attachments_removed > 0).then(|| json!({ "attachmentsRemoved": attachments_removed }))
}

/// [`sweep_item_attachments`] for every item of one bulk delete (Issue #713):
/// the total as one `{ "attachmentsRemoved": n }` (`None` when nothing was
/// removed). Best-effort per item, like the single sweep.
pub async fn sweep_items_attachments(
    attachments: &AttachmentsService,
    ids: &[i64],
) -> Option<Value> {
    let mut attachments_removed: u64 = 0;
    for id in ids {
        if let Some(swept) = sweep_item_attachments(attachments, *id).await {
            attachments_removed += swept["attachmentsRemoved"].as_u64().unwrap_or(0);
        }
    }
    (attachments_removed > 0).then(|| json!({ "attachmentsRemoved": attachments_removed }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use banto_attachments::NewAttachment;
    use banto_storage::Db;

    fn parents_over(db: &Db) -> AttachmentParents {
        let (events, _rx) = tokio::sync::broadcast::channel(1);
        AttachmentParents::new(
            ItemsService::new(db.clone()),
            AppResources::new(db, &events),
        )
    }

    // `static`s, not `const`s: `SessionPermissions::none()` is not a `const fn`.
    static NO_PERMISSIONS: std::sync::LazyLock<SessionPermissions> =
        std::sync::LazyLock::new(SessionPermissions::none);

    static VIEWER: std::sync::LazyLock<AttachmentCaller<'static>> =
        std::sync::LazyLock::new(|| AttachmentCaller {
            username: "viewer",
            role: Role::Viewer,
            permissions: &NO_PERMISSIONS,
        });

    async fn upload_for(
        attachments: &AttachmentsService,
        resource_id: &str,
        file_name: &str,
    ) -> AttachmentMeta {
        attachments
            .upload(NewAttachment {
                resource: "items".to_string(),
                resource_id: resource_id.to_string(),
                file_name: file_name.to_string(),
                created_by: None,
                bytes: b"hello attachment".to_vec(),
            })
            .await
            .unwrap()
    }

    fn refuse_reading_item_7(access: AttachmentAccess, resource: &str, resource_id: &str) -> bool {
        access == AttachmentAccess::Read && resource == "items" && resource_id == "7"
    }

    fn refuse_deleting_item_7(access: AttachmentAccess, resource: &str, resource_id: &str) -> bool {
        access == AttachmentAccess::Delete && resource == "items" && resource_id == "7"
    }

    fn refuse_uploading_to_item_1(
        access: AttachmentAccess,
        resource: &str,
        resource_id: &str,
    ) -> bool {
        access == AttachmentAccess::Upload && resource == "items" && resource_id == "1"
    }

    static EDITOR: std::sync::LazyLock<AttachmentCaller<'static>> =
        std::sync::LazyLock::new(|| AttachmentCaller {
            username: "editor",
            role: Role::Editor,
            permissions: &NO_PERMISSIONS,
        });

    /// The upload guard (Issue #1129): the template's hook allows every
    /// existing item; a refusal is `Ok(false)` for that parent only and leaves
    /// reads alone; an unsupported or missing parent is the existence check's
    /// own error, and a missing parent's error is exactly what a refused
    /// upload answers ([`attachment_parent_not_found`]).
    #[tokio::test]
    async fn upload_guard_checks_the_parent_and_then_the_caller() {
        let db = crate::db::migrate_memory().await.unwrap();
        let parents = parents_over(&db);
        let dir = tempfile::tempdir().unwrap();
        let attachments = AttachmentsService::new(db, dir.path().join("attachments"));
        for name in ["one", "two"] {
            parents
                .items
                .create(crate::items::ItemInput {
                    name: name.to_string(),
                    price: 1,
                    stock: 1,
                    version: None,
                })
                .await
                .unwrap();
        }
        assert!(parents.items.get(1).await.is_ok(), "item 1");
        assert!(parents.items.get(2).await.is_ok(), "item 2");

        assert!(
            uploadable_attachment_parent(&parents, &EDITOR, "items", "1")
                .await
                .unwrap()
        );

        with_attachment_refusal_for_tests(refuse_uploading_to_item_1, async {
            assert!(
                !uploadable_attachment_parent(&parents, &EDITOR, "items", "1")
                    .await
                    .unwrap()
            );
            assert!(
                uploadable_attachment_parent(&parents, &EDITOR, "items", "2")
                    .await
                    .unwrap()
            );
            // The upload refusal is not a read refusal.
            list_attachments(&attachments, &parents, &EDITOR, "items", "1")
                .await
                .unwrap();
            // The existence check still answers first.
            let unsupported = uploadable_attachment_parent(&parents, &EDITOR, "users", "1")
                .await
                .unwrap_err();
            assert!(
                matches!(unsupported, BantoError::BadRequest(_)),
                "{unsupported:?}"
            );
        })
        .await;

        let missing = uploadable_attachment_parent(&parents, &EDITOR, "items", "999999")
            .await
            .unwrap_err();
        assert_eq!(
            format!("{missing:?}"),
            format!("{:?}", attachment_parent_not_found("items", "999999")),
            "a refused upload must not differ from a missing parent"
        );
        assert_eq!(
            attachment_upload_denied_detail("items", "1"),
            json!({ "resource": "items", "resourceId": "1", "reason": "parent" })
        );
    }

    /// The template's hooks allow everything (Issue #1129): the guards answer
    /// what the bare service calls answered before they existed.
    #[tokio::test]
    async fn template_hooks_allow_every_read_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::migrate_memory().await.unwrap();
        let parents = parents_over(&db);
        let attachments = AttachmentsService::new(db, dir.path().join("attachments"));
        let meta = upload_for(&attachments, "7", "a.txt").await;

        let listed = list_attachments(&attachments, &parents, &VIEWER, "items", "7")
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        let (read_meta, bytes) = read_attachment_body(&attachments, &parents, &VIEWER, meta.id)
            .await
            .unwrap();
        assert_eq!(read_meta.id, meta.id);
        assert_eq!(bytes, b"hello attachment");
        let deletable = deletable_attachment(&attachments, &parents, &VIEWER, meta.id)
            .await
            .unwrap();
        assert_eq!(deletable.map(|m| m.id), Some(meta.id));
        // A missing id is the service's own NotFound on every guard.
        for err in [
            read_attachment_body(&attachments, &parents, &VIEWER, 999)
                .await
                .map(|_| ())
                .unwrap_err(),
            read_attachment_thumbnail(&attachments, &parents, &VIEWER, 999)
                .await
                .map(|_| ())
                .unwrap_err(),
            deletable_attachment(&attachments, &parents, &VIEWER, 999)
                .await
                .map(|_| ())
                .unwrap_err(),
        ] {
            assert!(
                matches!(&err, BantoError::NotFound { resource, id } if resource == "attachments" && id == "999"),
                "{err:?}"
            );
        }
    }

    /// A refused read looks like "nothing there": an empty list, and the same
    /// NotFound a missing id gets - while another parent, and the delete
    /// rule, are not affected.
    #[tokio::test]
    async fn a_refused_read_is_an_empty_list_and_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::migrate_memory().await.unwrap();
        let parents = parents_over(&db);
        let attachments = AttachmentsService::new(db, dir.path().join("attachments"));
        let hidden = upload_for(&attachments, "7", "hidden.txt").await;
        let visible = upload_for(&attachments, "9", "visible.txt").await;

        with_attachment_refusal_for_tests(refuse_reading_item_7, async {
            let listed = list_attachments(&attachments, &parents, &VIEWER, "items", "7")
                .await
                .unwrap();
            assert!(listed.is_empty(), "{listed:?}");
            let body = read_attachment_body(&attachments, &parents, &VIEWER, hidden.id)
                .await
                .map(|_| ())
                .unwrap_err();
            let thumbnail = read_attachment_thumbnail(&attachments, &parents, &VIEWER, hidden.id)
                .await
                .map(|_| ())
                .unwrap_err();
            for err in [body, thumbnail] {
                assert!(
                    matches!(&err, BantoError::NotFound { resource, id }
                        if resource == "attachments" && *id == hidden.id.to_string()),
                    "{err:?}"
                );
            }

            assert_eq!(
                list_attachments(&attachments, &parents, &VIEWER, "items", "9")
                    .await
                    .unwrap()
                    .len(),
                1
            );
            read_attachment_body(&attachments, &parents, &VIEWER, visible.id)
                .await
                .expect("another parent stays readable");
            // The read rule is not the delete rule.
            assert!(
                deletable_attachment(&attachments, &parents, &VIEWER, hidden.id)
                    .await
                    .unwrap()
                    .is_some()
            );
        })
        .await;
    }

    #[tokio::test]
    async fn a_refused_delete_is_none_and_leaves_reads_alone() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::migrate_memory().await.unwrap();
        let parents = parents_over(&db);
        let attachments = AttachmentsService::new(db, dir.path().join("attachments"));
        let guarded = upload_for(&attachments, "7", "guarded.txt").await;
        let other = upload_for(&attachments, "9", "other.txt").await;

        with_attachment_refusal_for_tests(refuse_deleting_item_7, async {
            assert!(
                deletable_attachment(&attachments, &parents, &VIEWER, guarded.id)
                    .await
                    .unwrap()
                    .is_none()
            );
            assert!(
                deletable_attachment(&attachments, &parents, &VIEWER, other.id)
                    .await
                    .unwrap()
                    .is_some()
            );
            read_attachment_body(&attachments, &parents, &VIEWER, guarded.id)
                .await
                .expect("the delete rule does not hide the attachment");
        })
        .await;
        assert_eq!(
            attachment_delete_denied_detail(guarded.id),
            json!({ "attachmentId": guarded.id.to_string(), "reason": "parent" })
        );
    }

    #[tokio::test]
    async fn legacy_attachment_delete_does_not_redirect_history_to_unverified_parent() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::migrate_memory().await.unwrap();
        let parents = parents_over(&db);
        let attachments = AttachmentsService::new(db, dir.path().join("attachments"));
        let meta = attachments
            .upload(NewAttachment {
                resource: "users".to_string(),
                resource_id: "1".to_string(),
                file_name: "legacy.txt".to_string(),
                created_by: None,
                bytes: b"legacy".to_vec(),
            })
            .await
            .unwrap();
        let detail = attachment_delete_audit_detail(&parents, &meta).await;
        assert_eq!(detail["fileName"], "legacy.txt");
        assert!(detail.get("parentResource").is_none());
        assert!(detail.get("parentId").is_none());
    }

    #[tokio::test]
    async fn sweep_reports_the_removed_count_and_none_when_nothing_was_removed() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::migrate_memory().await.unwrap();
        let attachments = AttachmentsService::new(db, dir.path().join("attachments"));
        attachments
            .upload(NewAttachment {
                resource: "items".to_string(),
                resource_id: "7".to_string(),
                file_name: "notes.txt".to_string(),
                created_by: None,
                bytes: b"hello attachment".to_vec(),
            })
            .await
            .unwrap();

        assert_eq!(
            sweep_item_attachments(&attachments, 7).await,
            Some(json!({ "attachmentsRemoved": 1 }))
        );
        assert_eq!(sweep_item_attachments(&attachments, 7).await, None);
    }

    #[tokio::test]
    async fn bulk_sweep_sums_the_attachments_of_every_item() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::migrate_memory().await.unwrap();
        let attachments = AttachmentsService::new(db, dir.path().join("attachments"));
        for (resource_id, file_name) in [("7", "a.txt"), ("7", "b.txt"), ("9", "c.txt")] {
            attachments
                .upload(NewAttachment {
                    resource: "items".to_string(),
                    resource_id: resource_id.to_string(),
                    file_name: file_name.to_string(),
                    created_by: None,
                    bytes: b"hello attachment".to_vec(),
                })
                .await
                .unwrap();
        }

        assert_eq!(
            sweep_items_attachments(&attachments, &[7, 8, 9]).await,
            Some(json!({ "attachmentsRemoved": 3 }))
        );
        assert_eq!(
            sweep_items_attachments(&attachments, &[7, 8, 9]).await,
            None
        );
    }

    #[tokio::test]
    async fn sweep_failure_counts_as_nothing_removed() {
        let dir = tempfile::tempdir().unwrap();
        // No migrations, so the `attachments` table is missing and the sweep fails.
        let db = Db::connect_sqlite_memory().await.unwrap();
        let attachments = AttachmentsService::new(db, dir.path().join("attachments"));

        assert_eq!(sweep_item_attachments(&attachments, 7).await, None);
    }
}
