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
//! The three functions a derived app rewrites are next to each other below:
//!
//! - [`validate_attachment_parent`] - which parents an upload may name.
//! - [`authorize_attachment_read`] - who may list / download / see the
//!   thumbnail of a parent's attachments.
//! - [`authorize_attachment_delete`] - who may delete them.
//!
//! All three receive [`AttachmentParents`], the bundle of the services a
//! parent check reads. Both paths call the two `authorize_*` hooks only
//! through the guards further down ([`list_attachments`],
//! [`read_attachment_body`], [`read_attachment_thumbnail`],
//! [`deletable_attachment`]), never the `AttachmentsService` reads directly
//! (`pnpm verify:architecture`, rule `attachment-guard`).

use banto_attachments::{AttachmentMeta, AttachmentsService};
use banto_core::BantoError;
use serde_json::{json, Value};

use crate::items::ItemsService;
use crate::resources::AppResources;
use crate::users::Role;

/// The services the parent checks of this module read: what
/// [`validate_attachment_parent`], [`authorize_attachment_read`] and
/// [`authorize_attachment_delete`] need to look a parent record up.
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
#[derive(Debug, Clone, Copy)]
pub struct AttachmentCaller<'a> {
    pub username: &'a str,
    pub role: Role,
}

/// The template wires attachments to items only. A derived app that adds an
/// attachment target must extend this allowlist and its existence check -
/// and, when the new parent is not visible to everyone, the two
/// `authorize_*` hooks below.
/// Run this after the route/command's role check and before writing the file
/// or audit detail, so untrusted target text cannot redirect record history.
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

// --- Guards: the only way the two paths read or delete an attachment --------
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

/// Which of the two hooks a guard is about to ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentAccess {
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
        AttachmentAccess::Read => {
            authorize_attachment_read(parents, caller, resource, resource_id).await
        }
        AttachmentAccess::Delete => {
            authorize_attachment_delete(parents, caller, resource, resource_id).await
        }
    }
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

    const VIEWER: AttachmentCaller<'static> = AttachmentCaller {
        username: "viewer",
        role: Role::Viewer,
    };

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
