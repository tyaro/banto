//! The trash as the app offers it (Issue #1361, docs/design/trash-design.md
//! sections 5, 7 and 14.4): which resources use it, the admin's list, removing
//! rows for good, and the clean-up that removes rows past the retention
//! period.
//!
//! One [`TrashWiring`] is built per process ([`TrashWiring::new`]) and both
//! paths call it - the REST routes (`rest::trash_api_router`) and the Tauri
//! commands (`trash_resources`, `trash_list`, `trash_purge`) - so the rules
//! below are written once (conventions section 1). Like every service, it
//! knows no roles: the route / command checks the caller first.
//!
//! ## Removing for good
//!
//! The order is the same for the admin's request ([`TrashWiring::purge`]) and
//! for the clean-up ([`TrashWiring::cleanup`]), design section 7:
//!
//! 1. mark the rows (`TrashService::begin_purge*`): from here they cannot be
//!    restored, are not listed, and hold nothing of the record;
//! 2. remove what hangs on each record (its attachments, files first, and its
//!    comments);
//! 3. delete a marked row only once it has been marked for 24 hours AND
//!    nothing of step 2 is left (`TrashService::finish_purge`).
//!
//! Step 1 is committed before step 2 starts, so nothing after it can be
//! undone, and a failure after it is never an error of the request: the
//! answer says how many records still have attachments to remove, and every
//! clean-up repeats steps 2 and 3 for every marked row until it is gone.
//! Comments that could not be removed are not in the answer: they are logged
//! and the row stays marked for the next clean-up, like a failed step.
//!
//! A clean-up also removes the **strays**: what hangs on a record that is
//! neither in its table nor in the trash (the comments of a record deleted
//! without the trash whose sweep failed, or written while it was deleted -
//! `comment_wiring::sweep_stray_comments`).
//!
//! ## When the clean-up runs
//!
//! No timer while nothing is left to do (design section 7). It runs once at
//! startup, before every read of the list, and after a row went into the
//! trash when the last clean-up of this process began at least
//! [`CLEANUP_INTERVAL`] ago. The last one is [`TrashWiring::run`], which both
//! servers spawn once: it follows the `trash` event the services send after
//! their commit (and the `comments` event, for the strays), so **the delete's
//! answer never waits for a clean-up** and a delete is never failed by one. (A
//! restore and a purge send the same event; a clean-up after them is
//! harmless.)
//!
//! Work that is known to be left does not wait for another event: when an
//! event came before the interval was over, when another clean-up was
//! running, or when a clean-up or a purge failed, left attachments or was
//! dropped half-way, `run` wakes once the interval is over and tries again -
//! every interval while something is left. Once a clean-up left nothing,
//! `run` waits for events only. The
//! events a clean-up sends itself do not start another one.
//!
//! A clean-up never returns an error: what fails is logged to
//! stderr and left to the next run. Running it twice at once - in this
//! process or in two processes on one database - is harmless: a row is marked
//! by exactly one run, removing a file that is gone counts as removed, and
//! deleting a row that is gone deletes nothing.
//!
//! ## Audit
//!
//! `action: "purge"`. The admin's request writes one row (the route / command
//! does, with [`Purged`]'s parts). A clean-up writes one row without an actor,
//! and only when it did something new: it marked rows, or it removed
//! attachments or comments. A marked row comes back from `pending_purges` at
//! every clean-up for 24 hours; it is in the `ids` of the one run that marked
//! it and of no later one. Attachments that go later are counted in the
//! `attachmentsRemoved` of the run that removed them (`count` is then 0).
//! `commentsRemoved` (only when not 0) counts the comments of the purged
//! records and, in a clean-up, the strays. Nothing of a copy, no record's
//! name and nothing of a comment is in any `detail`.

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
#[cfg(test)]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use banto_admin_services::trash::{PurgedRow, TrashListItem, TrashService, RETENTION_DAYS};
// [scaffold:attachments] begin
use banto_attachments::AttachmentsService;
// [scaffold:attachments] end
use banto_core::datetime::{iso8601_utc_from_system_time, system_time_from_iso_datetime};
use banto_core::{BantoError, ListParams, ListResult};
use banto_server::ServerEvent;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{broadcast, Notify};

use crate::audit::AuditLogService;
// [scaffold:items] begin
use crate::items::ItemsService;
// [scaffold:items] end
use crate::resources::AppResources;

/// The `resource` of the trash's own routes: what a refusal is audited under
/// (`denied`), what `ServerEvent::ResourceChanged` names, and the `entity` of
/// a `purge` entry that covers more than one resource.
pub const RESOURCE: &str = banto_admin_services::trash::RESOURCE;

/// Upper bound on rows one [`TrashWiring::purge`] request removes, like
/// `items::MAX_RESTORE_ROWS`.
pub const MAX_PURGE_ROWS: usize = 1_000;

/// At most this many record ids go into one `purge` audit `detail`
/// (`idsTruncated: true` when there were more), like a restore's.
pub const PURGE_AUDIT_IDS: usize = 100;

/// A clean-up that follows a row going into the trash runs only when the
/// last clean-up of this process began at least this long ago. Also how long
/// [`TrashWiring::run`] waits before it tries again what was left.
pub const CLEANUP_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// What one sweep did to what hangs on a purged record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Leftovers {
    /// Attachments removed, files and row.
    pub removed: u64,
    /// Attachment rows the record still has (a file could not be removed, or
    /// the attachment is too young - `AttachmentsService::purge_for_record`).
    pub remaining: u64,
    /// Comments removed.
    pub comments_removed: u64,
    /// Something that is not an attachment could not be removed (the sweep
    /// logged it): the row stays marked for the next clean-up, but it is not
    /// one of the answer's `attachmentsPending`.
    pub unfinished: bool,
}

type SweepFuture = Pin<Box<dyn Future<Output = Result<Leftovers, BantoError>> + Send>>;
/// Removes one kind of thing that hangs on a purged record. Must be safe to
/// repeat and to run twice at once.
type Sweep = Arc<dyn Fn(PurgedRow, SystemTime) -> SweepFuture + Send + Sync>;
// [scaffold:attachments] begin
/// The record's attachments, files first (`purge_for_record`).
fn attachment_sweep(attachments: AttachmentsService) -> Sweep {
    Arc::new(move |row: PurgedRow, now: SystemTime| {
        let attachments = attachments.clone();
        Box::pin(async move {
            let purge = attachments
                .purge_for_record(&row.resource, &row.resource_id, now)
                .await?;
            Ok(Leftovers {
                removed: purge.removed,
                remaining: purge.remaining(),
                ..Leftovers::default()
            })
        })
    })
}
// [scaffold:attachments] end
// [scaffold:comments] begin
/// The record's comments. A failure is logged here and keeps the row marked
/// (`unfinished`), so it never shows as attachments that are pending.
fn comment_sweep(comments: crate::comment_wiring::CommentsService) -> Sweep {
    Arc::new(move |row: PurgedRow, _now: SystemTime| {
        let comments = comments.clone();
        Box::pin(async move {
            let swept = crate::comment_wiring::sweep_record_comments(
                &comments,
                &row.resource,
                &[row.resource_id],
            )
            .await;
            Ok(Leftovers {
                comments_removed: swept.removed,
                unfinished: swept.failed,
                ..Leftovers::default()
            })
        })
    })
}

/// The comments whose record is neither in its table nor in the trash.
fn stray_comments(db: banto_storage::Db) -> Stray {
    Stray {
        resource: crate::comment_wiring::RESOURCE,
        sweep: Arc::new(move || {
            let db = db.clone();
            Box::pin(async move { crate::comment_wiring::sweep_stray_comments(&db).await })
        }),
    }
}
// [scaffold:comments] end

type StrayFuture = Pin<Box<dyn Future<Output = Result<u64, BantoError>> + Send>>;
/// Removes one kind of thing that hangs on records which are gone without a
/// trash row, and says how many it removed. Must never remove what hangs on
/// a record that is in the trash or being restored, and must be safe to
/// repeat and to run twice at once.
#[derive(Clone)]
struct Stray {
    /// The resource the removed rows are of. Its event is sent when some were
    /// removed, and [`TrashWiring::run`] follows it: a delete without the
    /// trash sends it when its own sweep failed.
    resource: &'static str,
    sweep: Arc<dyn Fn() -> StrayFuture + Send + Sync>,
}

/// The handles [`TrashWiring::new`] is built from. Every field is required,
/// so the two servers cannot assemble the trash differently.
pub struct TrashParts {
    // [scaffold:items] begin
    pub items: ItemsService,
    // [scaffold:items] end
    /// The resources added by `pnpm banto add resource`; also the database
    /// handle (`AppResources::db`).
    pub resources: AppResources,
    // [scaffold:attachments] begin
    pub attachments: AttachmentsService,
    // [scaffold:attachments] end
    // [scaffold:comments] begin
    pub comments: crate::comment_wiring::CommentsService,
    // [scaffold:comments] end
    pub audit: AuditLogService,
    pub events: broadcast::Sender<ServerEvent>,
    /// `origin` of the clean-up's audit rows, which have no caller: the
    /// process's own (`"rest"` for `banto-serve`, `"tauri"` for the desktop
    /// app), like the startup's `restore_applied`.
    pub origin: &'static str,
}

/// Response header of a single REST delete whose row went to the trash: the
/// trash id as decimal text. `GET /api/trash/resources` sends it with `0`, so
/// that a client can tell beforehand whether the header reaches it.
pub const TRASH_ID_HEADER: &str = "x-banto-trash-id";

/// Answer of `GET /api/trash/resources` / `trash_resources`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrashResources {
    /// The resources whose deletes go to the trash, as this process is
    /// assembled. A screen offers "undo" (and skips its delete confirmation)
    /// only for these.
    pub resources: Vec<String>,
}

/// One row of the admin's list: [`TrashListItem`] plus `purgeAfter`. No copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashListRow {
    /// The trash id: what restoring and purging take.
    pub id: i64,
    pub resource: String,
    pub resource_id: String,
    pub title: String,
    /// ISO 8601 UTC (`2026-12-30T12:34:56Z`).
    pub deleted_at: String,
    pub deleted_by: Option<String>,
    /// ISO 8601 UTC: `deletedAt` plus the retention period. A clean-up after
    /// this time removes the row; it is not removed AT this time (design
    /// section 7). `null` only if `deletedAt` is not a time this app wrote.
    pub purge_after: Option<String>,
}

/// What the list answers (`{ rows, totalCount }`). Named here so the desktop
/// commands do not import `ListResult`: `pnpm scaffold --preset display`
/// removes that import together with `items_list`, and its test (#1137)
/// expects the name to be gone from `src-tauri`.
pub type TrashPage = ListResult<TrashListRow>;

impl From<TrashListItem> for TrashListRow {
    fn from(item: TrashListItem) -> Self {
        Self {
            purge_after: purge_after(&item.deleted_at),
            id: item.id,
            resource: item.resource,
            resource_id: item.resource_id,
            title: item.title,
            deleted_at: item.deleted_at,
            deleted_by: item.deleted_by,
        }
    }
}

fn purge_after(deleted_at: &str) -> Option<String> {
    let text = deleted_at.strip_suffix('Z')?.replacen('T', " ", 1);
    let deleted = system_time_from_iso_datetime(&text)?;
    let retention = Duration::from_secs(RETENTION_DAYS * 24 * 60 * 60);
    Some(iso8601_utc_from_system_time(
        deleted.checked_add(retention)?,
    ))
}

/// Body of a purge request (`{ trashIds }`), the same on REST and Tauri.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurgeRequest {
    pub trash_ids: Vec<i64>,
}

/// Wire result of a purge, the same on REST and Tauri. The two counts add up
/// to the number of rows asked for; none of them can be restored any more.
/// A record whose comments could not be removed yet counts as `purged` (the
/// clean-up goes on with them; nothing of it is shown).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurgeResult {
    /// Records removed for good with no attachment left behind.
    pub purged: usize,
    /// Records removed for good whose attachments are not all gone yet (a
    /// file could not be removed, or an attachment is less than 24 hours
    /// old). The clean-up goes on with them; nothing is to be done by hand.
    pub attachments_pending: usize,
}

/// What [`TrashWiring::purge`] did: the answer, and the parts of the ONE
/// audit entry the route / command writes for the request.
#[derive(Debug, Clone, PartialEq)]
pub struct Purged {
    pub result: PurgeResult,
    audit: PurgeAudit,
}

impl Purged {
    /// `entity` of the audit entry: the resource when every row was of one,
    /// [`RESOURCE`] otherwise.
    pub fn audit_entity(&self) -> &str {
        &self.audit.entity
    }

    /// `entity_id`: the record's id when exactly one row was purged (the
    /// entry then shows up in that record's history, after its `delete`).
    pub fn audit_entity_id(&self) -> Option<&str> {
        self.audit.entity_id.as_deref()
    }

    /// `detail`: see [`TrashWiring::purge`].
    pub fn audit_detail(&self) -> Value {
        self.audit.detail.clone()
    }
}

#[derive(Debug, Clone, PartialEq)]
struct PurgeAudit {
    entity: String,
    entity_id: Option<String>,
    detail: Value,
}

/// A record id as the rest of the audit log writes it: a number when it is
/// one (`items`), the text otherwise.
fn record_id_value(resource_id: &str) -> Value {
    match resource_id.parse::<i64>() {
        Ok(id) => json!(id),
        Err(_) => json!(resource_id),
    }
}

/// The audit entry of a purge of `rows` (the admin's request, or one
/// clean-up). `count` and the **record** ids (not the trash ids, like a
/// restore's `ids`), at most [`PURGE_AUDIT_IDS`]; rows of more than one
/// resource are listed as `records: [{ resource, id }]` under the entity
/// [`RESOURCE`] instead. `attachmentsRemoved` is always there;
/// `attachmentsPending` (records with attachments left) and `commentsRemoved`
/// only when not 0.
fn purge_audit(
    rows: &[PurgedRow],
    attachments_removed: u64,
    pending: usize,
    comments_removed: u64,
) -> PurgeAudit {
    let resources: BTreeSet<&str> = rows.iter().map(|row| row.resource.as_str()).collect();
    let single = match (resources.len(), resources.first()) {
        (1, Some(resource)) => Some((*resource).to_string()),
        _ => None,
    };
    let listed = rows.iter().take(PURGE_AUDIT_IDS);
    let mut detail = json!({ "count": rows.len(), "attachmentsRemoved": attachments_removed });
    if single.is_some() || rows.is_empty() {
        detail["ids"] = listed
            .map(|row| record_id_value(&row.resource_id))
            .collect();
    } else {
        detail["records"] = listed
            .map(|row| json!({ "resource": row.resource, "id": record_id_value(&row.resource_id) }))
            .collect();
    }
    if rows.len() > PURGE_AUDIT_IDS {
        detail["idsTruncated"] = Value::Bool(true);
    }
    if pending > 0 {
        detail["attachmentsPending"] = json!(pending);
    }
    if comments_removed > 0 {
        detail["commentsRemoved"] = json!(comments_removed);
    }
    let entity_id = match (rows, &single) {
        ([row], Some(_)) => Some(row.resource_id.clone()),
        _ => None,
    };
    PurgeAudit {
        entity: single.unwrap_or_else(|| RESOURCE.to_string()),
        entity_id,
        detail,
    }
}

/// What one pass of step 2 did to a set of marked rows.
#[derive(Debug, Default)]
struct SweepPass {
    /// Attachments removed in this pass.
    removed: u64,
    /// Comments removed in this pass.
    comments_removed: u64,
    /// Trash ids of the rows whose record has nothing left.
    clean: Vec<i64>,
    /// Rows whose record still has an attachment row (or whose attachments
    /// could not be looked at).
    pending: usize,
    /// Rows with something else left (`Leftovers::unfinished`), whether or not
    /// they are `pending` too.
    unfinished: usize,
}

/// What one [`TrashWiring::cleanup`] did (for the log and the tests).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CleanupReport {
    /// Rows past the retention period this run marked.
    pub expired: usize,
    /// Attachments this run removed, of every marked row.
    pub attachments_removed: u64,
    /// Marked rows this run deleted (marked for 24 hours, nothing left).
    pub finished: u64,
    /// Marked rows whose record still has attachments after this run.
    pub attachments_pending: usize,
    /// Comments this run removed: of every marked row, and the strays.
    pub comments_removed: u64,
    /// A step failed (logged); the next run goes on.
    pub failed: bool,
}

struct CleanupState {
    /// One clean-up at a time in this process (two would be harmless, but
    /// would do the same work twice).
    running: tokio::sync::Mutex<()>,
    /// When the last clean-up of this process began.
    last: Mutex<Option<SystemTime>>,
    /// Work is known to be left: a clean-up was skipped or failed, or the
    /// sweep of a purge did. [`TrashWiring::run`] then goes again once the
    /// interval is over, without an event. Counts how often that was said.
    left: AtomicU64,
    /// The value `left` had when the last clean-up that went through BEGAN:
    /// what was left while it ran may have come too late for it, so it stays
    /// left. (Nothing is taken back at the beginning: a clean-up may be
    /// dropped half-way, with the request that asked for the list.)
    settled: AtomicU64,
    /// Wakes [`TrashWiring::run`] to look at `left` again.
    rearm: Notify,
    /// Followed events the clean-ups sent and `run` has not received yet:
    /// `run` passes over that many, so a clean-up does not start the next.
    echoes: Mutex<usize>,
    // The tests that read it go with `pnpm scaffold` in some presets.
    #[cfg(test)]
    #[allow(dead_code)]
    runs: std::sync::atomic::AtomicUsize,
}

/// Work that has begun. Dropped before it is `settled` - it failed, left
/// something, or its request was dropped - it is work that is left
/// ([`TrashWiring::leave_unfinished`]).
struct UnsettledWork<'a> {
    wiring: &'a TrashWiring,
    settled: bool,
}

impl<'a> UnsettledWork<'a> {
    fn new(wiring: &'a TrashWiring) -> Self {
        Self {
            wiring,
            settled: false,
        }
    }
}

impl Drop for UnsettledWork<'_> {
    fn drop(&mut self) {
        if !self.settled {
            self.wiring.leave_unfinished();
        }
    }
}

/// The trash as both paths use it. `Clone` is cheap and shares the clean-up's
/// state.
#[derive(Clone)]
pub struct TrashWiring {
    trash: TrashService,
    audit: AuditLogService,
    /// Weak, so that [`TrashWiring::run`] does not keep the channel open by
    /// itself.
    events: broadcast::WeakSender<ServerEvent>,
    origin: &'static str,
    resources: Arc<[String]>,
    sweeps: Arc<[Sweep]>,
    strays: Arc<[Stray]>,
    /// [`CLEANUP_INTERVAL`]; shorter in tests only.
    interval: Duration,
    state: Arc<CleanupState>,
}

impl TrashWiring {
    pub fn new(parts: TrashParts) -> Self {
        let asked: Vec<(&'static str, bool)> = vec![
            // The resources written by hand that can use the trash, each with
            // whether its service was built to (`uses_trash()`). A resource
            // added by `pnpm banto add resource` goes into
            // `AppResources::trash_users` instead.
            // [scaffold:items] begin
            (crate::items::RESOURCE, parts.items.uses_trash()),
            // [scaffold:items] end
        ];
        let mut resources: Vec<String> = Vec::new();
        for (name, uses) in asked.into_iter().chain(parts.resources.trash_users()) {
            if uses && !resources.iter().any(|known| known == name) {
                resources.push(name.to_string());
            }
        }
        let sweeps: Vec<Sweep> = vec![
            // What hangs on a record and goes with it when it is purged.
            // [scaffold:attachments] begin
            attachment_sweep(parts.attachments),
            // [scaffold:attachments] end
            // [scaffold:comments] begin
            comment_sweep(parts.comments),
            // [scaffold:comments] end
        ];
        let strays: Vec<Stray> = vec![
            // What may be left hanging on a record that is gone for good.
            // [scaffold:comments] begin
            stray_comments(parts.resources.db().clone()),
            // [scaffold:comments] end
        ];
        Self {
            // #1357: like the lists the rows come from. The screen's `title`
            // column says `searchFold` too.
            trash: TrashService::new(parts.resources.db().clone()).with_folded_search(),
            audit: parts.audit,
            events: parts.events.downgrade(),
            origin: parts.origin,
            resources: resources.into(),
            sweeps: sweeps.into(),
            strays: strays.into(),
            interval: CLEANUP_INTERVAL,
            state: Arc::new(CleanupState {
                running: tokio::sync::Mutex::new(()),
                last: Mutex::new(None),
                left: AtomicU64::new(0),
                settled: AtomicU64::new(0),
                rearm: Notify::new(),
                echoes: Mutex::new(0),
                #[cfg(test)]
                runs: std::sync::atomic::AtomicUsize::new(0),
            }),
        }
    }

    /// TESTS ONLY: another interval than [`CLEANUP_INTERVAL`], so a test of
    /// [`TrashWiring::run`] does not wait for an hour.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn with_cleanup_interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    /// TESTS ONLY: the first sweep of a row never ends (the later ones are
    /// the usual ones), so a test can drop a purge or a clean-up after the
    /// row is marked. `reached` is notified when that first sweep has begun:
    /// wait for it, not for a time - dropped earlier, the sweep that hangs
    /// would be the one of [`TrashWiring::run`] itself.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn with_a_first_sweep_that_hangs(
        mut self,
        reached: Arc<tokio::sync::Notify>,
    ) -> Self {
        let hung = Arc::new(AtomicBool::new(false));
        let hang: Sweep = Arc::new(move |_row: PurgedRow, _now: SystemTime| {
            let first = !hung.swap(true, Ordering::SeqCst);
            let reached = reached.clone();
            Box::pin(async move {
                if first {
                    reached.notify_one();
                    std::future::pending::<()>().await;
                }
                Ok(Leftovers::default())
            })
        });
        self.sweeps = std::iter::once(hang)
            .chain(self.sweeps.iter().cloned())
            .collect();
        self
    }

    /// TESTS ONLY: how many clean-ups this process has begun.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn cleanup_runs(&self) -> usize {
        self.state.runs.load(Ordering::SeqCst)
    }

    /// TESTS ONLY: waits for the clean-up that is running to end.
    /// [`TrashWiring::cleanup_runs`] counts one as soon as it has begun.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) async fn cleanup_over(&self) {
        drop(self.state.running.lock().await);
    }

    /// Which resources' deletes go to the trash (any signed-in role may ask;
    /// a read, not audited). Made from the services as they were built, never
    /// from a fixed list: a resource built without `with_trash()` is not in
    /// it, and its screen keeps the confirmation it has today.
    pub fn resources(&self) -> TrashResources {
        TrashResources {
            resources: self.resources.to_vec(),
        }
    }

    /// The admin's list, after a clean-up (so a row past the retention period
    /// is not offered for restoring). `ListParams` as everywhere: the quick
    /// search looks at `title` only, an `eq` filter on `resource` narrows to
    /// one resource, the sort fields are those of [`TrashListItem`]
    /// (`purgeAfter` follows `deletedAt`: sort by that). A failed clean-up
    /// does not fail the list.
    pub async fn list(&self, params: ListParams) -> Result<TrashPage, BantoError> {
        self.cleanup(SystemTime::now()).await;
        let page = self.trash.list(params).await?;
        Ok(ListResult {
            rows: page.rows.into_iter().map(TrashListRow::from).collect(),
            total_count: page.total_count,
        })
    }

    /// Remove the rows with these trash ids for good (the admin's request).
    /// See [`TrashWiring::purge_at`].
    pub async fn purge(&self, trash_ids: &[i64]) -> Result<Purged, BantoError> {
        self.purge_at(trash_ids, SystemTime::now()).await
    }

    /// [`TrashWiring::purge`] as of `now`.
    ///
    /// - `BadRequest`: no id, more than [`MAX_PURGE_ROWS`], or an id twice
    ///   (the same checks as a restore).
    /// - `NotFound` (`resource: "trash"`, `id`: the first such trash id): an
    ///   id that is not in the trash - restored, being purged or purged.
    ///
    /// On those nothing is removed and nothing is to be audited. Otherwise
    /// every row is marked in one transaction (all or nothing) and **the
    /// request has succeeded**: the records cannot be restored any more.
    /// Their attachments are removed next; what could not be removed is not
    /// an error but `attachments_pending`, and the clean-up goes on with it.
    /// Their comments go too; if that fails, the record is `purged` all the
    /// same and [`TrashWiring::run`] tries again (module doc).
    /// The trash rows themselves stay, marked and empty, for 24 hours.
    ///
    /// Sends `ResourceChanged` for each resource and for `trash`.
    pub async fn purge_at(&self, trash_ids: &[i64], now: SystemTime) -> Result<Purged, BantoError> {
        let mut seen = std::collections::HashSet::with_capacity(trash_ids.len());
        if let Some(duplicate) = trash_ids.iter().find(|id| !seen.insert(**id)) {
            return Err(BantoError::BadRequest(format!(
                "同じ id が2回指定されています: {duplicate}"
            )));
        }
        if trash_ids.is_empty() {
            return Err(BantoError::BadRequest(
                "完全に消す対象がありません".to_string(),
            ));
        }
        if trash_ids.len() > MAX_PURGE_ROWS {
            return Err(BantoError::BadRequest(format!(
                "一度に完全に消せるのは{MAX_PURGE_ROWS}件までです"
            )));
        }
        // From before the marking: once it is committed the records are gone,
        // and the request may be dropped at any `await` after that.
        let mut work = UnsettledWork::new(self);
        let rows = self.trash.begin_purge(trash_ids, now).await?;
        let pass = self.sweep(&rows, now).await;
        work.settled = pass.unfinished == 0 && pass.pending == 0;
        self.notify_purged(&rows, false);
        Ok(Purged {
            result: PurgeResult {
                purged: rows.len() - pass.pending,
                attachments_pending: pass.pending,
            },
            audit: purge_audit(&rows, pass.removed, pass.pending, pass.comments_removed),
        })
    }

    /// One clean-up as of `now` (pass `SystemTime::now()`): mark the rows
    /// past the retention period, remove what hangs on every marked row
    /// again, delete the marked rows that are done, and remove the strays
    /// (module doc). Waits
    /// for a clean-up that is running in this process, then runs. Never an
    /// error: a failed step is logged and `failed` is set.
    pub async fn cleanup(&self, now: SystemTime) -> CleanupReport {
        let _running = self.state.running.lock().await;
        self.cleanup_locked(now).await
    }

    /// [`TrashWiring::cleanup`] if the last one of this process began at
    /// least [`CLEANUP_INTERVAL`] before `now` (or `now` is before it: the
    /// clock was set back). `None` when it is not due, or when one is running
    /// right now - that one does the work. Whoever asked had a reason, so a
    /// `None` is remembered as work that is left ([`TrashWiring::run`]).
    pub async fn cleanup_if_due(&self, now: SystemTime) -> Option<CleanupReport> {
        if self.due_in(now).is_zero() {
            if let Ok(_running) = self.state.running.try_lock() {
                return Some(self.cleanup_locked(now).await);
            }
        }
        self.leave_unfinished();
        None
    }

    /// How long after `now` the next clean-up is due: nothing when none has
    /// run, or when the last one began after `now` (the clock was set back).
    fn due_in(&self, now: SystemTime) -> Duration {
        let last = *self
            .state
            .last
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match last.map(|last| now.duration_since(last)) {
            Some(Ok(since)) => self.interval.saturating_sub(since),
            None | Some(Err(_)) => Duration::ZERO,
        }
    }

    /// Work is left that no event will announce: [`TrashWiring::run`] goes
    /// again once the interval is over.
    fn leave_unfinished(&self) {
        self.state.left.fetch_add(1, Ordering::SeqCst);
        self.state.rearm.notify_one();
    }

    fn work_is_left(&self) -> bool {
        self.state.left.load(Ordering::SeqCst) != self.state.settled.load(Ordering::SeqCst)
    }

    /// The clean-ups nobody asks for: one now (the startup's), then one
    /// whenever a followed event arrives - `trash`, or the resource of a
    /// stray sweep (`comments`) - and it is due
    /// ([`TrashWiring::cleanup_if_due`]). While work is known to be left
    /// (module doc) it also goes again when the interval is over; otherwise
    /// it waits for events only. Each server spawns this once, with a
    /// receiver subscribed BEFORE its first request can be served. Returns
    /// when every sender is gone, also in the middle of a wait.
    pub async fn run(self, mut events: broadcast::Receiver<ServerEvent>) {
        // What a clean-up sent before `events` existed never arrives here.
        self.forget_echoes();
        self.cleanup(SystemTime::now()).await;
        loop {
            let retry = self.work_is_left().then(|| self.due_in(SystemTime::now()));
            let retry = async {
                match retry {
                    Some(wait) => tokio::time::sleep(wait).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                event = events.recv() => match event {
                    Ok(ServerEvent::ResourceChanged { resource }) if self.follows(&resource) => {
                        if self.take_echo() {
                            continue;
                        }
                    }
                    Ok(_) => continue,
                    // Events were missed; one of them may have been followed,
                    // and the echoes among them are no longer to come.
                    Err(broadcast::error::RecvError::Lagged(_)) => self.forget_echoes(),
                    Err(broadcast::error::RecvError::Closed) => return,
                },
                // More is left: work out the wait again.
                _ = self.state.rearm.notified() => continue,
                _ = retry => {
                    // One that is running may settle it. Waiting for it also
                    // keeps a clock that was set back (due at once, but the
                    // lock is taken) from spinning here.
                    drop(self.state.running.lock().await);
                    if !self.work_is_left() {
                        continue;
                    }
                }
            }
            self.cleanup_if_due(SystemTime::now()).await;
        }
    }

    fn follows(&self, resource: &str) -> bool {
        resource == RESOURCE || self.strays.iter().any(|stray| stray.resource == resource)
    }

    /// Sends `ResourceChanged` for `resource`. Nobody listening is not an
    /// error. `true` when [`TrashWiring::run`] will receive it as a followed
    /// event.
    fn announce(&self, resource: &str) -> bool {
        let sent = self.events.upgrade().is_some_and(|events| {
            events
                .send(ServerEvent::ResourceChanged {
                    resource: resource.to_string(),
                })
                .is_ok()
        });
        sent && self.follows(resource)
    }

    /// [`TrashWiring::announce`] from inside a clean-up: `run` passes over
    /// the event instead of starting the next clean-up for it.
    fn announce_from_cleanup(&self, resource: &str) {
        // Counted before it is sent, so `run` cannot receive it first.
        let mut echoes = self
            .state
            .echoes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.announce(resource) {
            *echoes += 1;
        }
    }

    fn take_echo(&self) -> bool {
        let mut echoes = self
            .state
            .echoes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let echo = *echoes > 0;
        *echoes = echoes.saturating_sub(1);
        echo
    }

    fn forget_echoes(&self) {
        *self
            .state
            .echoes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = 0;
    }

    async fn cleanup_locked(&self, now: SystemTime) -> CleanupReport {
        *self
            .state
            .last
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(now);
        #[cfg(test)]
        self.state.runs.fetch_add(1, Ordering::SeqCst);
        let left = self.state.left.load(Ordering::SeqCst);
        // Also when this is dropped half-way (the request that reads the list
        // may be).
        let mut work = UnsettledWork::new(self);
        let mut report = CleanupReport::default();
        // Batch by batch, each committed when it is returned. A batch that
        // fails ends the marking for this run, but not the run: the batches
        // before it can no longer be restored, so they are announced, swept
        // and audited below like any others. The rest is the next run's.
        let mut expired: Vec<PurgedRow> = Vec::new();
        loop {
            match self.trash.begin_purge_expired(now).await {
                Ok(batch) if batch.is_empty() => break,
                Ok(batch) => expired.extend(batch),
                Err(err) => {
                    eprintln!("banto: ごみ箱の掃除: 期限切れの行に印を付けられませんでした: {err}");
                    report.failed = true;
                    break;
                }
            }
        }
        report.expired = expired.len();
        if !expired.is_empty() {
            self.notify_purged(&expired, true);
        }
        match self.trash.pending_purges().await {
            Ok(marked) => {
                let pass = self.sweep(&marked, now).await;
                report.attachments_removed = pass.removed;
                report.attachments_pending = pass.pending;
                report.comments_removed = pass.comments_removed;
                report.failed |= pass.unfinished > 0;
                match self.trash.finish_purge(&pass.clean, now).await {
                    Ok(finished) => report.finished = finished,
                    Err(err) => {
                        eprintln!(
                            "banto: ごみ箱の掃除: 消し終えた行を片付けられませんでした: {err}"
                        );
                        report.failed = true;
                    }
                }
            }
            Err(err) => {
                eprintln!("banto: ごみ箱の掃除: 消している途中の行を読めませんでした: {err}");
                report.failed = true;
            }
        }
        // After the marked rows: a row in the trash table, marked or not,
        // keeps what hangs on its record out of the strays.
        for stray in self.strays.iter() {
            match (stray.sweep)().await {
                Ok(0) => {}
                Ok(removed) => {
                    report.comments_removed += removed;
                    self.announce_from_cleanup(stray.resource);
                }
                Err(err) => {
                    eprintln!(
                        "banto: ごみ箱の掃除: 取り残された {} を片付けられませんでした: {err}",
                        stray.resource
                    );
                    report.failed = true;
                }
            }
        }
        // One row, and only for something new (module doc): rows this run
        // marked, or attachments or comments this run removed.
        if report.expired > 0 || report.attachments_removed > 0 || report.comments_removed > 0 {
            let entry = purge_audit(
                &expired,
                report.attachments_removed,
                report.attachments_pending,
                report.comments_removed,
            );
            banto_server::routes::record_write_as(
                &self.audit,
                None,
                self.origin,
                "purge",
                &entry.entity,
                entry.entity_id.as_deref(),
                Some(entry.detail),
            )
            .await;
        }
        // Attachments that are left are not a failure of this run, but they
        // are work: the file may be free again, or old enough, by the next.
        if !report.failed && report.attachments_pending == 0 {
            self.state.settled.store(left, Ordering::SeqCst);
            work.settled = true;
        }
        report
    }

    /// Step 2 for `rows`. A record whose sweep failed (a database failure;
    /// logged) counts as pending: its row stays marked and the next clean-up
    /// tries again.
    async fn sweep(&self, rows: &[PurgedRow], now: SystemTime) -> SweepPass {
        let mut pass = SweepPass::default();
        for row in rows {
            let mut remaining = 0;
            let mut failed = false;
            let mut unfinished = false;
            for sweep in self.sweeps.iter() {
                match sweep(row.clone(), now).await {
                    Ok(leftovers) => {
                        pass.removed += leftovers.removed;
                        remaining += leftovers.remaining;
                        pass.comments_removed += leftovers.comments_removed;
                        unfinished |= leftovers.unfinished;
                    }
                    Err(err) => {
                        eprintln!(
                            "banto: ごみ箱: {} {} の添付を片付けられませんでした（次の掃除でやり直します）: {err}",
                            row.resource, row.resource_id
                        );
                        failed = true;
                    }
                }
            }
            if unfinished {
                pass.unfinished += 1;
            }
            if failed || remaining > 0 {
                pass.pending += 1;
            } else if !unfinished {
                pass.clean.push(row.id);
            }
        }
        pass
    }

    /// Rows left the list: each resource's screens and the trash screen read
    /// again (design section 5). Nobody listening is not an error.
    fn notify_purged(&self, rows: &[PurgedRow], from_cleanup: bool) {
        let resources: BTreeSet<&str> = rows.iter().map(|row| row.resource.as_str()).collect();
        for resource in resources.into_iter().chain([RESOURCE]) {
            if from_cleanup {
                self.announce_from_cleanup(resource);
            } else {
                self.announce(resource);
            }
        }
    }
}
