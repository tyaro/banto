//! Items resource service (spec §8.2, §10): the domain logic behind the
//! `items` resource, callable directly from tests and from thin
//! `tauri::command` adapters in `src-tauri` alike. Field names on
//! [`ItemInput`] intentionally match the frontend schema
//! (`apps/admin-template/src/lib/banto/setup.ts`'s `itemsSchema`) field for
//! field, so `BantoError::Validation` field errors map back onto the right
//! form inputs.

#[cfg(feature = "postgres")]
use banto_admin_services::trash::{put_on_postgres, take_on_postgres};
use banto_admin_services::trash::{put_on_sqlite, take_on_sqlite, TrashEntry, TrashedRow};
use banto_core::{BantoError, FieldError, ListParams, ListResult};
use banto_server::ServerEvent;
use banto_storage::{ColumnMap, Db};
use serde::{Deserialize, Serialize};
use sqlx::{QueryBuilder, Sqlite};
use tokio::sync::broadcast;

/// A single row of the `items` table, wire-shaped for the frontend
/// (`updatedAt`, matching `apps/admin-template/src/lib/banto/sampleData.ts::Item`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub price: i64,
    pub stock: i64,
    #[sqlx(rename = "updated_at")]
    pub updated_at: String,
    /// Row version for optimistic locking (Issue #638, migration 0011):
    /// 1 on create, +1 on every update (incl. CSV import). A client sends
    /// back the version it read in [`ItemInput::version`] / the delete's
    /// `version`; a mismatch is `BantoError::Conflict`.
    pub version: i64,
}

/// Only fields intentionally approved for audit. When an app adds an item
/// field, decide explicitly whether it belongs here before recording it.
fn item_audit_fields(item: &Item) -> serde_json::Value {
    serde_json::json!({
        "name": item.name,
        "price": item.price,
        "stock": item.stock,
    })
}

/// `detail` of an `items` `update` audit record (Issue #597): `{ name,
/// changes: [{ field, before, after }] }`. Both the REST and the Tauri wiring
/// call this, so the two routes record the same shape (conventions section 1).
/// `items` has no secret column, so nothing is masked; `updatedAt` is a stamp,
/// not a user edit, `version` is the optimistic-lock counter (Issue #638, it
/// changes on every update), and `id` never changes.
pub fn item_update_detail(before: &Item, after: &Item) -> serde_json::Value {
    let changes = banto_admin_services::audit::diff::diff_changes(
        &serde_json::to_value(before).unwrap_or_default(),
        &serde_json::to_value(after).unwrap_or_default(),
        &[],
        &["id", "updatedAt", "version"],
    );
    serde_json::json!({ "name": after.name, "changes": changes })
}

/// Snapshot fields for create/delete use the same bounded change shape as an
/// update. The generated id and timestamp are not business values.
pub fn item_create_detail(item: &Item) -> serde_json::Value {
    let changes = banto_admin_services::audit::diff::diff_changes(
        &serde_json::json!({}),
        &item_audit_fields(item),
        &[],
        &[],
    );
    serde_json::json!({ "name": item.name, "changes": changes })
}

pub fn item_delete_detail(item: &Item, sweep: Option<serde_json::Value>) -> serde_json::Value {
    let changes = banto_admin_services::audit::diff::diff_changes(
        &item_audit_fields(item),
        &serde_json::json!({}),
        &[],
        &[],
    );
    let mut detail = serde_json::json!({ "name": item.name, "changes": changes });
    // sweep_item_attachments currently returns only attachmentsRemoved. Keep
    // this field explicit so future sweep metadata needs an audit review.
    // (`commentsRemoved` is added by `comment_wiring::sweep_items_comments`.)
    if let Some(count) = sweep.and_then(|s| s.get("attachmentsRemoved").cloned()) {
        detail["attachmentsRemoved"] = count;
    }
    detail
}

/// Create/update payload. Field names match the frontend form schema's
/// field names exactly (`name`, `price`, `stock`) so that
/// `BantoError::Validation`'s per-field messages land on the right inputs.
///
/// `version` (Issue #638) is the optimistic-lock check for an update: the
/// [`Item::version`] the client last read. `Some` and different from the
/// stored one -> `BantoError::Conflict`; absent / `null` -> the old
/// last-write-wins overwrite. `create` ignores it (a new row starts at 1).
#[derive(Debug, Clone, Deserialize)]
pub struct ItemInput {
    pub name: String,
    pub price: i64,
    pub stock: i64,
    #[serde(default)]
    pub version: Option<i64>,
}

const MAX_NAME_LEN: usize = 40;
const MIN_PRICE: i64 = 0;
const MAX_PRICE: i64 = 99_999;
const MIN_STOCK: i64 = 0;

fn required_message() -> String {
    "必須項目です".to_string()
}

fn min_message(min: i64) -> String {
    format!("{min}以上で入力してください")
}

fn max_message(max: i64) -> String {
    format!("{max}以下で入力してください")
}

fn max_length_message(max: usize) -> String {
    format!("{max}文字以内で入力してください")
}

/// Validate an [`ItemInput`] against the same rules as the frontend schema
/// (spec §7.2): `name` trimmed non-empty, <= 40 chars; `price` in
/// `0..=99999`; `stock` >= 0. Returns every violation (not just the first),
/// mirroring `validateAll` in `@banto/forms`.
fn validate_item_input(input: &ItemInput) -> Result<(), BantoError> {
    let errors = item_field_errors(&input.name, input.price, input.stock);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(BantoError::Validation {
            field_errors: errors,
        })
    }
}

/// The rules of [`validate_item_input`] on the three values, as the list of
/// violations (empty = valid). The one place the rules live: a single
/// create/update checks its input with it, a bulk update
/// ([`ItemsService::bulk_update`]) each row as it would be after the change.
fn item_field_errors(name: &str, price: i64, stock: i64) -> Vec<FieldError> {
    let mut errors: Vec<FieldError> = Vec::new();

    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        errors.push(FieldError {
            field: "name".to_string(),
            message: required_message(),
        });
    } else if trimmed_name.chars().count() > MAX_NAME_LEN {
        errors.push(FieldError {
            field: "name".to_string(),
            message: max_length_message(MAX_NAME_LEN),
        });
    }

    if price < MIN_PRICE {
        errors.push(FieldError {
            field: "price".to_string(),
            message: min_message(MIN_PRICE),
        });
    } else if price > MAX_PRICE {
        errors.push(FieldError {
            field: "price".to_string(),
            message: max_message(MAX_PRICE),
        });
    }

    if stock < MIN_STOCK {
        errors.push(FieldError {
            field: "stock".to_string(),
            message: min_message(MIN_STOCK),
        });
    }

    errors
}

/// One row of a CSV/UI bulk import (spec M15, `docs/roadmap.md`): shaped
/// like [`ItemInput`] plus an optional `id` that selects UPDATE vs INSERT
/// (spec: "id あり→UPDATE / なし→INSERT"). Field names mirror `ItemInput`'s
/// (camelCase over the wire) so the frontend's CSV-to-row mapping can reuse
/// the same column names as the create/update form.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemImportRow {
    pub id: Option<i64>,
    pub name: String,
    pub price: i64,
    pub stock: i64,
}

/// One row-level failure from [`ItemsService::import`] (spec M15). `row` is
/// the 0-based index into the request's `Vec<ItemImportRow>` - NOT a
/// database id, since a row can fail before it ever reaches the DB (e.g. a
/// validation error) - so the frontend's preview screen can point back at
/// the exact input row that needs fixing.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRowError {
    pub row: usize,
    pub message: String,
}

/// Outcome of [`ItemsService::import`] (spec M15). `errors` non-empty means
/// the whole import was rolled back (see that method's doc comment for why
/// this is all-or-nothing) - `created`/`updated` are then always `0`, never
/// a partial count.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub created: usize,
    pub updated: usize,
    pub errors: Vec<ImportRowError>,
}

/// Upper bound on rows accepted by a single [`ItemsService::import`] call
/// (spec M15): the whole request runs as one transaction, so this keeps a
/// runaway file from holding a single DB lock/transaction open over an
/// unbounded number of rows. `pub(crate)` so the REST layer can size the
/// import route's `DefaultBodyLimit` off the same single source of truth
/// (spec M14-review M-14; see `rest::items::items_write_router`).
pub(crate) const MAX_IMPORT_ROWS: usize = 10_000;

/// Upper bound on rows removed by a single [`ItemsService::bulk_delete`] call
/// (Issue #713): the whole request is one transaction, and a destructive
/// request stays small enough to review in the audit log. Applies to the
/// number of ids. Smaller than
/// [`MAX_IMPORT_ROWS`] on purpose: an import can be re-run, a delete cannot.
pub const MAX_BULK_DELETE_ROWS: usize = 1_000;

/// How many ids one `IN (...)` list of [`ItemsService::bulk_delete`] carries
/// (well under SQLite's bind-parameter limit).
const BULK_DELETE_CHUNK: usize = 500;

/// How many deleted ids the audit detail of a bulk delete lists
/// ([`item_bulk_delete_detail`]); the rest is only counted.
const BULK_DELETE_AUDIT_IDS: usize = 100;

/// One row of an id-based bulk delete (Issue #713). `version` is the same
/// optimistic-lock check as [`ItemsService::delete_returning_previous`]'s:
/// `None` skips the check for that row.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BulkDeleteItem {
    pub id: i64,
    #[serde(default)]
    pub version: Option<i64>,
}

/// What [`ItemsService::bulk_delete`] removes (Issue #713). The wire shape
/// (`kind: "ids"`) mirrors `DeleteManyTarget` in
/// `packages/admin-core/src/provider.ts`.
///
/// - `Ids`: exactly these rows, each checked against its `version`.
///
/// There is deliberately no "everything the filters match" target: a
/// confirmed count cannot tell that one row left the filter and another
/// entered it. A caller deleting a whole filtered result lists the rows with
/// `list` first and sends their ids and versions here.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BulkDeleteTarget {
    Ids { items: Vec<BulkDeleteItem> },
}

/// Wire result of a bulk delete (`{ deleted }`), the same on REST and Tauri.
///
/// `trashIds` (Issue #1361) is there only when the service keeps deleted rows
/// in the trash ([`ItemsService::with_trash`]): one trash id per deleted row,
/// in the order the request named the rows - what [`ItemsService::restore`]
/// takes. A client that does not know the field ignores it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkDeleteResult {
    pub deleted: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trash_ids: Option<Vec<i64>>,
}

impl From<&BulkDeleted> for BulkDeleteResult {
    fn from(deleted: &BulkDeleted) -> Self {
        Self {
            deleted: deleted.ids.len(),
            trash_ids: deleted.trash_ids.clone(),
        }
    }
}

/// What [`ItemsService::delete_as`] removed: the row as it was, and the id of
/// its copy in the trash (`None` when the service does not use the trash).
#[derive(Debug, Clone, PartialEq)]
pub struct DeletedItem {
    pub item: Item,
    pub trash_id: Option<i64>,
}

/// What [`ItemsService::bulk_delete_as`] removed: the row ids, and the ids of
/// their copies in the trash (`None` when the service does not use the
/// trash). Both in the order the request named the rows.
#[derive(Debug, Clone, PartialEq)]
pub struct BulkDeleted {
    pub ids: Vec<i64>,
    pub trash_ids: Option<Vec<i64>>,
}

/// Wire result of a single delete on Tauri (`{ trashId }`, Issue #1361); REST
/// answers `204` and carries the same number in the header
/// [`crate::trash_wiring::TRASH_ID_HEADER`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    pub trash_id: i64,
}

/// Upper bound on rows named by a single [`ItemsService::bulk_update`] call
/// (Issue #1362, `docs/design/bulk-edit-design.md` B3): one transaction and
/// one audit row a changed row. The same number as [`MAX_BULK_DELETE_ROWS`].
pub const MAX_BULK_UPDATE_ROWS: usize = 1_000;

/// One row of a bulk update (Issue #1362). Unlike [`BulkDeleteItem`] the
/// `version` is **required**: a new route does not bring the last-write-wins
/// overwrite along (design B4).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BulkUpdateItem {
    pub id: i64,
    pub version: i64,
}

/// A field of [`ItemBulkChanges`] that is in the request. `null` is not a
/// value of `T`, so it is an error rather than "leave it alone" (which a
/// plain `Option<T>` with `default` would make of it).
///
/// A field that may be emptied is `Option<Option<T>>` with this same
/// function: absent = `None` (leave it), `null` = `Some(None)` (empty it).
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// The fields a bulk update may set (Issue #1362, design B6: price and
/// stock, not the name), each to ONE value for every row. Only a field that
/// is in the request changes; an unknown field - `name`, `id`, a typo - is
/// refused (`deny_unknown_fields`), so what a screen sends cannot widen it.
/// Both are required columns, so `null` is refused too (see [`present`]).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemBulkChanges {
    #[serde(default, deserialize_with = "present")]
    pub price: Option<i64>,
    #[serde(default, deserialize_with = "present")]
    pub stock: Option<i64>,
}

impl ItemBulkChanges {
    fn is_empty(&self) -> bool {
        self.price.is_none() && self.stock.is_none()
    }

    /// Whether the request sets `field` (a name [`item_field_errors`] uses).
    fn sets(&self, field: &str) -> bool {
        match field {
            "price" => self.price.is_some(),
            "stock" => self.stock.is_some(),
            _ => false,
        }
    }

    /// `(price, stock)` of `row` after the change.
    fn applied_to(&self, row: &Item) -> (i64, i64) {
        (
            self.price.unwrap_or(row.price),
            self.stock.unwrap_or(row.stock),
        )
    }
}

/// Body of a bulk update (Issue #1362), the same on REST
/// (`POST /api/items/bulk-update`) and Tauri (`items_bulk_update`):
/// `{ "kind": "ids", "items": [{ "id", "version" }], "changes": { .. } }`.
/// `kind` mirrors [`BulkDeleteTarget`]; there is no "everything the filters
/// match" kind for the same reason.
///
/// Both wirings hand the raw JSON to [`BulkUpdateRequest::from_value`], so a
/// body of the wrong shape is the same `BadRequest` on both.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum BulkUpdateRequest {
    Ids {
        items: Vec<BulkUpdateItem>,
        changes: ItemBulkChanges,
    },
}

impl BulkUpdateRequest {
    /// Read a request body. Anything that is not the shape above - an
    /// unknown field anywhere, a missing `version`, a `null` value, another
    /// `kind` - is a `BadRequest` (400), not the transport's own rejection.
    pub fn from_value(body: serde_json::Value) -> Result<Self, BantoError> {
        serde_json::from_value(body)
            .map_err(|err| BantoError::BadRequest(format!("一括更新の要求を読めません: {err}")))
    }
}

/// Wire result of a bulk update (`{ updated, unchanged }`), the same on REST
/// and Tauri: the rows that were written, and the rows that already had the
/// values and were left alone.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BulkUpdateResult {
    pub updated: usize,
    pub unchanged: usize,
}

impl From<&BulkUpdated> for BulkUpdateResult {
    fn from(updated: &BulkUpdated) -> Self {
        Self {
            updated: updated.changed.len(),
            unchanged: updated.unchanged,
        }
    }
}

/// What [`ItemsService::bulk_update`] did: each written row as
/// `(before, after)` in the order of the ids, and how many rows it left
/// alone because they already had the values.
#[derive(Debug, Clone, PartialEq)]
pub struct BulkUpdated {
    pub changed: Vec<(Item, Item)>,
    pub unchanged: usize,
}

/// The audit rows of one bulk update (Issue #1362, design §5), as
/// `routes::record_writes` / `record_writes_as` take them: for each row that
/// was **written** its id and the `detail` of a single update
/// ([`item_update_detail`], so the values are handled by the same function)
/// plus `bulk: { id, count }`. `bulk.id` is one random id shared by the rows
/// of this request, `bulk.count` the number of rows the request wrote (= the
/// number of rows carrying that id when none was lost). A row that was left
/// alone gets no audit row. Both wirings call this, so REST and Tauri record
/// the same shape (conventions section 1).
pub fn item_bulk_update_audit_rows(
    updated: &BulkUpdated,
) -> Vec<(String, Option<serde_json::Value>)> {
    let bulk = serde_json::json!({
        "id": uuid::Uuid::new_v4().to_string(),
        "count": updated.changed.len(),
    });
    updated
        .changed
        .iter()
        .map(|(before, after)| {
            let mut detail = item_update_detail(before, after);
            detail["bulk"] = bulk.clone();
            (after.id.to_string(), Some(detail))
        })
        .collect()
}

/// Upper bound on rows one [`ItemsService::restore`] call puts back (design
/// §12): one transaction, like [`MAX_BULK_DELETE_ROWS`].
pub const MAX_RESTORE_ROWS: usize = 1_000;

/// Body of a restore request (`{ trashIds }`), the same on REST and Tauri.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreRequest {
    pub trash_ids: Vec<i64>,
}

/// Wire result of a restore (`{ restored }`), the same on REST and Tauri.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RestoreResult {
    pub restored: usize,
}

/// Audit `detail` of one restore (Issue #1361; one entry per request,
/// `action: "restore"`). `restored` is what [`ItemsService::restore`]
/// returned.
///
/// `count`, and `ids`: the **row** ids put back (not the trash ids - a trash
/// id names one deletion and is gone after the restore, while the row id is
/// what the rest of the audit log calls the record), at most
/// [`BULK_DELETE_AUDIT_IDS`] of them; `idsTruncated: true` when there were
/// more. Nothing of the rows' values: the copy never leaves the service.
pub fn item_restore_detail(restored: &[Item]) -> serde_json::Value {
    let listed: Vec<i64> = restored
        .iter()
        .take(BULK_DELETE_AUDIT_IDS)
        .map(|item| item.id)
        .collect();
    let mut detail = serde_json::json!({ "count": restored.len(), "ids": listed });
    if listed.len() < restored.len() {
        detail["idsTruncated"] = serde_json::Value::Bool(true);
    }
    detail
}

/// `entity_id` of a restore's audit entry: the row id when the request put
/// back exactly one row, so the entry shows up in that record's history like
/// its `delete` does; none for several rows, like a `bulk_delete`.
pub fn item_restore_entity_id(restored: &[Item]) -> Option<String> {
    match restored {
        [item] => Some(item.id.to_string()),
        _ => None,
    }
}

/// Audit `detail` of one bulk delete (Issue #713; one entry per request,
/// `action: "bulk_delete"`, no `entity_id`). `deleted` is what
/// [`ItemsService::bulk_delete`] returned.
///
/// - `mode` (`"ids"`) and `count` are always there.
/// - `ids`: the deleted ids, at most [`BULK_DELETE_AUDIT_IDS`] of them;
///   `idsTruncated: true` when there were more.
/// - `attachmentsRemoved` as in [`item_delete_detail`] (never there when the
///   rows went to the trash: their attachments stay until the purge).
///
/// The row values are not snapshotted (unlike a single delete's `changes`):
/// up to [`MAX_BULK_DELETE_ROWS`] rows would not fit one audit row.
pub fn item_bulk_delete_detail(
    target: &BulkDeleteTarget,
    deleted: &[i64],
    sweep: Option<serde_json::Value>,
) -> serde_json::Value {
    let listed = &deleted[..deleted.len().min(BULK_DELETE_AUDIT_IDS)];
    let mut detail = serde_json::json!({ "count": deleted.len(), "ids": listed });
    if listed.len() < deleted.len() {
        detail["idsTruncated"] = serde_json::Value::Bool(true);
    }
    let BulkDeleteTarget::Ids { .. } = target;
    detail["mode"] = "ids".into();
    if let Some(count) = sweep.and_then(|s| s.get("attachmentsRemoved").cloned()) {
        detail["attachmentsRemoved"] = count;
    }
    detail
}

/// Format every field violation on one import row into a single
/// human-readable string (`ImportRowError::message` is one `String`, not a
/// `Vec<FieldError>`, since the import preview shows one line per row).
fn format_field_errors(field_errors: &[FieldError]) -> String {
    field_errors
        .iter()
        .map(|e| format!("{}: {}", e.field, e.message))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Column whitelist for [`ItemsService::list`] (conventions §6). `name` is the
/// one text column the quick search (`ListParams::search`, Issue #555) looks
/// in: `updatedAt` is stored as text but is a date column, like its grid
/// column (`filterType: date`), so the client search skips it too.
///
/// `name` is folded (#1357): a half-width kana, hiragana or full-width letter
/// term finds the same rows. The grid column (`searchFold`) and the demo's
/// seed (`foldedFields`) say the same.
fn column_map() -> ColumnMap {
    ColumnMap::new()
        .column("id", "id")
        .folded_text_column("name", "name")
        .column("price", "price")
        .column("stock", "stock")
        .column("updatedAt", "updated_at")
}

/// The resource's name: the `entity` of its audit rows, the `resource` of its
/// events and of its rows in the trash.
pub const RESOURCE: &str = "items";

/// The `SET version = ...` expression of every update (Issue #638): +1, but
/// back to 1 at `i64::MAX` instead of overflowing (PostgreSQL BIGINT would
/// raise, SQLite would turn the value into a REAL that no longer decodes into
/// `i64`). Wrapping is harmless in practice: a client would have to hold a
/// version read 2^63 updates ago.
const VERSION_BUMP: &str = "CASE WHEN version < 9223372036854775807 THEN version + 1 ELSE 1 END";

/// The conflict message (Issue #638). The client shows its own text; this is
/// the fallback `ProviderError.message`.
const CONFLICT_MESSAGE: &str = "他の人が先にこのレコードを変更しました";

/// Optimistic-lock check (Issue #638): `expected` is the version the client
/// read (`None` = no check, the old overwrite). Any other value than the
/// stored one - including 0, a negative or a future version - is a
/// `Conflict` carrying the current row, so the client can show what changed.
fn check_version(expected: Option<i64>, current: &Item) -> Result<(), BantoError> {
    match expected {
        Some(version) if version != current.version => Err(BantoError::Conflict {
            message: CONFLICT_MESSAGE.to_string(),
            current: serde_json::to_value(current).ok(),
        }),
        _ => Ok(()),
    }
}

/// "Today" as the **local** date of the machine running the app process,
/// rendered `YYYY-MM-DD`; stamped into `items.updated_at` by
/// `create`/`update`/`import` (bound as a parameter, never interpolated).
///
/// This intentionally CHANGES the previous behavior (it is not
/// byte-for-byte compatible with the old SQL expressions): `items.updated_at`
/// used to be written by the database (`date('now')` = the UTC date on
/// SQLite, `CURRENT_DATE::text` = the DB server's time zone on PostgreSQL),
/// so a row saved between 00:00 and 09:00 JST carried the previous day's
/// date and fell outside a period filter built from the picker's "today"
/// (the local date). Computing the date in Rust makes both backends agree
/// and match the picker. The stored shape is unchanged (a bare `YYYY-MM-DD`
/// TEXT, not `Dialect::now_expr()`'s datetime). Existing rows are not
/// rewritten.
fn local_today() -> String {
    chrono::Local::now()
        .date_naive()
        .format("%Y-%m-%d")
        .to_string()
}

/// The conflict of an id-based bulk delete that names a row which is gone
/// (Issue #713): somebody else deleted it first, so the selection the user
/// confirmed no longer exists. No `current` (there is no row to show).
const BULK_MISSING_MESSAGE: &str = "削除対象の一部が既に削除されています";

/// The conflict of a bulk update that names a row which is gone (Issue
/// #1362): deleted for good or in the trash. Like [`BULK_MISSING_MESSAGE`]
/// it is a `Conflict` without `current` - the selection the user confirmed
/// no longer exists, which is what a stale version says too.
const BULK_UPDATE_MISSING_MESSAGE: &str = "更新対象の一部が既に削除されています";

/// The ids of a bulk request in the order their rows are locked: ascending.
/// Every bulk operation on `items` locks in this one order, so two of them
/// naming the same rows wait for each other in a line instead of each
/// holding a row the other wants (a deadlock on PostgreSQL, which ends one
/// of the two with an error).
fn ids_in_lock_order(ids: impl Iterator<Item = i64>) -> Vec<i64> {
    let mut ids: Vec<i64> = ids.collect();
    ids.sort_unstable();
    ids
}

/// Read - and, on PostgreSQL, lock (`$lock` = `" FOR UPDATE"`) - the rows of
/// `$ids` inside `$tx`, expanded once per backend like the transaction
/// bodies below. `$ids` must come from [`ids_in_lock_order`]: the chunks
/// follow it and `ORDER BY id` makes each statement take its locks in the
/// same order (without it the order is whatever the plan reads first). An id
/// with no row is simply not in the answer, which is sorted by id.
macro_rules! lock_items_by_id {
    ($tx:expr, $db:ty, $lock:expr, $ids:expr) => {{
        let ids: &[i64] = $ids;
        let mut rows: Vec<Item> = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(BULK_DELETE_CHUNK) {
            let mut select: QueryBuilder<$db> = QueryBuilder::new(
                "SELECT id, name, price, stock, updated_at, version FROM items WHERE id IN (",
            );
            {
                let mut list = select.separated(", ");
                for id in chunk {
                    list.push_bind(*id);
                }
            }
            select.push(") ORDER BY id").push($lock);
            rows.extend(
                select
                    .build_query_as::<Item>()
                    .fetch_all(&mut *$tx)
                    .await
                    .map_err(banto_storage::storage_error)?,
            );
        }
        rows
    }};
}

/// The conflict of a restore whose row cannot go back because its id or a
/// unique value is taken (design §4.3). A fixed sentence: the database's own
/// text would quote the value.
const RESTORE_CONFLICT_MESSAGE: &str = "同じ値の行があるので戻せません";

/// The copy of a deleted row as the trash keeps it: the wire shape of
/// [`Item`], which [`item_from_trash`] reads back.
fn trash_entry(item: &Item) -> Result<TrashEntry, BantoError> {
    // The error is dropped: it is a library's text about the row.
    let snapshot = serde_json::to_value(item)
        .map_err(|_| BantoError::Storage(format!("items: row {} cannot be copied", item.id)))?;
    Ok(TrashEntry {
        resource_id: item.id.to_string(),
        title: item.name.clone(),
        snapshot,
    })
}

/// The row a trash copy describes. A copy that is not today's [`Item`] (a
/// field was renamed, removed or added since the delete) is a `Validation`
/// error (422) naming only the trash id, and the caller's rollback leaves the
/// copy in the trash.
///
/// `deny_unknown_fields` on [`Item`] is part of this: without it the value of
/// a removed field, or of a renamed `Option` field, would be dropped and the
/// restore would still succeed.
fn item_from_trash(row: TrashedRow) -> Result<Item, BantoError> {
    // The parse error is dropped: it quotes the copy.
    match serde_json::from_value::<Item>(row.snapshot) {
        Ok(item) if item.id.to_string() == row.resource_id => Ok(item),
        _ => Err(BantoError::Validation {
            field_errors: vec![FieldError {
                field: "trashIds".to_string(),
                message: format!(
                    "ごみ箱の行 {} は今の項目の形に合わないので戻せません",
                    row.id
                ),
            }],
        }),
    }
}

/// Transaction body of [`ItemsService::bulk_delete`], expanded once per
/// backend (the `QueryBuilder`/`list_query` types are per-backend, like
/// [`ItemsService::list`]). Every early `return Err(..)` drops the
/// transaction, which rolls it back: nothing is deleted unless the commit at
/// the end runs.
macro_rules! bulk_delete_in_tx {
    ($pool:expr, $begin:expr, $db:ty, $lock:expr, $target:expr, $trash:expr, $put:path, $deleted_by:expr) => {{
        let mut tx = $pool
            .begin_with($begin)
            .await
            .map_err(banto_storage::storage_error)?;
        let BulkDeleteTarget::Ids { items } = $target;
        // Read (and, on PostgreSQL, lock) every row first, in the order of
        // the ids, so one stale or missing row refuses the whole request.
        // The rows as read under the lock are what goes to the trash.
        let order = ids_in_lock_order(items.iter().map(|entry| entry.id));
        let locked: std::collections::HashMap<i64, Item> =
            lock_items_by_id!(tx, $db, $lock, &order)
                .into_iter()
                .map(|row| (row.id, row))
                .collect();
        let deleted: Vec<i64> = {
            for entry in items {
                let Some(row) = locked.get(&entry.id) else {
                    return Err(BantoError::Conflict {
                        message: BULK_MISSING_MESSAGE.to_string(),
                        current: None,
                    });
                };
                check_version(entry.version, row)?;
            }
            let mut removed: u64 = 0;
            for chunk in items.chunks(BULK_DELETE_CHUNK) {
                let mut delete: QueryBuilder<$db> =
                    QueryBuilder::new("DELETE FROM items WHERE id IN (");
                {
                    let mut ids = delete.separated(", ");
                    for entry in chunk {
                        ids.push_bind(entry.id);
                    }
                }
                delete.push(")");
                removed += delete
                    .build()
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?
                    .rows_affected();
            }
            if removed != items.len() as u64 {
                // Unreachable while the rows are locked; never commit a
                // delete that is not the one that was checked.
                return Err(BantoError::Storage(format!(
                    "bulk delete removed {removed} of {} rows",
                    items.len()
                )));
            }
            items.iter().map(|entry| entry.id).collect()
        };
        let trash_ids = if $trash {
            let mut entries = Vec::with_capacity(deleted.len());
            for id in &deleted {
                let Some(row) = locked.get(id) else {
                    return Err(BantoError::Storage(format!(
                        "bulk delete: row {id} was not read"
                    )));
                };
                entries.push(trash_entry(row)?);
            }
            Some($put(&mut *tx, RESOURCE, $deleted_by, &entries).await?)
        } else {
            None
        };
        tx.commit().await.map_err(banto_storage::storage_error)?;
        BulkDeleted {
            ids: deleted,
            trash_ids,
        }
    }};
}

/// Transaction body of [`ItemsService::bulk_update`], expanded once per
/// backend like [`bulk_delete_in_tx`]. `$items` is the request's rows sorted
/// by id. Every early `return Err(..)` / `?` drops the transaction, which
/// rolls it back: no row is written unless the commit at the end runs.
macro_rules! bulk_update_in_tx {
    ($pool:expr, $begin:expr, $db:ty, $lock:expr, $items:expr, $changes:expr, $today:expr) => {{
        let items: &[&BulkUpdateItem] = $items;
        let changes: &ItemBulkChanges = $changes;
        let mut tx = $pool
            .begin_with($begin)
            .await
            .map_err(banto_storage::storage_error)?;
        let order: Vec<i64> = items.iter().map(|entry| entry.id).collect();
        let locked = lock_items_by_id!(tx, $db, $lock, &order);
        // 1. Every row is there and at the version the client read.
        let mut rows = locked.iter();
        let mut current: Vec<&Item> = Vec::with_capacity(items.len());
        for entry in items {
            // Both are sorted by id, so the rows line up unless one is gone.
            match rows.next() {
                Some(row) if row.id == entry.id => {
                    check_version(Some(entry.version), row)?;
                    current.push(row);
                }
                _ => {
                    return Err(BantoError::Conflict {
                        message: BULK_UPDATE_MISSING_MESSAGE.to_string(),
                        current: None,
                    })
                }
            }
        }
        // 2. Every row passes the rules of a single update as it would be
        //    after the change - also a row that is left alone.
        let mut to_write: Vec<i64> = Vec::new();
        for row in &current {
            let (price, stock) = changes.applied_to(row);
            let errors = item_field_errors(&row.name, price, stock);
            if !errors.is_empty() {
                return Err(bulk_update_validation_error(row.id, changes, errors));
            }
            if (price, stock) != (row.price, row.stock) {
                to_write.push(row.id);
            }
        }
        // 3. Write the rows that change - and only the fields of `changes`.
        let mut written: std::collections::HashMap<i64, Item> =
            std::collections::HashMap::with_capacity(to_write.len());
        for chunk in to_write.chunks(BULK_DELETE_CHUNK) {
            let mut update: QueryBuilder<$db> = QueryBuilder::new("UPDATE items SET ");
            if let Some(price) = changes.price {
                update.push("price = ").push_bind(price).push(", ");
            }
            if let Some(stock) = changes.stock {
                update.push("stock = ").push_bind(stock).push(", ");
            }
            update
                .push("updated_at = ")
                .push_bind($today.clone())
                .push(", version = ")
                .push(VERSION_BUMP)
                .push(" WHERE id IN (");
            {
                let mut list = update.separated(", ");
                for id in chunk {
                    list.push_bind(*id);
                }
            }
            update.push(") RETURNING id, name, price, stock, updated_at, version");
            let after: Vec<Item> = update
                .build_query_as::<Item>()
                .fetch_all(&mut *tx)
                .await
                .map_err(banto_storage::storage_error)?;
            written.extend(after.into_iter().map(|row| (row.id, row)));
        }
        let mut changed: Vec<(Item, Item)> = Vec::with_capacity(to_write.len());
        for row in &current {
            if to_write.binary_search(&row.id).is_err() {
                continue;
            }
            let Some(after) = written.remove(&row.id) else {
                // Unreachable while the rows are locked; never commit an
                // update that is not the one that was checked.
                return Err(BantoError::Storage(format!(
                    "bulk update: row {} was not written",
                    row.id
                )));
            };
            changed.push(((*row).clone(), after));
        }
        if !written.is_empty() {
            return Err(BantoError::Storage(format!(
                "bulk update wrote {} rows it did not check",
                written.len()
            )));
        }
        let unchanged = current.len() - changed.len();
        if !changed.is_empty() {
            tx.commit().await.map_err(banto_storage::storage_error)?;
        }
        BulkUpdated { changed, unchanged }
    }};
}

/// The `Validation` error of a bulk update whose row `id` would break a rule
/// (design §4). A violation on a field the request sets is the request's own
/// (the same for every row) and goes back as that field's error, like a
/// single update's. A row that breaks a rule on a field the request does not
/// touch (it was like that before) cannot be fixed in the request: the error
/// is on `items` and names the row.
fn bulk_update_validation_error(
    id: i64,
    changes: &ItemBulkChanges,
    errors: Vec<FieldError>,
) -> BantoError {
    let (own, other): (Vec<FieldError>, Vec<FieldError>) = errors
        .into_iter()
        .partition(|error| changes.sets(&error.field));
    let field_errors = if own.is_empty() {
        vec![FieldError {
            field: "items".to_string(),
            message: format!("行 {id}: {}", format_field_errors(&other)),
        }]
    } else {
        own
    };
    BantoError::Validation { field_errors }
}

/// Transaction body of [`ItemsService::restore`], expanded once per backend
/// (the `take` function is per-backend). Every early `return Err(..)` / `?`
/// drops the transaction, which rolls it back: the copies stay in the trash
/// and no row is inserted unless the commit at the end runs.
macro_rules! restore_in_tx {
    ($pool:expr, $begin:expr, $take:path, $sql:expr, $trash_ids:expr) => {{
        let mut tx = $pool
            .begin_with($begin)
            .await
            .map_err(banto_storage::storage_error)?;
        let rows = $take(&mut *tx, RESOURCE, $trash_ids).await?;
        let mut restored = Vec::with_capacity(rows.len());
        for row in rows {
            let item = item_from_trash(row)?;
            sqlx::query(sqlx::AssertSqlSafe($sql.as_str()))
                .bind(item.id)
                .bind(&item.name)
                .bind(item.price)
                .bind(item.stock)
                .bind(&item.updated_at)
                .bind(item.version)
                .execute(&mut *tx)
                .await
                .map_err(|err| {
                    if banto_storage::is_unique_violation(&err) {
                        BantoError::Conflict {
                            message: RESTORE_CONFLICT_MESSAGE.to_string(),
                            current: None,
                        }
                    } else {
                        banto_storage::storage_error(err)
                    }
                })?;
            restored.push(item);
        }
        tx.commit().await.map_err(banto_storage::storage_error)?;
        restored
    }};
}

/// Service layer for the `items` resource (spec §10): the same methods a
/// REST handler would call in M6. No `tauri` dependency, so it is testable
/// in a plain `cargo test`.
///
/// `Clone` is cheap: `Db` (an `Arc`-backed connection handle) and
/// `broadcast::Sender` are both cheap to clone, so the REST layer (`rest.rs`)
/// can capture an owned `ItemsService` in each route closure without wrapping
/// it itself.
#[derive(Clone)]
pub struct ItemsService {
    db: Db,
    events: Option<broadcast::Sender<ServerEvent>>,
    /// Source of the `updated_at` date (`YYYY-MM-DD`); [`local_today`] by
    /// default, replaceable via [`ItemsService::with_today`] so tests can pin it.
    today: fn() -> String,
    /// See [`ItemsService::with_max_rows`]; `None` = no cap.
    max_rows: Option<u64>,
    /// See [`ItemsService::with_trash`].
    trash: bool,
}

impl ItemsService {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            events: None,
            today: local_today,
            max_rows: None,
            trash: false,
        }
    }

    /// Keep deleted rows in the trash (Issue #1361, `banto_admin_services::trash`;
    /// off by default): a delete - single or bulk - puts the copy of each row
    /// it removed into the `trash` table in the same transaction and returns
    /// the trash ids, which [`ItemsService::restore`] takes. Without this a
    /// delete removes the row for good, as it always did.
    ///
    /// The wiring reads [`ItemsService::uses_trash`] to leave the record's
    /// attachments alone while the row can still come back.
    pub fn with_trash(mut self) -> Self {
        self.trash = true;
        self
    }

    /// Whether deleted rows go to the trash ([`ItemsService::with_trash`]).
    pub fn uses_trash(&self) -> bool {
        self.trash
    }

    /// Replace the "today" source used to stamp `updated_at` (tests pin a
    /// fixed date with this; production keeps the local date).
    pub fn with_today(mut self, today: fn() -> String) -> Self {
        self.today = today;
        self
    }

    /// Cap the number of rows one [`ItemsService::list`] request may return
    /// (Issue #1324; off by default). A request without `pagination` or with a
    /// larger `limit` is a `BadRequest` (see `ColumnMap::max_rows`). The
    /// template's screens read up to 20,000 rows at once, so keep it at or
    /// above that when using them.
    pub fn with_max_rows(mut self, max: u64) -> Self {
        self.max_rows = Some(max);
        self
    }
    // [scaffold:comments] begin
    /// The database and the event sender, for what hangs on a deleted item
    /// and goes with it (`comment_wiring::sweep_items_comments`).
    pub fn db(&self) -> &Db {
        &self.db
    }

    pub fn events(&self) -> Option<&broadcast::Sender<ServerEvent>> {
        self.events.as_ref()
    }
    // [scaffold:comments] end

    /// Attach an event sender: `create`/`update`/`delete` will emit
    /// `ServerEvent::ResourceChanged { resource: "items" }` after their SQL
    /// commits successfully (spec §3.5). Builder-style so callers can write
    /// `ItemsService::new(pool).with_events(tx)`.
    pub fn with_events(mut self, events: broadcast::Sender<ServerEvent>) -> Self {
        self.events = Some(events);
        self
    }

    /// Broadcast a `resource_changed` event for `items`, if an event sender
    /// is attached. Receivers being absent (`send` returning `Err`, e.g. no
    /// browser currently connected) is not an error.
    fn notify_changed(&self) {
        if let Some(tx) = &self.events {
            let _ = tx.send(ServerEvent::ResourceChanged {
                resource: RESOURCE.to_string(),
            });
        }
    }

    /// [`ItemsService::notify_changed`], plus the same event for the trash
    /// (`resource: "trash"`): a row went in or came out, so a trash list that
    /// is open elsewhere reads again.
    fn notify_changed_with_trash(&self) {
        self.notify_changed();
        if let Some(tx) = &self.events {
            let _ = tx.send(ServerEvent::ResourceChanged {
                resource: banto_admin_services::trash::RESOURCE.to_string(),
            });
        }
    }

    pub async fn list(&self, params: ListParams) -> Result<ListResult<Item>, BantoError> {
        let mut columns = column_map();
        if let Some(max) = self.max_rows {
            columns = columns.max_rows(max);
        }
        const SELECT_ROWS: &str = "SELECT id, name, price, stock, updated_at, version FROM items";
        const SELECT_COUNT: &str = "SELECT COUNT(*) FROM items";

        // `QueryBuilder`/`list_query` are per-backend (the module is
        // monomorphized per dialect via macro), so the list path dispatches on
        // the backend and routes through the matching `list_query::{sqlite,
        // postgres}` module - each one's `push_bind` handles that backend's
        // placeholder syntax (conventions §6 "SQL 列はホワイトリスト経由のみ").
        match &self.db {
            Db::Sqlite(pool) => {
                let mut rows_builder: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_ROWS);
                banto_storage::list_query::sqlite::apply_list_params(
                    &mut rows_builder,
                    &columns,
                    &params,
                )?;
                let rows: Vec<Item> = rows_builder
                    .build_query_as::<Item>()
                    .fetch_all(pool)
                    .await
                    .map_err(banto_storage::storage_error)?;

                let mut count_builder: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_COUNT);
                banto_storage::list_query::sqlite::append_list_where(
                    &mut count_builder,
                    &columns,
                    &params,
                )?;
                let total_count: i64 = count_builder
                    .build_query_scalar()
                    .fetch_one(pool)
                    .await
                    .map_err(banto_storage::storage_error)?;

                Ok(ListResult {
                    rows,
                    total_count: total_count as u64,
                })
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut rows_builder: QueryBuilder<sqlx::Postgres> = QueryBuilder::new(SELECT_ROWS);
                banto_storage::list_query::postgres::apply_list_params(
                    &mut rows_builder,
                    &columns,
                    &params,
                )?;
                let rows: Vec<Item> = rows_builder
                    .build_query_as::<Item>()
                    .fetch_all(pool)
                    .await
                    .map_err(banto_storage::storage_error)?;

                let mut count_builder: QueryBuilder<sqlx::Postgres> =
                    QueryBuilder::new(SELECT_COUNT);
                banto_storage::list_query::postgres::append_list_where(
                    &mut count_builder,
                    &columns,
                    &params,
                )?;
                let total_count: i64 = count_builder
                    .build_query_scalar()
                    .fetch_one(pool)
                    .await
                    .map_err(banto_storage::storage_error)?;

                Ok(ListResult {
                    rows,
                    total_count: total_count as u64,
                })
            }
        }
    }

    pub async fn get(&self, id: i64) -> Result<Item, BantoError> {
        let dialect = self.db.dialect();
        // AssertSqlSafe (here and throughout this impl): only
        // `dialect.placeholder(n)` is interpolated -
        // internally generated from the `Dialect` enum, never caller
        // input. Every actual value (incl. the `updated_at` date) is bound
        // below via `.bind(...)`.
        let sql = format!(
            "SELECT id, name, price, stock, updated_at, version FROM items WHERE id = {}",
            dialect.placeholder(1)
        );
        match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(sql))
                    .bind(id)
                    .fetch_one(pool)
                    .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(sql))
                    .bind(id)
                    .fetch_one(pool)
                    .await
            }
        }
        .map_err(|err| banto_storage::not_found(err, RESOURCE, id.to_string()))
    }

    pub async fn create(&self, input: ItemInput) -> Result<Item, BantoError> {
        validate_item_input(&input)?;
        let dialect = self.db.dialect();
        // AssertSqlSafe: see the note in `get` above.
        let sql = format!(
            "INSERT INTO items (name, price, stock, updated_at) VALUES ({}, {}, {}, {}) \
             RETURNING id, name, price, stock, updated_at, version",
            dialect.placeholder(1),
            dialect.placeholder(2),
            dialect.placeholder(3),
            dialect.placeholder(4),
        );
        let today = (self.today)();
        let item = match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(sql))
                    .bind(input.name.trim())
                    .bind(input.price)
                    .bind(input.stock)
                    .bind(&today)
                    .fetch_one(pool)
                    .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(sql))
                    .bind(input.name.trim())
                    .bind(input.price)
                    .bind(input.stock)
                    .bind(&today)
                    .fetch_one(pool)
                    .await
            }
        }
        .map_err(banto_storage::storage_error)?;
        self.notify_changed();
        Ok(item)
    }

    pub async fn update(&self, id: i64, input: ItemInput) -> Result<Item, BantoError> {
        self.update_returning_previous(id, input)
            .await
            .map(|(_, item)| item)
    }

    /// Like [`ItemsService::update`], but also returns the row as it was
    /// BEFORE the update (`(previous, updated)`), read in the same transaction
    /// so the pair is consistent. The audit wiring uses it to record a
    /// field-level diff (Issue #597); the service itself stays audit-unaware.
    pub async fn update_returning_previous(
        &self,
        id: i64,
        input: ItemInput,
    ) -> Result<(Item, Item), BantoError> {
        validate_item_input(&input)?;
        let dialect = self.db.dialect();
        // AssertSqlSafe: see the note in `get` above.
        let lock = if matches!(self.db, Db::Sqlite(_)) {
            ""
        } else {
            // PostgreSQL: lock the row so a concurrent update cannot slip in
            // between the read and the write. (SQLite reserves the writer up
            // front with BEGIN IMMEDIATE below, so nothing can interleave.)
            " FOR UPDATE"
        };
        let select_sql = format!(
            "SELECT id, name, price, stock, updated_at, version FROM items WHERE id = {}{lock}",
            dialect.placeholder(1),
        );
        let sql = format!(
            "UPDATE items SET name = {}, price = {}, stock = {}, updated_at = {}, \
             version = {VERSION_BUMP} WHERE id = {} \
             RETURNING id, name, price, stock, updated_at, version",
            dialect.placeholder(1),
            dialect.placeholder(2),
            dialect.placeholder(3),
            dialect.placeholder(4),
            dialect.placeholder(5),
        );
        let today = (self.today)();
        let not_found = |err| banto_storage::not_found(err, RESOURCE, id.to_string());
        // Issue #638: the version check runs on the row read under the same
        // lock as the write below (SQLite BEGIN IMMEDIATE / PostgreSQL FOR
        // UPDATE), so two concurrent updates carrying the same version are
        // serialized and the second one sees the first one's bump. A missing
        // id is still `NotFound` (the read fails before any comparison). An
        // early return drops `tx`, which rolls it back.
        let (previous, item) = match &self.db {
            Db::Sqlite(pool) => {
                // Reserve the writer BEFORE reading: a deferred transaction that
                // read first could hit SQLITE_BUSY when upgrading to a write.
                let mut tx = pool
                    .begin_with("BEGIN IMMEDIATE")
                    .await
                    .map_err(banto_storage::storage_error)?;
                let previous = sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(select_sql))
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(not_found)?;
                check_version(input.version, &previous)?;
                let item = sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(sql))
                    .bind(input.name.trim())
                    .bind(input.price)
                    .bind(input.stock)
                    .bind(&today)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(not_found)?;
                tx.commit().await.map_err(banto_storage::storage_error)?;
                (previous, item)
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                // Explicit isolation level: a pool's repeatable-read default
                // would pin the snapshot before the FOR UPDATE wait ends.
                let mut tx = pool
                    .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                    .await
                    .map_err(banto_storage::storage_error)?;
                let previous = sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(select_sql))
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(not_found)?;
                check_version(input.version, &previous)?;
                let item = sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(sql))
                    .bind(input.name.trim())
                    .bind(input.price)
                    .bind(input.stock)
                    .bind(&today)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(not_found)?;
                tx.commit().await.map_err(banto_storage::storage_error)?;
                (previous, item)
            }
        };
        self.notify_changed();
        Ok((previous, item))
    }

    /// Delete without a version check (last-write-wins, as before #638).
    pub async fn delete(&self, id: i64) -> Result<(), BantoError> {
        self.delete_returning_previous(id, None).await.map(|_| ())
    }

    /// Delete and return the exact removed row for the audit snapshot. Decode
    /// RETURNING before commit, so a decode failure cannot delete the row
    /// without letting the wiring layer write its audit entry.
    ///
    /// `expected_version` (Issue #638): `Some` -> the row is read first in the
    /// same transaction (SQLite BEGIN IMMEDIATE / PostgreSQL FOR UPDATE) and a
    /// different stored version is `BantoError::Conflict` with nothing
    /// deleted; a missing id is `NotFound` before any comparison. `None` ->
    /// the old single-statement delete.
    ///
    /// The row goes to the trash when the service uses it; this form records
    /// nobody as the one who deleted it and drops the trash id - the wiring
    /// calls [`ItemsService::delete_as`].
    pub async fn delete_returning_previous(
        &self,
        id: i64,
        expected_version: Option<i64>,
    ) -> Result<Item, BantoError> {
        self.delete_as(id, expected_version, None)
            .await
            .map(|deleted| deleted.item)
    }

    /// [`ItemsService::delete_returning_previous`] for the wiring (Issue
    /// #1361). With [`ItemsService::with_trash`] the copy of the row **the
    /// `DELETE` returned** - not of a row read earlier: a delete without a
    /// version takes no lock before it, so an update may land in between -
    /// goes to the trash in the same transaction, and `trash_id` names it; a
    /// refused copy rolls the delete back. `deleted_by` is the username the
    /// trash list shows (the wiring passes its actor's; the service knows no
    /// roles). A stale version or a missing id puts nothing in the trash.
    pub async fn delete_as(
        &self,
        id: i64,
        expected_version: Option<i64>,
        deleted_by: Option<&str>,
    ) -> Result<DeletedItem, BantoError> {
        let dialect = self.db.dialect();
        // AssertSqlSafe: see the note in `get` above.
        let sql = format!(
            "DELETE FROM items WHERE id = {} RETURNING id, name, price, stock, updated_at, version",
            dialect.placeholder(1)
        );
        let lock = if matches!(self.db, Db::Sqlite(_)) {
            ""
        } else {
            " FOR UPDATE"
        };
        let check_sql = format!(
            "SELECT id, name, price, stock, updated_at, version FROM items WHERE id = {}{lock}",
            dialect.placeholder(1)
        );
        let missing = || BantoError::NotFound {
            resource: RESOURCE.to_string(),
            id: id.to_string(),
        };
        // Unreachable (a put answers one id per entry); never commit a delete
        // whose copy has no id.
        let no_trash_id =
            || BantoError::Storage(format!("items: no trash id came back for row {id}"));
        let (item, trash_id) = match &self.db {
            Db::Sqlite(pool) => {
                let mut tx = pool
                    .begin_with("BEGIN IMMEDIATE")
                    .await
                    .map_err(banto_storage::storage_error)?;
                if expected_version.is_some() {
                    let current = sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(check_sql))
                        .bind(id)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?
                        .ok_or_else(missing)?;
                    check_version(expected_version, &current)?;
                }
                let item = sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(sql))
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                let trash_id = match &item {
                    Some(item) if self.trash => {
                        let entries = [trash_entry(item)?];
                        let ids = put_on_sqlite(&mut tx, RESOURCE, deleted_by, &entries).await?;
                        Some(ids.first().copied().ok_or_else(no_trash_id)?)
                    }
                    _ => None,
                };
                tx.commit().await.map_err(banto_storage::storage_error)?;
                (item, trash_id)
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut tx = pool
                    .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                    .await
                    .map_err(banto_storage::storage_error)?;
                if expected_version.is_some() {
                    let current = sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(check_sql))
                        .bind(id)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?
                        .ok_or_else(missing)?;
                    check_version(expected_version, &current)?;
                }
                let item = sqlx::query_as::<_, Item>(sqlx::AssertSqlSafe(sql))
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                let trash_id = match &item {
                    Some(item) if self.trash => {
                        let entries = [trash_entry(item)?];
                        let ids = put_on_postgres(&mut tx, RESOURCE, deleted_by, &entries).await?;
                        Some(ids.first().copied().ok_or_else(no_trash_id)?)
                    }
                    _ => None,
                };
                tx.commit().await.map_err(banto_storage::storage_error)?;
                (item, trash_id)
            }
        };
        let item = item.ok_or_else(missing)?;
        if trash_id.is_some() {
            self.notify_changed_with_trash();
        } else {
            self.notify_changed();
        }
        Ok(DeletedItem { item, trash_id })
    }

    /// Delete many rows in ONE transaction, all or nothing (Issue #713).
    /// Returns the deleted ids (in request order) so the wiring layer can sweep attachments and write
    /// its single audit entry.
    ///
    /// - `Ids`: every row is read first in the transaction (SQLite BEGIN
    ///   IMMEDIATE / PostgreSQL FOR UPDATE). A row that is gone, or whose
    ///   stored version differs from a given `version`, is
    ///   `BantoError::Conflict` (`current`: the stale row, none for a missing
    ///   one) and nothing is deleted. A row without `version` is not checked,
    ///   like a single delete.
    ///
    /// `BadRequest` before any SQL: no target rows (an empty id list - a caller
    /// bug, and nothing worth an audit entry),
    /// more than [`MAX_BULK_DELETE_ROWS`], or the same id twice.
    ///
    /// Emits one `resource_changed` event for the whole request.
    ///
    /// The rows go to the trash when the service uses it; this form records
    /// nobody as the one who deleted them and drops the trash ids - the
    /// wiring calls [`ItemsService::bulk_delete_as`].
    pub async fn bulk_delete(&self, target: &BulkDeleteTarget) -> Result<Vec<i64>, BantoError> {
        self.bulk_delete_as(target, None)
            .await
            .map(|deleted| deleted.ids)
    }

    /// [`ItemsService::bulk_delete`] for the wiring (Issue #1361). With
    /// [`ItemsService::with_trash`] the copies of the rows - as read under the
    /// lock that the delete then holds - go to the trash in the same
    /// transaction, all or none with the delete, and `trash_ids` names them in
    /// the order of the request (plus one `resource_changed` event for
    /// `trash`). `deleted_by` as in [`ItemsService::delete_as`].
    pub async fn bulk_delete_as(
        &self,
        target: &BulkDeleteTarget,
        deleted_by: Option<&str>,
    ) -> Result<BulkDeleted, BantoError> {
        let BulkDeleteTarget::Ids { items } = target;
        let mut seen = std::collections::HashSet::with_capacity(items.len());
        if let Some(duplicate) = items.iter().find(|entry| !seen.insert(entry.id)) {
            return Err(BantoError::BadRequest(format!(
                "同じ id が2回指定されています: {}",
                duplicate.id
            )));
        }
        let requested = items.len() as u64;
        if requested == 0 {
            return Err(BantoError::BadRequest("削除対象がありません".to_string()));
        }
        if requested > MAX_BULK_DELETE_ROWS as u64 {
            return Err(BantoError::BadRequest(format!(
                "一度に削除できるのは{MAX_BULK_DELETE_ROWS}件までです"
            )));
        }

        let deleted = match &self.db {
            Db::Sqlite(pool) => {
                bulk_delete_in_tx!(
                    pool,
                    "BEGIN IMMEDIATE",
                    Sqlite,
                    "",
                    target,
                    self.trash,
                    put_on_sqlite,
                    deleted_by
                )
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => bulk_delete_in_tx!(
                pool,
                "BEGIN ISOLATION LEVEL READ COMMITTED",
                sqlx::Postgres,
                " FOR UPDATE",
                target,
                self.trash,
                put_on_postgres,
                deleted_by
            ),
        };
        if deleted.trash_ids.is_some() {
            self.notify_changed_with_trash();
        } else {
            self.notify_changed();
        }
        Ok(deleted)
    }

    /// Set the fields of `changes` on every row of `items` (Issue #1362,
    /// `docs/design/bulk-edit-design.md` §4), all or nothing in ONE
    /// transaction. The rows are locked in the order of their ids
    /// ([`ids_in_lock_order`]); each must exist at the `version` the request
    /// names and pass the rules of a single update as it would be after the
    /// change ([`item_field_errors`]). A row that already has the values is
    /// not written: its version, `updated_at` and audit trail do not move.
    ///
    /// - `BadRequest` before any SQL: no field in `changes`, no rows, more
    ///   than [`MAX_BULK_UPDATE_ROWS`], or the same id twice.
    /// - `Conflict`: a stale version (`current`: that row, as a single
    ///   update answers) or a row that is gone (no `current`).
    /// - `Validation`: see [`bulk_update_validation_error`].
    ///
    /// On those three nothing changes. **Any other error (`Storage`) is an
    /// unknown outcome**: usually the transaction was rolled back, but when
    /// only the answer to the COMMIT was lost every row is changed - and then
    /// there is no event and no audit row either. A caller must not say
    /// "nothing was changed" or send the request again by itself; it reads
    /// the rows again (design §6).
    ///
    /// Emits one `resource_changed` event for the whole request, and none
    /// when no row was written. The service
    /// stays audit-unaware: the wiring turns the answer into audit rows with
    /// [`item_bulk_update_audit_rows`].
    pub async fn bulk_update(
        &self,
        request: &BulkUpdateRequest,
    ) -> Result<BulkUpdated, BantoError> {
        let BulkUpdateRequest::Ids { items, changes } = request;
        if changes.is_empty() {
            return Err(BantoError::BadRequest(
                "変更する項目がありません".to_string(),
            ));
        }
        let mut seen = std::collections::HashSet::with_capacity(items.len());
        if let Some(duplicate) = items.iter().find(|entry| !seen.insert(entry.id)) {
            return Err(BantoError::BadRequest(format!(
                "同じ id が2回指定されています: {}",
                duplicate.id
            )));
        }
        if items.is_empty() {
            return Err(BantoError::BadRequest("更新対象がありません".to_string()));
        }
        if items.len() > MAX_BULK_UPDATE_ROWS {
            return Err(BantoError::BadRequest(format!(
                "一度に更新できるのは{MAX_BULK_UPDATE_ROWS}件までです"
            )));
        }
        let mut sorted: Vec<&BulkUpdateItem> = items.iter().collect();
        sorted.sort_unstable_by_key(|entry| entry.id);
        let today = (self.today)();

        let updated = match &self.db {
            Db::Sqlite(pool) => {
                bulk_update_in_tx!(pool, "BEGIN IMMEDIATE", Sqlite, "", &sorted, changes, today)
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => bulk_update_in_tx!(
                pool,
                "BEGIN ISOLATION LEVEL READ COMMITTED",
                sqlx::Postgres,
                " FOR UPDATE",
                &sorted,
                changes,
                today
            ),
        };
        if !updated.changed.is_empty() {
            self.notify_changed();
        }
        Ok(updated)
    }

    /// Put deleted rows back from the trash (Issue #1361, design §4.2-§4.3),
    /// all or nothing in ONE transaction. `trash_ids` are **trash ids** (what
    /// a delete returned), not row ids: an "undo" kept from an earlier
    /// deletion of a row cannot undo a later one. Each row comes back with the
    /// same id, version, `updated_at` and values, so a form still open on it
    /// saves as if nothing happened. Returns the rows in the order asked.
    ///
    /// - `BadRequest` before any SQL: no ids, more than [`MAX_RESTORE_ROWS`],
    ///   or the same id twice.
    /// - `NotFound` (`resource: "trash"`, `id`: the first such trash id): an
    ///   id that is not in the trash - never was, another resource's, already
    ///   restored, being purged or purged.
    /// - `Conflict` (no `current`): a row's id or a unique value is taken.
    /// - `Validation` (`field: "trashIds"`): a copy is not today's [`Item`].
    ///
    /// On every error nothing is restored and every copy stays in the trash.
    /// Works whether or not the service puts deletes in the trash (rows put
    /// there earlier can still come back). Emits one `resource_changed` event
    /// for `items` and one for `trash`.
    pub async fn restore(&self, trash_ids: &[i64]) -> Result<Vec<Item>, BantoError> {
        let mut seen = std::collections::HashSet::with_capacity(trash_ids.len());
        if let Some(duplicate) = trash_ids.iter().find(|id| !seen.insert(**id)) {
            return Err(BantoError::BadRequest(format!(
                "同じ id が2回指定されています: {duplicate}"
            )));
        }
        if trash_ids.is_empty() {
            return Err(BantoError::BadRequest("戻す対象がありません".to_string()));
        }
        if trash_ids.len() > MAX_RESTORE_ROWS {
            return Err(BantoError::BadRequest(format!(
                "一度に戻せるのは{MAX_RESTORE_ROWS}件までです"
            )));
        }
        let dialect = self.db.dialect();
        // AssertSqlSafe: see the note in `get` above.
        let sql = format!(
            "INSERT INTO items (id, name, price, stock, updated_at, version) \
             VALUES ({}, {}, {}, {}, {}, {})",
            dialect.placeholder(1),
            dialect.placeholder(2),
            dialect.placeholder(3),
            dialect.placeholder(4),
            dialect.placeholder(5),
            dialect.placeholder(6),
        );
        let restored = match &self.db {
            Db::Sqlite(pool) => {
                restore_in_tx!(pool, "BEGIN IMMEDIATE", take_on_sqlite, sql, trash_ids)
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => restore_in_tx!(
                pool,
                "BEGIN ISOLATION LEVEL READ COMMITTED",
                take_on_postgres,
                sql,
                trash_ids
            ),
        };
        self.notify_changed_with_trash();
        Ok(restored)
    }

    /// Bulk create/update (spec M15, `docs/roadmap.md`): each row carrying
    /// an `id` is an UPDATE (a missing id is that row's error), each row
    /// without one is an INSERT. Runs as a SINGLE transaction, and -
    /// crucially - is all-or-nothing: if ANY row fails validation or names a
    /// missing id, the ENTIRE import is rolled back and this returns
    /// `created: 0, updated: 0` with every failing row in `errors`, rather
    /// than applying the rows that would otherwise have succeeded.
    ///
    /// This is a deliberate spec M15 design decision, not the usual
    /// "skip the bad rows, apply the rest" bulk-import convention: the UI
    /// flow is "pick a file -> preview counts/errors (computed by calling
    /// this same validation) -> confirm -> run". If a partial apply were
    /// allowed, whatever the user confirmed against in the preview could
    /// silently diverge from what actually lands in the DB the moment any
    /// row in the batch is bad - there would be no way to show "312 of 400
    /// imported, 88 failed" honestly up front, only after the fact, and a
    /// re-run after fixing the 88 would risk re-creating the 312 that
    /// already went in as duplicates (rows without `id` always INSERT).
    /// All-or-nothing keeps "what you previewed is what you get" true.
    pub async fn import(&self, rows: Vec<ItemImportRow>) -> Result<ImportResult, BantoError> {
        if rows.len() > MAX_IMPORT_ROWS {
            return Err(BantoError::Validation {
                field_errors: vec![FieldError {
                    field: "rows".to_string(),
                    message: format!("一度にインポートできるのは{MAX_IMPORT_ROWS}行までです"),
                }],
            });
        }
        if rows.is_empty() {
            return Ok(ImportResult {
                created: 0,
                updated: 0,
                errors: Vec::new(),
            });
        }

        // Validate every row BEFORE opening a transaction: since a single
        // bad row rolls back the whole batch anyway (see doc comment
        // above), there is no reason to pay for a transaction/DB round trip
        // that is just going to be thrown away.
        let mut errors: Vec<ImportRowError> = Vec::new();
        for (row_index, row) in rows.iter().enumerate() {
            let input = ItemInput {
                name: row.name.clone(),
                price: row.price,
                stock: row.stock,
                version: None,
            };
            if let Err(BantoError::Validation { field_errors }) = validate_item_input(&input) {
                errors.push(ImportRowError {
                    row: row_index,
                    message: format_field_errors(&field_errors),
                });
            }
        }
        if !errors.is_empty() {
            return Ok(ImportResult {
                created: 0,
                updated: 0,
                errors,
            });
        }

        // The SQL is dialect-independent apart from placeholders, so build it once (shared by both backend
        // arms) and only the transaction execution dispatches per backend.
        let dialect = self.db.dialect();
        let update_sql = format!(
            // Issue #638: CSV import still overwrites (no version check), but
            // bumps the version so a form/grid holding the old one conflicts.
            "UPDATE items SET name = {}, price = {}, stock = {}, updated_at = {}, \
             version = {VERSION_BUMP} WHERE id = {}",
            dialect.placeholder(1),
            dialect.placeholder(2),
            dialect.placeholder(3),
            dialect.placeholder(4),
            dialect.placeholder(5),
        );
        let insert_sql = format!(
            "INSERT INTO items (name, price, stock, updated_at) VALUES ({}, {}, {}, {})",
            dialect.placeholder(1),
            dialect.placeholder(2),
            dialect.placeholder(3),
            dialect.placeholder(4),
        );
        let today = (self.today)();

        let result = match &self.db {
            Db::Sqlite(pool) => {
                import_apply_sqlite(pool, &rows, &update_sql, &insert_sql, &today).await?
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                import_apply_postgres(pool, &rows, &update_sql, &insert_sql, &today).await?
            }
        };

        // Exactly one notify for a committed batch (spec M15) - an all-or-
        // nothing rollback (`errors` non-empty) emits none.
        if result.errors.is_empty() {
            self.notify_changed();
        }
        Ok(result)
    }
}

/// Run one import batch inside a single SQLite transaction (spec M15
/// all-or-nothing). Free function (not a method) so the identical logic can be
/// mirrored for Postgres without threading `self` through two backend arms -
/// `sqlx`'s `Query<Sqlite>` and `Query<Postgres>` are distinct types, so the
/// two transaction bodies cannot share one generic implementation (the same
/// enum-dispatch trade-off `banto_storage::list_query` documents). Assumes
/// every row already passed validation (the caller validates the whole batch
/// before opening any transaction).
///
/// `update_sql`/`insert_sql` are wrapped in `sqlx::AssertSqlSafe` at their
/// call sites below: both are built once by [`ItemsService::import`] from
/// `dialect.placeholder(n)` only (internally generated, never caller
/// input) - every row's actual field values and the `today` date (bound as
/// `$4`/`?4`) are bound, never interpolated.
async fn import_apply_sqlite(
    pool: &sqlx::SqlitePool,
    rows: &[ItemImportRow],
    update_sql: &str,
    insert_sql: &str,
    today: &str,
) -> Result<ImportResult, BantoError> {
    let mut errors: Vec<ImportRowError> = Vec::new();
    let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
    let mut created = 0usize;
    let mut updated = 0usize;

    for (row_index, row) in rows.iter().enumerate() {
        match row.id {
            Some(id) => {
                let result = sqlx::query(sqlx::AssertSqlSafe(update_sql))
                    .bind(row.name.trim())
                    .bind(row.price)
                    .bind(row.stock)
                    .bind(today)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                if result.rows_affected() == 0 {
                    errors.push(ImportRowError {
                        row: row_index,
                        message: format!("id {id} の商品が見つかりません"),
                    });
                } else {
                    updated += 1;
                }
            }
            None => {
                sqlx::query(sqlx::AssertSqlSafe(insert_sql))
                    .bind(row.name.trim())
                    .bind(row.price)
                    .bind(row.stock)
                    .bind(today)
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                created += 1;
            }
        }
    }

    if !errors.is_empty() {
        tx.rollback().await.map_err(banto_storage::storage_error)?;
        return Ok(ImportResult {
            created: 0,
            updated: 0,
            errors,
        });
    }

    tx.commit().await.map_err(banto_storage::storage_error)?;
    Ok(ImportResult {
        created,
        updated,
        errors: Vec::new(),
    })
}

/// Postgres mirror of [`import_apply_sqlite`] (see that function's doc for why
/// the two cannot be unified). Not exercised in PR2 - `init_db` builds SQLite
/// only - but kept a faithful copy so PR3 can wire a Postgres pool with no
/// further change here.
#[cfg(feature = "postgres")]
async fn import_apply_postgres(
    pool: &sqlx::PgPool,
    rows: &[ItemImportRow],
    update_sql: &str,
    insert_sql: &str,
    today: &str,
) -> Result<ImportResult, BantoError> {
    let mut errors: Vec<ImportRowError> = Vec::new();
    let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
    let mut created = 0usize;
    let mut updated = 0usize;

    for (row_index, row) in rows.iter().enumerate() {
        match row.id {
            Some(id) => {
                let result = sqlx::query(sqlx::AssertSqlSafe(update_sql))
                    .bind(row.name.trim())
                    .bind(row.price)
                    .bind(row.stock)
                    .bind(today)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                if result.rows_affected() == 0 {
                    errors.push(ImportRowError {
                        row: row_index,
                        message: format!("id {id} の商品が見つかりません"),
                    });
                } else {
                    updated += 1;
                }
            }
            None => {
                sqlx::query(sqlx::AssertSqlSafe(insert_sql))
                    .bind(row.name.trim())
                    .bind(row.price)
                    .bind(row.stock)
                    .bind(today)
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                created += 1;
            }
        }
    }

    if !errors.is_empty() {
        tx.rollback().await.map_err(banto_storage::storage_error)?;
        return Ok(ImportResult {
            created: 0,
            updated: 0,
            errors,
        });
    }

    tx.commit().await.map_err(banto_storage::storage_error)?;
    Ok(ImportResult {
        created,
        updated,
        errors: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrate_memory;
    use banto_core::{FilterOp, FilterState, Pagination, SortDirection, SortState};
    use serde_json::json;

    /// A migrated but unseeded database, so tests have full control over
    /// which rows/ids exist (the 1,000-row demo seed lives behind
    /// `db::init_db`/`init_db_memory`, exercised separately in `db.rs`'s
    /// own tests).
    async fn service() -> ItemsService {
        let pool = migrate_memory().await.expect("migrate_memory");
        ItemsService::new(pool)
    }

    #[tokio::test]
    async fn max_rows_is_off_by_default_and_refuses_when_set() {
        let svc = service().await;
        for name in ["a", "b", "c"] {
            svc.create(ItemInput {
                name: name.into(),
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .expect("create");
        }
        assert_eq!(svc.list(ListParams::default()).await.unwrap().rows.len(), 3);

        let svc = svc.with_max_rows(2);
        let result = svc.list(ListParams::default()).await;
        assert!(matches!(result, Err(BantoError::BadRequest(_))));
        let page = ListParams {
            pagination: Some(Pagination {
                offset: 0,
                limit: 2,
            }),
            ..Default::default()
        };
        let result = svc.list(page).await.expect("list");
        assert_eq!(result.rows.len(), 2);
        assert_eq!(result.total_count, 3);
    }

    #[tokio::test]
    async fn create_delete_details_capture_values_and_deleted_row() {
        let svc = service().await;
        let item = svc
            .create(ItemInput {
                name: "Test Item".into(),
                price: 100,
                stock: 5,
                version: None,
            })
            .await
            .unwrap();
        let created = item_create_detail(&item);
        assert_eq!(created["name"], "Test Item");
        assert_eq!(
            created["changes"],
            json!([
                { "field": "name", "before": null, "after": "Test Item" },
                { "field": "price", "before": null, "after": 100 },
                { "field": "stock", "before": null, "after": 5 }
            ])
        );
        let removed = svc.delete_returning_previous(item.id, None).await.unwrap();
        assert_eq!(removed, item);
        let deleted = item_delete_detail(&removed, Some(json!({ "attachmentsRemoved": 2 })));
        assert_eq!(deleted["attachmentsRemoved"], 2);
        assert_eq!(
            deleted["changes"],
            json!([
                { "field": "name", "before": "Test Item", "after": null },
                { "field": "price", "before": 100, "after": null },
                { "field": "stock", "before": 5, "after": null }
            ])
        );
        // These top-level keys redirect record history; item values must
        // never promote user input into a parent relationship.
        for detail in [&created, &deleted] {
            assert!(detail.get("parentResource").is_none());
            assert!(detail.get("parentId").is_none());
        }
        assert!(matches!(
            svc.delete_returning_previous(item.id, None).await,
            Err(BantoError::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn delete_decode_failure_rolls_back_the_row() {
        let svc = service().await;
        let item = svc
            .create(ItemInput {
                name: "Invalid storage value".into(),
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .unwrap();
        // SQLite's INTEGER affinity permits a text value in a non-STRICT
        // table. Item::price cannot decode it as i64.
        sqlx::query("UPDATE items SET price = 'invalid' WHERE id = ?")
            .bind(item.id)
            .execute(svc.db.as_sqlite().unwrap())
            .await
            .unwrap();
        assert!(svc.delete_returning_previous(item.id, None).await.is_err());
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM items WHERE id = ?")
            .bind(item.id)
            .fetch_one(svc.db.as_sqlite().unwrap())
            .await
            .unwrap();
        assert_eq!(count, 1, "a decode error must roll back the delete");
    }

    #[tokio::test]
    async fn create_then_get_round_trips() {
        let svc = service().await;
        let created = svc
            .create(ItemInput {
                name: "Test Item".to_string(),
                price: 100,
                stock: 5,
                version: None,
            })
            .await
            .expect("create should succeed");
        assert_eq!(created.name, "Test Item");
        assert_eq!(created.price, 100);
        assert_eq!(created.stock, 5);
        assert!(!created.updated_at.is_empty());

        let fetched = svc.get(created.id).await.expect("get should succeed");
        assert_eq!(fetched, created);
    }

    #[tokio::test]
    async fn create_trims_name() {
        let svc = service().await;
        let created = svc
            .create(ItemInput {
                name: "  Padded  ".to_string(),
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .expect("create should succeed");
        assert_eq!(created.name, "Padded");
    }

    #[tokio::test]
    async fn update_changes_fields_and_stamps_updated_at() {
        let svc = service().await;
        let created = svc
            .create(ItemInput {
                name: "Before".to_string(),
                price: 10,
                stock: 1,
                version: None,
            })
            .await
            .unwrap();
        let updated = svc
            .update(
                created.id,
                ItemInput {
                    name: "After".to_string(),
                    price: 20,
                    stock: 2,
                    version: None,
                },
            )
            .await
            .expect("update should succeed");
        assert_eq!(updated.name, "After");
        assert_eq!(updated.price, 20);
        assert_eq!(updated.stock, 2);
    }

    #[tokio::test]
    async fn update_returning_previous_gives_the_old_row_and_the_detail_lists_changes() {
        let svc = service().await;
        let created = svc
            .create(ItemInput {
                name: "Before".to_string(),
                price: 10,
                stock: 1,
                version: None,
            })
            .await
            .unwrap();
        let (previous, updated) = svc
            .update_returning_previous(
                created.id,
                ItemInput {
                    name: "Before".to_string(),
                    price: 20,
                    stock: 1,
                    version: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(previous, created);
        assert_eq!(updated.price, 20);
        let detail = item_update_detail(&previous, &updated);
        assert_eq!(detail["name"], "Before");
        assert!(detail.get("parentResource").is_none());
        assert!(detail.get("parentId").is_none());
        assert_eq!(
            detail["changes"],
            serde_json::json!([{ "field": "price", "before": 10, "after": 20 }])
        );
        // no change -> empty array
        let (p2, u2) = svc
            .update_returning_previous(
                created.id,
                ItemInput {
                    name: "Before".to_string(),
                    price: 20,
                    stock: 1,
                    version: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(
            item_update_detail(&p2, &u2)["changes"],
            serde_json::json!([])
        );
        // missing row -> NotFound
        let err = svc
            .update_returning_previous(
                9999,
                ItemInput {
                    name: "x".to_string(),
                    price: 1,
                    stock: 1,
                    version: None,
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::NotFound { .. }));
    }

    #[test]
    fn update_detail_leaves_out_the_updated_at_stamp() {
        // The ignore list names the serialized key; a rename would let the
        // stamp into every cross-day update, so check it against real values.
        let before = Item {
            id: 1,
            name: "A".to_string(),
            price: 10,
            stock: 1,
            updated_at: "2031-02-03".to_string(),
            version: 1,
        };
        // Issue #638: the optimistic-lock counter changes on every update
        // and is not a user edit either.
        let after = Item {
            updated_at: "2031-02-04".to_string(),
            version: 2,
            ..before.clone()
        };
        let wire = serde_json::to_value(&before).unwrap();
        assert!(wire.get("updatedAt").is_some());
        assert!(wire.get("version").is_some());
        assert_eq!(
            item_update_detail(&before, &after)["changes"],
            serde_json::json!([])
        );
    }

    fn fixed_today() -> String {
        "2031-02-03".to_string()
    }

    #[tokio::test]
    async fn create_update_import_stamp_the_injected_local_date() {
        let pool = migrate_memory().await.expect("migrate_memory");
        let svc = ItemsService::new(pool).with_today(fixed_today);
        let created = svc
            .create(ItemInput {
                name: "A".to_string(),
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .unwrap();
        assert_eq!(created.updated_at, "2031-02-03");
        let updated = svc
            .update(
                created.id,
                ItemInput {
                    name: "B".to_string(),
                    price: 2,
                    stock: 2,
                    version: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(updated.updated_at, "2031-02-03");
        svc.import(vec![
            ItemImportRow {
                id: Some(created.id),
                name: "C".to_string(),
                price: 3,
                stock: 3,
            },
            ItemImportRow {
                id: None,
                name: "D".to_string(),
                price: 4,
                stock: 4,
            },
        ])
        .await
        .unwrap();
        let all = svc.list(ListParams::default()).await.unwrap();
        assert_eq!(all.rows.len(), 2);
        assert!(all.rows.iter().all(|r| r.updated_at == "2031-02-03"));
    }

    #[test]
    fn local_today_is_a_yyyy_mm_dd_date() {
        let t = local_today();
        assert_eq!(t.len(), 10);
        assert!(chrono::NaiveDate::parse_from_str(&t, "%Y-%m-%d").is_ok());
    }

    #[tokio::test]
    async fn update_missing_id_is_not_found() {
        let svc = service().await;
        let err = svc
            .update(
                999,
                ItemInput {
                    name: "X".to_string(),
                    price: 1,
                    stock: 1,
                    version: None,
                },
            )
            .await
            .unwrap_err();
        assert!(
            matches!(err, BantoError::NotFound { resource, id } if resource == "items" && id == "999")
        );
    }

    #[tokio::test]
    async fn get_missing_id_is_not_found() {
        let svc = service().await;
        let err = svc.get(12345).await.unwrap_err();
        assert!(
            matches!(err, BantoError::NotFound { resource, id } if resource == "items" && id == "12345")
        );
    }

    #[tokio::test]
    async fn delete_then_get_is_not_found() {
        let svc = service().await;
        let created = svc
            .create(ItemInput {
                name: "Doomed".to_string(),
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .unwrap();
        svc.delete(created.id).await.expect("delete should succeed");
        let err = svc.get(created.id).await.unwrap_err();
        assert!(matches!(err, BantoError::NotFound { .. }));
    }

    #[tokio::test]
    async fn delete_missing_id_is_not_found() {
        let svc = service().await;
        let err = svc.delete(999).await.unwrap_err();
        assert!(
            matches!(err, BantoError::NotFound { resource, id } if resource == "items" && id == "999")
        );
    }

    #[tokio::test]
    async fn create_rejects_empty_name_with_required_message() {
        let svc = service().await;
        let err = svc
            .create(ItemInput {
                name: "   ".to_string(),
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .unwrap_err();
        match err {
            BantoError::Validation { field_errors } => {
                assert_eq!(field_errors.len(), 1);
                assert_eq!(field_errors[0].field, "name");
                assert_eq!(field_errors[0].message, "必須項目です");
            }
            other => panic!("expected Validation, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn create_rejects_name_over_40_chars() {
        let svc = service().await;
        let long_name = "あ".repeat(41);
        let err = svc
            .create(ItemInput {
                name: long_name,
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .unwrap_err();
        match err {
            BantoError::Validation { field_errors } => {
                assert_eq!(field_errors[0].field, "name");
                assert_eq!(field_errors[0].message, "40文字以内で入力してください");
            }
            other => panic!("expected Validation, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn create_rejects_negative_price_and_stock_with_min_message() {
        let svc = service().await;
        let err = svc
            .create(ItemInput {
                name: "Valid".to_string(),
                price: -1,
                stock: -5,
                version: None,
            })
            .await
            .unwrap_err();
        match err {
            BantoError::Validation { field_errors } => {
                assert_eq!(field_errors.len(), 2);
                assert_eq!(field_errors[0].field, "price");
                assert_eq!(field_errors[0].message, "0以上で入力してください");
                assert_eq!(field_errors[1].field, "stock");
                assert_eq!(field_errors[1].message, "0以上で入力してください");
            }
            other => panic!("expected Validation, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn create_rejects_price_over_99999_with_max_message() {
        let svc = service().await;
        let err = svc
            .create(ItemInput {
                name: "Valid".to_string(),
                price: 100_000,
                stock: 1,
                version: None,
            })
            .await
            .unwrap_err();
        match err {
            BantoError::Validation { field_errors } => {
                assert_eq!(field_errors[0].field, "price");
                assert_eq!(field_errors[0].message, "99999以下で入力してください");
            }
            other => panic!("expected Validation, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn list_filters_sorts_and_paginates_with_total_count() {
        let svc = service().await;
        for (name, price, stock) in [("Alpha", 10, 1), ("Beta", 20, 2), ("Gamma", 30, 3)] {
            svc.create(ItemInput {
                name: name.to_string(),
                price,
                stock,
                version: None,
            })
            .await
            .unwrap();
        }

        let result = svc
            .list(ListParams {
                sort: vec![SortState {
                    field: "price".to_string(),
                    direction: SortDirection::Desc,
                }],
                filters: vec![FilterState {
                    field: "price".to_string(),
                    op: FilterOp::Gte,
                    value: json!(20),
                }],
                pagination: Some(Pagination {
                    offset: 0,
                    limit: 1,
                }),
                search: None,
            })
            .await
            .expect("list should succeed");

        assert_eq!(result.total_count, 2); // Beta and Gamma match the filter
        assert_eq!(result.rows.len(), 1); // pagination limits the page to 1
        assert_eq!(result.rows[0].name, "Gamma"); // highest price first
    }

    /// Issue #555: the quick search looks in `name` (case-insensitively),
    /// not in `updatedAt` or the numbers, and the count matches the rows.
    #[tokio::test]
    async fn list_search_matches_the_name_and_is_counted() {
        let svc = service().await;
        for (name, price, stock) in [
            ("Green Tea", 10, 1),
            ("Black tea", 20, 2),
            ("Coffee", 30, 3),
        ] {
            svc.create(ItemInput {
                name: name.to_string(),
                price,
                stock,
                version: None,
            })
            .await
            .unwrap();
        }
        let search = |term: &str| ListParams {
            pagination: Some(Pagination {
                offset: 0,
                limit: 1,
            }),
            search: Some(term.to_string()),
            ..Default::default()
        };

        let tea = svc.list(search("TEA")).await.expect("list");
        assert_eq!(tea.total_count, 2);
        assert_eq!(tea.rows.len(), 1);
        assert_eq!(tea.rows[0].name, "Green Tea");

        // `30` is a price, the year is in `updatedAt`: neither is searched.
        assert_eq!(svc.list(search("30")).await.expect("list").total_count, 0);
        assert_eq!(svc.list(search("20")).await.expect("list").total_count, 0);
        assert_eq!(svc.list(search("  ")).await.expect("list").total_count, 3);
    }

    /// #1357: `name` is folded. Half-width kana, hiragana, katakana and
    /// full-width letters find each other in the quick search and in
    /// `contains` / `startsWith`, and the count, the pages and the ids read
    /// page by page (what a CSV export and "all matching" bulk actions do)
    /// agree.
    #[tokio::test]
    async fn the_name_is_searched_with_kana_and_width_folded() {
        let svc = service().await;
        for name in [
            "アブラ 缶",
            "あぶら 瓶",
            "ｱﾌﾞﾗ 袋",
            "Ａ１ 部品",
            "a1 部品",
            "Tea",
        ] {
            svc.create(ItemInput {
                name: name.to_string(),
                price: 1,
                stock: 1,
                version: None,
            })
            .await
            .unwrap();
        }
        let by_search = |term: &str| ListParams {
            search: Some(term.to_string()),
            ..Default::default()
        };
        let by_filter = |op: FilterOp, term: &str| ListParams {
            filters: vec![FilterState {
                field: "name".to_string(),
                op,
                value: json!(term),
            }],
            ..Default::default()
        };
        let cases: &[(&[&str], u64)] = &[(&["ｱﾌﾞﾗ", "あぶら", "アブラ"], 3), (&["Ａ１", "a1"], 2)];
        for (terms, expected) in cases {
            for term in *terms {
                for params in [
                    by_search(term),
                    by_filter(FilterOp::Contains, term),
                    by_filter(FilterOp::StartsWith, term),
                ] {
                    let all = svc.list(params.clone()).await.expect("list");
                    assert_eq!(all.total_count, *expected, "{term} {params:?}");
                    let mut paged = Vec::new();
                    for offset in 0..*expected {
                        let page = svc
                            .list(ListParams {
                                pagination: Some(Pagination { offset, limit: 1 }),
                                ..params.clone()
                            })
                            .await
                            .expect("page");
                        assert_eq!(page.total_count, *expected, "{term}");
                        paged.extend(page.rows.iter().map(|row| row.id));
                    }
                    let ids: Vec<i64> = all.rows.iter().map(|row| row.id).collect();
                    assert_eq!(paged, ids, "{term}");
                }
            }
        }
    }

    #[tokio::test]
    async fn update_emits_resource_changed_event() {
        let pool = migrate_memory().await.expect("migrate_memory");
        let (tx, mut rx) = tokio::sync::broadcast::channel(16);
        let svc = ItemsService::new(pool).with_events(tx);

        let created = svc
            .create(ItemInput {
                name: "Before".to_string(),
                price: 10,
                stock: 1,
                version: None,
            })
            .await
            .unwrap();
        // Drain the event from `create` so we can assert specifically on
        // the one from `update` below.
        rx.try_recv().expect("create should have emitted an event");

        svc.update(
            created.id,
            ItemInput {
                name: "After".to_string(),
                price: 20,
                stock: 2,
                version: None,
            },
        )
        .await
        .expect("update should succeed");

        let event = rx
            .try_recv()
            .expect("update should emit a resource_changed event");
        match event {
            ServerEvent::ResourceChanged { resource } => assert_eq!(resource, "items"),
            other => panic!("expected ResourceChanged, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn failed_update_emits_no_event() {
        let pool = migrate_memory().await.expect("migrate_memory");
        let (tx, mut rx) = tokio::sync::broadcast::channel(16);
        let svc = ItemsService::new(pool).with_events(tx);

        let created = svc
            .create(ItemInput {
                name: "Before".to_string(),
                price: 10,
                stock: 1,
                version: None,
            })
            .await
            .unwrap();
        rx.try_recv().expect("create should have emitted an event");

        let err = svc
            .update(
                created.id,
                ItemInput {
                    name: "".to_string(), // fails validation
                    price: 20,
                    stock: 2,
                    version: None,
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }));

        assert!(
            rx.try_recv().is_err(),
            "a failed validation update must not emit a resource_changed event"
        );
    }

    // --- import (spec M15) --------------------------------------------------

    #[tokio::test]
    async fn import_all_success_creates_and_updates_in_one_transaction() {
        let pool = migrate_memory().await.expect("migrate_memory");
        let (tx, mut rx) = tokio::sync::broadcast::channel(16);
        let svc = ItemsService::new(pool).with_events(tx);

        let existing = svc
            .create(ItemInput {
                name: "Before".to_string(),
                price: 10,
                stock: 1,
                version: None,
            })
            .await
            .unwrap();
        rx.try_recv().expect("create should have emitted an event");

        let result = svc
            .import(vec![
                ItemImportRow {
                    id: Some(existing.id),
                    name: "After".to_string(),
                    price: 20,
                    stock: 2,
                },
                ItemImportRow {
                    id: None,
                    name: "New Item".to_string(),
                    price: 30,
                    stock: 3,
                },
            ])
            .await
            .expect("import should succeed");

        assert_eq!(result.created, 1);
        assert_eq!(result.updated, 1);
        assert!(result.errors.is_empty());

        let updated = svc.get(existing.id).await.unwrap();
        assert_eq!(updated.name, "After");
        assert_eq!(updated.price, 20);
        assert_eq!(updated.stock, 2);

        let all = svc.list(ListParams::default()).await.unwrap();
        assert_eq!(all.total_count, 2);

        // Exactly one resource_changed event for the whole batch, not one
        // per row (spec M15: "成功時に notify_changed() を1回だけ").
        rx.try_recv()
            .expect("import should emit a resource_changed event");
        assert!(
            rx.try_recv().is_err(),
            "import must emit exactly one resource_changed event, not one per row"
        );
    }

    #[tokio::test]
    async fn import_with_missing_id_rolls_back_the_whole_batch() {
        let svc = service().await;

        let result = svc
            .import(vec![
                ItemImportRow {
                    id: None,
                    name: "Would Have Been Created".to_string(),
                    price: 10,
                    stock: 1,
                },
                ItemImportRow {
                    id: Some(999),
                    name: "No Such Row".to_string(),
                    price: 20,
                    stock: 2,
                },
            ])
            .await
            .expect("import should return Ok with row errors, not Err");

        assert_eq!(result.created, 0);
        assert_eq!(result.updated, 0);
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].row, 1);

        // The first row must NOT have been committed despite being valid on
        // its own - the id-not-found error on row 1 rolls back row 0's
        // insert too.
        let all = svc.list(ListParams::default()).await.unwrap();
        assert_eq!(all.total_count, 0);
    }

    #[tokio::test]
    async fn import_with_validation_error_rolls_back_and_reports_the_row() {
        let svc = service().await;

        let result = svc
            .import(vec![
                ItemImportRow {
                    id: None,
                    name: "Valid".to_string(),
                    price: 10,
                    stock: 1,
                },
                ItemImportRow {
                    id: None,
                    name: "".to_string(), // fails validation: required
                    price: -1,            // fails validation: min
                    stock: 1,
                },
            ])
            .await
            .expect("import should return Ok with row errors, not Err");

        assert_eq!(result.created, 0);
        assert_eq!(result.updated, 0);
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].row, 1);
        assert!(result.errors[0].message.contains("name"));
        assert!(result.errors[0].message.contains("price"));

        // No transaction was even opened for a pre-validated batch, but
        // assert on the observable behavior (nothing landed) rather than the
        // implementation detail.
        let all = svc.list(ListParams::default()).await.unwrap();
        assert_eq!(all.total_count, 0);
    }

    #[tokio::test]
    async fn import_rejects_more_than_the_max_row_count() {
        let svc = service().await;

        let rows: Vec<ItemImportRow> = (0..(MAX_IMPORT_ROWS + 1))
            .map(|i| ItemImportRow {
                id: None,
                name: format!("Item {i}"),
                price: 1,
                stock: 1,
            })
            .collect();

        let err = svc.import(rows).await.unwrap_err();
        match err {
            BantoError::Validation { field_errors } => {
                assert_eq!(field_errors.len(), 1);
                assert_eq!(field_errors[0].field, "rows");
            }
            other => panic!("expected Validation, got {other:?}"),
        }

        let all = svc.list(ListParams::default()).await.unwrap();
        assert_eq!(all.total_count, 0);
    }

    #[tokio::test]
    async fn import_empty_is_a_no_op_ok() {
        let pool = migrate_memory().await.expect("migrate_memory");
        let (tx, mut rx) = tokio::sync::broadcast::channel(16);
        let svc = ItemsService::new(pool).with_events(tx);

        let result = svc
            .import(Vec::new())
            .await
            .expect("empty import should succeed");
        assert_eq!(result.created, 0);
        assert_eq!(result.updated, 0);
        assert!(result.errors.is_empty());
        assert!(
            rx.try_recv().is_err(),
            "an empty import must not emit a resource_changed event"
        );
    }

    // --- Issue #638: optimistic locking -------------------------------------

    fn input(name: &str, version: Option<i64>) -> ItemInput {
        ItemInput {
            name: name.to_string(),
            price: 10,
            stock: 1,
            version,
        }
    }

    fn conflict_current(result: Result<impl std::fmt::Debug, BantoError>) -> serde_json::Value {
        match result {
            Err(BantoError::Conflict { current, .. }) => current.expect("current row"),
            other => panic!("expected Conflict, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn create_starts_at_version_1_and_ignores_a_sent_version() {
        let svc = service().await;
        let created = svc.create(input("A", Some(42))).await.unwrap();
        assert_eq!(created.version, 1);
        assert_eq!(svc.get(created.id).await.unwrap().version, 1);
    }

    #[tokio::test]
    async fn update_with_the_current_version_applies_and_bumps_it() {
        let svc = service().await;
        let created = svc.create(input("A", None)).await.unwrap();
        let (previous, updated) = svc
            .update_returning_previous(created.id, input("B", Some(1)))
            .await
            .unwrap();
        assert_eq!(previous.version, 1);
        assert_eq!(updated.version, 2);
        assert_eq!(updated.name, "B");
        let again = svc.update(created.id, input("C", Some(2))).await.unwrap();
        assert_eq!(again.version, 3);
    }

    #[tokio::test]
    async fn update_with_a_stale_version_conflicts_with_the_current_row_and_changes_nothing() {
        let svc = service().await;
        let created = svc.create(input("A", None)).await.unwrap();
        let theirs = svc
            .update(created.id, input("Theirs", Some(1)))
            .await
            .unwrap();
        let (tx, mut rx) = broadcast::channel(4);
        let svc = svc.with_events(tx);

        let current = conflict_current(svc.update(created.id, input("Mine", Some(1))).await);
        assert_eq!(current, serde_json::to_value(&theirs).unwrap());
        assert_eq!(current["version"], 2);
        assert_eq!(svc.get(created.id).await.unwrap(), theirs);
        assert!(rx.try_recv().is_err(), "a conflict must not emit an event");
    }

    #[tokio::test]
    async fn update_edge_versions_all_conflict() {
        let svc = service().await;
        let created = svc.create(input("A", None)).await.unwrap();
        for version in [0, -1, 2, i64::MAX, i64::MIN] {
            conflict_current(svc.update(created.id, input("X", Some(version))).await);
        }
        assert_eq!(svc.get(created.id).await.unwrap().version, 1);
    }

    #[tokio::test]
    async fn update_without_a_version_overwrites_and_still_bumps() {
        let svc = service().await;
        let created = svc.create(input("A", None)).await.unwrap();
        svc.update(created.id, input("B", Some(1))).await.unwrap();
        let overwritten = svc.update(created.id, input("C", None)).await.unwrap();
        assert_eq!(overwritten.name, "C");
        assert_eq!(overwritten.version, 3);
    }

    #[tokio::test]
    async fn update_missing_id_with_a_version_is_not_found_not_conflict() {
        let svc = service().await;
        let result = svc.update(999_999, input("X", Some(1))).await;
        assert!(
            matches!(result, Err(BantoError::NotFound { .. })),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn the_version_wraps_to_1_at_i64_max_instead_of_overflowing() {
        let svc = service().await;
        let created = svc.create(input("A", None)).await.unwrap();
        // Refutable only with the `postgres` feature on.
        #[allow(irrefutable_let_patterns)]
        let Db::Sqlite(pool) = &svc.db
        else {
            unreachable!("migrate_memory is SQLite")
        };
        sqlx::query("UPDATE items SET version = ? WHERE id = ?")
            .bind(i64::MAX)
            .bind(created.id)
            .execute(pool)
            .await
            .unwrap();
        let updated = svc
            .update(created.id, input("B", Some(i64::MAX)))
            .await
            .unwrap();
        assert_eq!(updated.version, 1);
    }

    #[tokio::test]
    async fn concurrent_updates_with_the_same_version_let_exactly_one_win() {
        let svc = service().await;
        let created = svc.create(input("A", None)).await.unwrap();
        let (a, b) = tokio::join!(
            svc.update(created.id, input("First", Some(1))),
            svc.update(created.id, input("Second", Some(1))),
        );
        let wins = [a.is_ok(), b.is_ok()].iter().filter(|ok| **ok).count();
        assert_eq!(wins, 1, "a: {a:?} / b: {b:?}");
        let loser = if a.is_ok() { b } else { a };
        assert!(matches!(loser, Err(BantoError::Conflict { .. })));
        assert_eq!(svc.get(created.id).await.unwrap().version, 2);
    }

    #[tokio::test]
    async fn delete_with_the_current_version_removes_the_row() {
        let svc = service().await;
        let created = svc.create(input("A", None)).await.unwrap();
        let removed = svc
            .delete_returning_previous(created.id, Some(1))
            .await
            .unwrap();
        assert_eq!(removed, created);
        assert!(matches!(
            svc.get(created.id).await,
            Err(BantoError::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn delete_with_a_stale_version_conflicts_and_keeps_the_row() {
        let svc = service().await;
        let created = svc.create(input("A", None)).await.unwrap();
        let theirs = svc.update(created.id, input("Theirs", None)).await.unwrap();
        let (tx, mut rx) = broadcast::channel(4);
        let svc = svc.with_events(tx);
        let current = conflict_current(svc.delete_returning_previous(created.id, Some(1)).await);
        assert_eq!(current, serde_json::to_value(&theirs).unwrap());
        assert_eq!(svc.get(created.id).await.unwrap(), theirs);
        assert!(rx.try_recv().is_err(), "a conflict must not emit an event");
    }

    #[tokio::test]
    async fn delete_without_a_version_overwrites() {
        let svc = service().await;
        let created = svc.create(input("A", None)).await.unwrap();
        svc.update(created.id, input("B", None)).await.unwrap();
        svc.delete_returning_previous(created.id, None)
            .await
            .unwrap();
        assert!(matches!(
            svc.get(created.id).await,
            Err(BantoError::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn delete_missing_id_with_a_version_is_not_found_not_conflict() {
        let svc = service().await;
        let result = svc.delete_returning_previous(999_999, Some(1)).await;
        assert!(
            matches!(result, Err(BantoError::NotFound { .. })),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn import_update_overwrites_without_a_check_but_bumps_the_version() {
        let svc = service().await;
        let created = svc.create(input("A", None)).await.unwrap();
        let result = svc
            .import(vec![
                ItemImportRow {
                    id: Some(created.id),
                    name: "Imported".to_string(),
                    price: 5,
                    stock: 5,
                },
                ItemImportRow {
                    id: None,
                    name: "New".to_string(),
                    price: 5,
                    stock: 5,
                },
            ])
            .await
            .unwrap();
        assert!(result.errors.is_empty());
        assert_eq!(svc.get(created.id).await.unwrap().version, 2);
        let rows = svc.list(ListParams::default()).await.unwrap().rows;
        let new_row = rows.iter().find(|r| r.name == "New").unwrap();
        assert_eq!(new_row.version, 1);
        // A form still holding version 1 now conflicts.
        conflict_current(svc.update(created.id, input("Mine", Some(1))).await);
    }

    #[test]
    fn item_input_version_is_optional_on_the_wire() {
        let without: ItemInput =
            serde_json::from_value(serde_json::json!({ "name": "A", "price": 1, "stock": 1 }))
                .unwrap();
        assert_eq!(without.version, None);
        let null: ItemInput = serde_json::from_value(
            serde_json::json!({ "name": "A", "price": 1, "stock": 1, "version": null }),
        )
        .unwrap();
        assert_eq!(null.version, None);
        let some: ItemInput = serde_json::from_value(serde_json::json!({
            "name": "A", "price": 1, "stock": 1, "version": 7, "updatedAt": "2031-01-01"
        }))
        .unwrap();
        assert_eq!(some.version, Some(7));
    }

    // --- Issue #713: bulk delete -------------------------------------------

    fn ids_target(items: &[(i64, Option<i64>)]) -> BulkDeleteTarget {
        BulkDeleteTarget::Ids {
            items: items
                .iter()
                .map(|&(id, version)| BulkDeleteItem { id, version })
                .collect(),
        }
    }

    async fn total(svc: &ItemsService) -> u64 {
        svc.list(ListParams::default()).await.unwrap().total_count
    }

    #[tokio::test]
    async fn bulk_delete_by_ids_removes_exactly_those_rows_with_one_event() {
        let svc = service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();
        let keep = svc.create(input("Keep", None)).await.unwrap();
        let (tx, mut rx) = broadcast::channel(8);
        let svc = svc.with_events(tx);

        // `b` carries no version: not checked, like a single delete.
        let deleted = svc
            .bulk_delete(&ids_target(&[(a.id, Some(1)), (b.id, None)]))
            .await
            .unwrap();
        assert_eq!(deleted, vec![a.id, b.id]);
        assert_eq!(total(&svc).await, 1);
        assert!(svc.get(keep.id).await.is_ok());
        rx.try_recv().expect("one event for the whole request");
        assert!(rx.try_recv().is_err(), "not one event per row");
    }

    #[tokio::test]
    async fn bulk_delete_by_ids_is_all_or_nothing() {
        let svc = service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();
        let b = svc.update(b.id, input("B2", Some(1))).await.unwrap();
        assert_eq!(b.version, 2);
        let (tx, mut rx) = broadcast::channel(8);
        let svc = svc.with_events(tx);

        // A stale version on the LAST row still refuses the first one.
        let current = conflict_current(
            svc.bulk_delete(&ids_target(&[(a.id, Some(1)), (b.id, Some(1))]))
                .await,
        );
        assert_eq!(current["id"], b.id);
        assert_eq!(current["version"], 2);
        assert_eq!(total(&svc).await, 2);

        // A row that is already gone is a conflict too (no `current`).
        let missing = svc
            .bulk_delete(&ids_target(&[(a.id, Some(1)), (9_999, Some(1))]))
            .await;
        assert!(
            matches!(missing, Err(BantoError::Conflict { current: None, .. })),
            "{missing:?}"
        );
        assert_eq!(total(&svc).await, 2);
        assert!(rx.try_recv().is_err(), "a conflict must not emit an event");

        svc.bulk_delete(&ids_target(&[(a.id, Some(1)), (b.id, Some(2))]))
            .await
            .unwrap();
        assert_eq!(total(&svc).await, 0);
    }

    #[tokio::test]
    async fn bulk_delete_by_ids_spans_more_than_one_chunk() {
        let svc = service().await;
        let rows = (0..BULK_DELETE_CHUNK + 100)
            .map(|n| ItemImportRow {
                id: None,
                name: format!("Row {n}"),
                price: 1,
                stock: 1,
            })
            .collect();
        assert!(svc.import(rows).await.unwrap().errors.is_empty());
        let keep = svc.create(input("Keep", None)).await.unwrap();
        let all = svc.list(ListParams::default()).await.unwrap().rows;
        let target: Vec<(i64, Option<i64>)> = all
            .iter()
            .filter(|row| row.id != keep.id)
            .map(|row| (row.id, Some(row.version)))
            .collect();

        let deleted = svc.bulk_delete(&ids_target(&target)).await.unwrap();
        assert_eq!(deleted.len(), BULK_DELETE_CHUNK + 100);
        assert_eq!(total(&svc).await, 1);
    }

    #[tokio::test]
    async fn bulk_delete_rejects_empty_oversized_and_duplicate_targets() {
        let svc = service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let over = MAX_BULK_DELETE_ROWS as i64 + 1;
        let too_many: Vec<(i64, Option<i64>)> = (1..=over).map(|id| (id, None)).collect();
        for target in [
            ids_target(&[]),
            ids_target(&too_many),
            ids_target(&[(a.id, Some(1)), (a.id, Some(1))]),
        ] {
            let result = svc.bulk_delete(&target).await;
            assert!(
                matches!(result, Err(BantoError::BadRequest(_))),
                "{result:?}"
            );
        }
        assert_eq!(total(&svc).await, 1);
    }

    #[test]
    fn bulk_delete_target_wire_shape() {
        let ids: BulkDeleteTarget = serde_json::from_value(json!({
            "kind": "ids", "items": [{ "id": 1, "version": 3 }, { "id": 2 }]
        }))
        .unwrap();
        assert_eq!(ids, ids_target(&[(1, Some(3)), (2, None)]));
        // Neither a filter target (removed on purpose: a confirmed count
        // cannot tell a swapped row) nor an unknown kind is accepted.
        for bad in [
            json!({ "kind": "filter", "filters": [], "expectedCount": 2 }),
            json!({ "kind": "all" }),
        ] {
            assert!(serde_json::from_value::<BulkDeleteTarget>(bad).is_err());
        }
        assert_eq!(
            serde_json::to_value(BulkDeleteResult {
                deleted: 2,
                trash_ids: None
            })
            .unwrap(),
            json!({ "deleted": 2 })
        );
        // Issue #1361: the trash ids ride along only when there are any.
        assert_eq!(
            serde_json::to_value(BulkDeleteResult {
                deleted: 2,
                trash_ids: Some(vec![7, 8])
            })
            .unwrap(),
            json!({ "deleted": 2, "trashIds": [7, 8] })
        );
        assert_eq!(
            serde_json::to_value(DeleteResult { trash_id: 7 }).unwrap(),
            json!({ "trashId": 7 })
        );
        assert_eq!(
            serde_json::from_value::<RestoreRequest>(json!({ "trashIds": [7, 8] })).unwrap(),
            RestoreRequest {
                trash_ids: vec![7, 8]
            }
        );
    }

    #[test]
    fn bulk_delete_detail_bounds_ids() {
        assert_eq!(
            item_bulk_delete_detail(
                &ids_target(&[(1, Some(1)), (2, None)]),
                &[1, 2],
                Some(json!({ "attachmentsRemoved": 3 })),
            ),
            json!({ "mode": "ids", "count": 2, "ids": [1, 2], "attachmentsRemoved": 3 })
        );

        let many: Vec<i64> = (1..=BULK_DELETE_AUDIT_IDS as i64 + 1).collect();
        let truncated = item_bulk_delete_detail(&ids_target(&[]), &many, None);
        assert_eq!(truncated["count"], many.len());
        assert_eq!(
            truncated["ids"].as_array().unwrap().len(),
            BULK_DELETE_AUDIT_IDS
        );
        assert_eq!(truncated["idsTruncated"], true);
        assert!(truncated.get("changes").is_none(), "`changes` is reserved");

        assert!(truncated.get("filters").is_none());
    }

    // --- Issue #1362: bulk update --------------------------------------------

    fn bulk_request(items: &[(i64, i64)], changes: serde_json::Value) -> BulkUpdateRequest {
        let items: Vec<serde_json::Value> = items
            .iter()
            .map(|&(id, version)| json!({ "id": id, "version": version }))
            .collect();
        BulkUpdateRequest::from_value(json!({ "kind": "ids", "items": items, "changes": changes }))
            .expect("a well-formed request")
    }

    /// `n` rows (price 1, stock 1, version 1), as `(id, version)`.
    async fn seeded(svc: &ItemsService, n: usize) -> Vec<(i64, i64)> {
        let rows = (0..n)
            .map(|i| ItemImportRow {
                id: None,
                name: format!("Row {i}"),
                price: 1,
                stock: 1,
            })
            .collect();
        assert!(svc.import(rows).await.unwrap().errors.is_empty());
        let all = svc.list(ListParams::default()).await.unwrap().rows;
        assert_eq!(all.len(), n);
        all.iter().map(|row| (row.id, row.version)).collect()
    }

    async fn all_rows(svc: &ItemsService) -> Vec<Item> {
        let mut rows = svc.list(ListParams::default()).await.unwrap().rows;
        rows.sort_by_key(|row| row.id);
        rows
    }

    #[tokio::test]
    async fn bulk_update_sets_only_the_sent_fields_with_one_event() {
        let svc = service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();
        let keep = svc.create(input("Keep", None)).await.unwrap();
        let (tx, mut rx) = broadcast::channel(8);
        let svc = svc.with_events(tx).with_today(fixed_today);

        // One field; the rows are named in the other order than their ids.
        let updated = svc
            .bulk_update(&bulk_request(
                &[(b.id, 1), (a.id, 1)],
                json!({ "stock": 0 }),
            ))
            .await
            .unwrap();
        assert_eq!(updated.unchanged, 0);
        let ids: Vec<i64> = updated.changed.iter().map(|(_, after)| after.id).collect();
        assert_eq!(ids, vec![a.id, b.id], "in the order of the ids");
        for (before, after) in &updated.changed {
            assert_eq!((before.price, before.stock, before.version), (10, 1, 1));
            assert_eq!((after.price, after.stock, after.version), (10, 0, 2));
            assert_eq!(after.name, before.name);
            assert_eq!(after.updated_at, "2031-02-03");
            assert_eq!(&svc.get(after.id).await.unwrap(), after);
        }
        assert_eq!(svc.get(keep.id).await.unwrap(), keep);
        rx.try_recv().expect("one event for the whole request");
        assert!(rx.try_recv().is_err(), "not one event per row");

        // Several fields at once.
        let updated = svc
            .bulk_update(&bulk_request(
                &[(a.id, 2), (b.id, 2)],
                json!({ "price": 500, "stock": 7 }),
            ))
            .await
            .unwrap();
        assert_eq!(BulkUpdateResult::from(&updated).updated, 2);
        for id in [a.id, b.id] {
            let row = svc.get(id).await.unwrap();
            assert_eq!((row.price, row.stock, row.version), (500, 7, 3));
        }
    }

    /// A row that already has the values is not written: its version and
    /// `updated_at` stay, and it is counted as `unchanged`.
    #[tokio::test]
    async fn bulk_update_leaves_a_row_that_already_has_the_values_alone() {
        let svc = service().await;
        let same = svc.create(input("Same", None)).await.unwrap();
        let other = svc
            .create(ItemInput {
                name: "Other".to_string(),
                price: 10,
                stock: 5,
                version: None,
            })
            .await
            .unwrap();
        let (tx, mut rx) = broadcast::channel(8);
        let svc = svc.with_events(tx).with_today(fixed_today);

        // `same` already has stock 1 (and price 10); `other` does not.
        let request = bulk_request(
            &[(same.id, 1), (other.id, 1)],
            json!({ "price": 10, "stock": 1 }),
        );
        let updated = svc.bulk_update(&request).await.unwrap();
        assert_eq!(updated.unchanged, 1);
        assert_eq!(updated.changed.len(), 1);
        assert_eq!(updated.changed[0].1.id, other.id);
        assert_eq!(
            serde_json::to_value(BulkUpdateResult::from(&updated)).unwrap(),
            json!({ "updated": 1, "unchanged": 1 })
        );
        assert_eq!(
            svc.get(same.id).await.unwrap(),
            same,
            "version and date stay"
        );
        assert_ne!(same.updated_at, "2031-02-03");
        rx.try_recv().expect("one event");

        // Every row already has the values: nothing is written, no event.
        let again = bulk_request(
            &[(same.id, 1), (other.id, 2)],
            json!({ "price": 10, "stock": 1 }),
        );
        let before = all_rows(&svc).await;
        let updated = svc.bulk_update(&again).await.unwrap();
        assert_eq!((updated.changed.len(), updated.unchanged), (0, 2));
        assert_eq!(all_rows(&svc).await, before);
        assert!(rx.try_recv().is_err(), "nothing written, no event");
        assert!(item_bulk_update_audit_rows(&updated).is_empty());
    }

    #[tokio::test]
    async fn bulk_update_is_all_or_nothing() {
        let svc = trash_service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();
        let b = svc.update(b.id, input("B2", Some(1))).await.unwrap();
        let trashed = svc.create(input("Trashed", None)).await.unwrap();
        svc.delete_as(trashed.id, None, Some("alice"))
            .await
            .unwrap();
        let (tx, mut rx) = broadcast::channel(8);
        let svc = svc.with_events(tx);
        let before = all_rows(&svc).await;

        // One stale version - on the LAST row - refuses the first one too.
        let current = conflict_current(
            svc.bulk_update(&bulk_request(
                &[(a.id, 1), (b.id, 1)],
                json!({ "stock": 0 }),
            ))
            .await,
        );
        assert_eq!(current["id"], b.id);
        assert_eq!(current["version"], 2);
        assert_eq!(all_rows(&svc).await, before);

        // A row that is gone, or in the trash, is a conflict (no `current`).
        for gone in [9_999, trashed.id] {
            let missing = svc
                .bulk_update(&bulk_request(
                    &[(a.id, 1), (gone, 1)],
                    json!({ "stock": 0 }),
                ))
                .await;
            assert!(
                matches!(missing, Err(BantoError::Conflict { current: None, .. })),
                "{missing:?}"
            );
            assert_eq!(all_rows(&svc).await, before);
        }
        assert!(rx.try_recv().is_err(), "a refusal must not emit an event");

        svc.bulk_update(&bulk_request(
            &[(a.id, 1), (b.id, 2)],
            json!({ "stock": 0 }),
        ))
        .await
        .unwrap();
        assert_eq!(svc.get(a.id).await.unwrap().stock, 0);
        assert_eq!(svc.get(b.id).await.unwrap().stock, 0);
    }

    /// The rules are a single update's. A violation on a field of `changes`
    /// is that field's error; a row that breaks a rule on another field is
    /// named in an error on `items`. Either way no row changes.
    #[tokio::test]
    async fn bulk_update_checks_each_row_with_the_rules_of_a_single_update() {
        let svc = service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();
        let before = all_rows(&svc).await;

        let field_errors = |result: Result<BulkUpdated, BantoError>| match result {
            Err(BantoError::Validation { field_errors }) => field_errors,
            other => panic!("expected Validation, got {other:?}"),
        };
        let single = match svc
            .update(
                a.id,
                ItemInput {
                    name: "A".to_string(),
                    price: MAX_PRICE + 1,
                    stock: -1,
                    version: None,
                },
            )
            .await
        {
            Err(BantoError::Validation { field_errors }) => field_errors,
            other => panic!("expected Validation, got {other:?}"),
        };
        let errors = field_errors(
            svc.bulk_update(&bulk_request(
                &[(a.id, 1), (b.id, 1)],
                json!({ "price": MAX_PRICE + 1, "stock": -1 }),
            ))
            .await,
        );
        let pairs = |errors: &[FieldError]| -> Vec<(String, String)> {
            errors
                .iter()
                .map(|e| (e.field.clone(), e.message.clone()))
                .collect()
        };
        assert_eq!(errors.len(), 2);
        assert_eq!(
            pairs(&errors),
            pairs(&single),
            "the same errors as a single update"
        );
        assert_eq!(all_rows(&svc).await, before);

        // A row that was outside the rules before (written past the service).
        let pool = svc.db.as_sqlite().unwrap();
        let odd: i64 = sqlx::query_scalar(
            "INSERT INTO items (name, price, stock, updated_at) \
             VALUES ('', 1, 1, '2020-01-01') RETURNING id",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        let before = all_rows(&svc).await;
        let errors = field_errors(
            svc.bulk_update(&bulk_request(&[(a.id, 1), (odd, 1)], json!({ "stock": 0 })))
                .await,
        );
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].field, "items");
        assert!(
            errors[0].message.contains(&format!("行 {odd}:")) && errors[0].message.contains("name"),
            "{errors:?}"
        );
        assert_eq!(
            all_rows(&svc).await,
            before,
            "the valid row is not written either"
        );
    }

    #[tokio::test]
    async fn bulk_update_takes_exactly_the_limit_and_refuses_one_more() {
        let svc = service().await;
        let mut rows = seeded(&svc, MAX_BULK_UPDATE_ROWS + 1).await;
        // Not in the order of the ids, and across more than one chunk.
        rows.reverse();

        let over = svc
            .bulk_update(&bulk_request(&rows, json!({ "stock": 0 })))
            .await;
        assert!(matches!(over, Err(BantoError::BadRequest(_))), "{over:?}");
        assert!(all_rows(&svc).await.iter().all(|row| row.stock == 1));

        let updated = svc
            .bulk_update(&bulk_request(
                &rows[..MAX_BULK_UPDATE_ROWS],
                json!({ "stock": 0 }),
            ))
            .await
            .unwrap();
        assert_eq!(updated.changed.len(), MAX_BULK_UPDATE_ROWS);
        assert!(updated
            .changed
            .windows(2)
            .all(|pair| pair[0].1.id < pair[1].1.id));
        let after = all_rows(&svc).await;
        assert_eq!(after.iter().filter(|row| row.stock == 0).count(), 1_000);
        assert_eq!(after.iter().filter(|row| row.version == 2).count(), 1_000);
        // The one row left out is the first id (the last of the reversed list).
        assert_eq!((after[0].stock, after[0].version), (1, 1));
    }

    #[tokio::test]
    async fn bulk_update_rejects_empty_and_duplicate_requests() {
        let svc = service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        for request in [
            bulk_request(&[], json!({ "stock": 0 })),
            bulk_request(&[(a.id, 1)], json!({})),
            bulk_request(&[(a.id, 1), (a.id, 1)], json!({ "stock": 0 })),
        ] {
            let result = svc.bulk_update(&request).await;
            assert!(
                matches!(result, Err(BantoError::BadRequest(_))),
                "{result:?}"
            );
        }
        assert_eq!(svc.get(a.id).await.unwrap(), a);
    }

    /// An absent field is left alone; `null`, an unknown field, a missing
    /// version and another `kind` are refused (400), wherever they are.
    #[test]
    fn bulk_update_request_wire_shape() {
        let ok = BulkUpdateRequest::from_value(json!({
            "kind": "ids",
            "items": [{ "id": 1, "version": 3 }],
            "changes": { "stock": 0 },
        }))
        .unwrap();
        assert_eq!(
            ok,
            BulkUpdateRequest::Ids {
                items: vec![BulkUpdateItem { id: 1, version: 3 }],
                changes: ItemBulkChanges {
                    price: None,
                    stock: Some(0),
                },
            }
        );
        let item = json!([{ "id": 1, "version": 3 }]);
        for bad in [
            // `null` is not "leave it alone".
            json!({ "kind": "ids", "items": item, "changes": { "stock": null } }),
            json!({ "kind": "ids", "items": item, "changes": { "price": null, "stock": 0 } }),
            // A field that may not be set in bulk, and a typo.
            json!({ "kind": "ids", "items": item, "changes": { "name": "x" } }),
            json!({ "kind": "ids", "items": item, "changes": { "stock": 0, "id": 2 } }),
            json!({ "kind": "ids", "items": item, "changes": { "stok": 0 } }),
            json!({ "kind": "ids", "items": item, "changes": { "stock": "0" } }),
            // The version is required.
            json!({ "kind": "ids", "items": [{ "id": 1 }], "changes": { "stock": 0 } }),
            json!({ "kind": "ids", "items": [{ "id": 1, "version": null }], "changes": { "stock": 0 } }),
            json!({ "kind": "ids", "items": [{ "id": 1, "version": 3, "x": 1 }], "changes": { "stock": 0 } }),
            // The envelope.
            json!({ "kind": "ids", "items": item, "changes": { "stock": 0 }, "filters": [] }),
            json!({ "kind": "ids", "items": item }),
            json!({ "kind": "ids", "changes": { "stock": 0 } }),
            json!({ "kind": "filter", "items": item, "changes": { "stock": 0 } }),
            json!({ "items": item, "changes": { "stock": 0 } }),
            json!([]),
        ] {
            let result = BulkUpdateRequest::from_value(bad.clone());
            assert!(
                matches!(result, Err(BantoError::BadRequest(_))),
                "{bad}: {result:?}"
            );
        }
    }

    /// One audit row a written row: a single update's detail plus the same
    /// `bulk.id` and the number of written rows.
    #[tokio::test]
    async fn bulk_update_audit_rows_are_a_single_updates_detail_plus_the_bulk_mark() {
        let svc = service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();
        let same = svc
            .create(ItemInput {
                name: "Same".to_string(),
                price: 10,
                stock: 0,
                version: None,
            })
            .await
            .unwrap();
        let updated = svc
            .bulk_update(&bulk_request(
                &[(a.id, 1), (b.id, 1), (same.id, 1)],
                json!({ "stock": 0 }),
            ))
            .await
            .unwrap();

        let rows = item_bulk_update_audit_rows(&updated);
        let ids: Vec<&str> = rows.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, vec![a.id.to_string(), b.id.to_string()]);
        let details: Vec<&serde_json::Value> =
            rows.iter().map(|(_, d)| d.as_ref().unwrap()).collect();
        let bulk_id = details[0]["bulk"]["id"].as_str().unwrap();
        assert_eq!(bulk_id.len(), 36);
        for (detail, (before, after)) in details.iter().zip(&updated.changed) {
            assert_eq!(detail["bulk"], json!({ "id": bulk_id, "count": 2 }));
            let mut single = item_update_detail(before, after);
            single["bulk"] = detail["bulk"].clone();
            assert_eq!(**detail, single);
            assert_eq!(
                detail["changes"],
                json!([{ "field": "stock", "before": 1, "after": 0 }])
            );
        }
        // Another request gets another id.
        let other = item_bulk_update_audit_rows(&updated);
        assert_ne!(other[0].1.as_ref().unwrap()["bulk"]["id"], bulk_id);
    }

    #[test]
    fn bulk_rows_are_locked_in_the_order_of_their_ids() {
        assert_eq!(
            ids_in_lock_order([7, 2, 9, 1].into_iter()),
            vec![1, 2, 7, 9]
        );
    }

    /// Not a pass/fail timing: prints how long 1,000 rows take on a file
    /// database, the audit rows included (design §10). Run it with
    /// `cargo test -p admin-template-core --lib bulk_update_timing -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "a measurement, not a check"]
    async fn bulk_update_timing_of_1000_rows_on_a_file_database() {
        let dir = std::env::temp_dir().join(format!("banto-bulk-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::db::init_db(dir.join("timing.db")).await.unwrap();
        let svc = ItemsService::new(db.clone());
        let audit = crate::audit::AuditLogService::new(db);
        let all = svc
            .list(ListParams {
                pagination: Some(Pagination {
                    offset: 0,
                    limit: MAX_BULK_UPDATE_ROWS as u64,
                }),
                ..ListParams::default()
            })
            .await
            .unwrap()
            .rows;
        assert_eq!(all.len(), MAX_BULK_UPDATE_ROWS);
        let rows: Vec<(i64, i64)> = all.iter().map(|row| (row.id, row.version)).collect();
        let actor = banto_admin_services::audit::AuditActor {
            username: "alice".to_string(),
            id: Some(1),
            role: "editor".to_string(),
            kind: "user".to_string(),
            uid: None,
        };
        for round in 0..3 {
            let rows: Vec<(i64, i64)> = rows.iter().map(|&(id, v)| (id, v + round)).collect();
            let request = bulk_request(&rows, json!({ "price": 77 + round, "stock": 900 + round }));
            let started = std::time::Instant::now();
            let updated = svc.bulk_update(&request).await.unwrap();
            let update = started.elapsed();
            let audit_rows = item_bulk_update_audit_rows(&updated);
            assert_eq!(audit_rows.len(), MAX_BULK_UPDATE_ROWS);
            assert!(
                banto_server::routes::record_writes_as(
                    &audit,
                    Some(&actor),
                    "rest",
                    "update",
                    RESOURCE,
                    audit_rows
                )
                .await
            );
            let total = started.elapsed();
            println!(
                "bulk update of {MAX_BULK_UPDATE_ROWS} rows, round {round}: update {update:?}, with audit {total:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Issue #1361: the trash ---------------------------------------------

    async fn trash_service() -> ItemsService {
        service().await.with_trash()
    }

    /// The trash as stored: `(id, resource_id, title, snapshot, deleted_by)`.
    async fn trash_rows(svc: &ItemsService) -> Vec<(i64, String, String, String, Option<String>)> {
        sqlx::query_as(
            "SELECT id, resource_id, title, snapshot, deleted_by FROM trash \
             WHERE resource = 'items' ORDER BY id",
        )
        .fetch_all(svc.db.as_sqlite().expect("sqlite"))
        .await
        .unwrap()
    }

    fn not_in_trash(result: Result<Vec<Item>, BantoError>) -> String {
        match result {
            Err(BantoError::NotFound { resource, id }) if resource == "trash" => id,
            other => panic!("expected NotFound in the trash, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_delete_moves_the_row_to_the_trash_and_restore_puts_the_same_row_back() {
        let svc = trash_service().await.with_today(fixed_today);
        let created = svc.create(input("Alpha", None)).await.unwrap();
        let before = svc
            .update(created.id, input("Alpha 2", Some(1)))
            .await
            .unwrap();
        let other = svc.create(input("Other", None)).await.unwrap();

        let deleted = svc
            .delete_as(before.id, Some(2), Some("alice"))
            .await
            .unwrap();
        assert_eq!(deleted.item, before);
        let trash_id = deleted.trash_id.expect("a trash id");
        assert!(matches!(
            svc.get(before.id).await,
            Err(BantoError::NotFound { .. })
        ));
        let rows = trash_rows(&svc).await;
        assert_eq!(rows.len(), 1);
        let (id, resource_id, title, snapshot, deleted_by) = &rows[0];
        assert_eq!(*id, trash_id);
        assert_eq!(resource_id, &before.id.to_string());
        assert_eq!(title, "Alpha 2");
        assert_eq!(deleted_by.as_deref(), Some("alice"));
        assert_eq!(
            serde_json::from_str::<Item>(snapshot).unwrap(),
            before,
            "the copy is the deleted row"
        );

        // Same id, version, `updated_at` and values - and the version is not
        // bumped, so a form still open on the row saves with the version it read.
        assert_eq!(
            svc.restore(&[trash_id]).await.unwrap(),
            vec![before.clone()]
        );
        assert_eq!(svc.get(before.id).await.unwrap(), before);
        assert!(trash_rows(&svc).await.is_empty());
        svc.update(before.id, input("Alpha 3", Some(2)))
            .await
            .expect("the version read before the delete still saves");

        // A second restore of the same deletion: 404, and nothing changes.
        assert_eq!(
            not_in_trash(svc.restore(&[trash_id]).await),
            trash_id.to_string()
        );
        assert_eq!(total(&svc).await, 2);
        assert_eq!(svc.get(other.id).await.unwrap(), other);
    }

    /// Design §4.2: restore takes the trash id, so an "undo" left over from an
    /// earlier deletion cannot undo a later deletion of the same row.
    #[tokio::test]
    async fn the_undo_of_an_earlier_deletion_cannot_undo_a_later_one() {
        let svc = trash_service().await;
        let item = svc.create(input("Alpha", None)).await.unwrap();
        let first = svc.delete_as(item.id, None, Some("alice")).await.unwrap();
        let first = first.trash_id.unwrap();
        svc.restore(&[first]).await.unwrap();
        let second = svc.delete_as(item.id, None, Some("bob")).await.unwrap();
        let second = second.trash_id.unwrap();
        assert_ne!(first, second, "a trash id is never handed out again");

        assert_eq!(not_in_trash(svc.restore(&[first]).await), first.to_string());
        assert!(matches!(
            svc.get(item.id).await,
            Err(BantoError::NotFound { .. })
        ));
        let rows = trash_rows(&svc).await;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, second);
        assert_eq!(rows[0].4.as_deref(), Some("bob"));
    }

    #[tokio::test]
    async fn a_refused_delete_puts_nothing_in_the_trash() {
        let svc = trash_service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();

        assert!(matches!(
            svc.delete_as(a.id, Some(9), Some("alice")).await,
            Err(BantoError::Conflict { .. })
        ));
        assert!(matches!(
            svc.delete_as(9_999, None, Some("alice")).await,
            Err(BantoError::NotFound { .. })
        ));
        assert!(matches!(
            svc.delete_as(9_999, Some(1), Some("alice")).await,
            Err(BantoError::NotFound { .. })
        ));
        for target in [
            ids_target(&[(a.id, Some(1)), (b.id, Some(9))]),
            ids_target(&[(a.id, Some(1)), (9_999, None)]),
        ] {
            assert!(matches!(
                svc.bulk_delete_as(&target, Some("alice")).await,
                Err(BantoError::Conflict { .. })
            ));
        }
        assert!(trash_rows(&svc).await.is_empty());
        assert_eq!(total(&svc).await, 2);
    }

    /// The delete and its copy are one transaction: when the copy is refused
    /// (here by the trash's one-row-per-record index), the row is not deleted
    /// and the trash is as it was.
    #[tokio::test]
    async fn a_delete_whose_copy_is_refused_deletes_nothing() {
        let svc = trash_service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();
        sqlx::query(
            "INSERT INTO trash (resource, resource_id, title, snapshot, deleted_at) \
             VALUES ('items', ?, 'in the way', '{}', '2026-12-30T00:00:00Z')",
        )
        .bind(b.id.to_string())
        .execute(svc.db.as_sqlite().unwrap())
        .await
        .unwrap();
        let (tx, mut rx) = broadcast::channel(8);
        let svc = svc.with_events(tx);

        assert!(matches!(
            svc.delete_as(b.id, None, Some("alice")).await,
            Err(BantoError::Storage(_))
        ));
        // `a` is deleted and copied before `b`'s copy is refused.
        assert!(matches!(
            svc.bulk_delete_as(&ids_target(&[(a.id, None), (b.id, None)]), Some("alice"))
                .await,
            Err(BantoError::Storage(_))
        ));
        assert_eq!(svc.get(a.id).await.unwrap(), a);
        assert_eq!(svc.get(b.id).await.unwrap(), b);
        let rows = trash_rows(&svc).await;
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].2, "in the way");
        assert!(rx.try_recv().is_err(), "a refused delete emits no event");
    }

    #[tokio::test]
    async fn a_bulk_delete_answers_the_trash_ids_in_the_order_asked() {
        let svc = trash_service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();
        let c = svc.create(input("C", None)).await.unwrap();
        let (tx, mut rx) = broadcast::channel(8);
        let svc = svc.with_events(tx);

        let deleted = svc
            .bulk_delete_as(&ids_target(&[(c.id, Some(1)), (a.id, None)]), Some("alice"))
            .await
            .unwrap();
        assert_eq!(deleted.ids, vec![c.id, a.id]);
        let trash_ids = deleted.trash_ids.clone().expect("trash ids");
        assert_eq!(trash_ids.len(), 2);
        let rows = trash_rows(&svc).await;
        for (trash_id, item) in trash_ids.iter().zip([&c, &a]) {
            let row = rows.iter().find(|row| row.0 == *trash_id).expect("a row");
            assert_eq!(row.1, item.id.to_string());
            assert_eq!(&serde_json::from_str::<Item>(&row.3).unwrap(), item);
            assert_eq!(row.4.as_deref(), Some("alice"));
        }
        assert_eq!(
            serde_json::to_value(BulkDeleteResult::from(&deleted)).unwrap(),
            json!({ "deleted": 2, "trashIds": trash_ids })
        );
        // One event for the resource and one for the trash list.
        let mut resources = Vec::new();
        while let Ok(ServerEvent::ResourceChanged { resource }) = rx.try_recv() {
            resources.push(resource);
        }
        assert_eq!(resources, ["items", "trash"]);

        // Restoring answers the rows in the order asked, too.
        let restored = svc.restore(&[trash_ids[1], trash_ids[0]]).await.unwrap();
        assert_eq!(restored, vec![a.clone(), c.clone()]);
        assert_eq!(total(&svc).await, 3);
        assert_eq!(svc.get(b.id).await.unwrap(), b);
    }

    /// Design §4.3: one row that cannot go back (its id is taken) refuses the
    /// whole restore with the fixed sentence, and every copy stays.
    #[tokio::test]
    async fn a_restore_with_one_row_in_the_way_restores_nothing() {
        let svc = trash_service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B secret", None)).await.unwrap();
        let deleted = svc
            .bulk_delete_as(&ids_target(&[(a.id, None), (b.id, None)]), None)
            .await
            .unwrap();
        let trash_ids = deleted.trash_ids.unwrap();
        let pool = svc.db.as_sqlite().unwrap().clone();
        sqlx::query(
            "INSERT INTO items (id, name, price, stock, updated_at) VALUES (?, 'squatter', 1, 1, '2026-12-30')",
        )
        .bind(b.id)
        .execute(&pool)
        .await
        .unwrap();
        let (tx, mut rx) = broadcast::channel(8);
        let svc = svc.with_events(tx);

        let err = svc.restore(&trash_ids).await.unwrap_err();
        match &err {
            BantoError::Conflict { message, current } => {
                assert_eq!(message, "同じ値の行があるので戻せません");
                assert!(current.is_none());
            }
            other => panic!("expected Conflict, got {other:?}"),
        }
        assert!(!format!("{err:?}").contains("secret"), "{err:?}");
        assert!(matches!(
            svc.get(a.id).await,
            Err(BantoError::NotFound { .. })
        ));
        assert_eq!(svc.get(b.id).await.unwrap().name, "squatter");
        assert_eq!(trash_rows(&svc).await.len(), 2);
        assert!(rx.try_recv().is_err(), "a refused restore emits no event");

        // Once the id is free again, the same request goes through.
        sqlx::query("DELETE FROM items WHERE id = ?")
            .bind(b.id)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(svc.restore(&trash_ids).await.unwrap(), vec![a, b]);
    }

    /// A missing trash id among several: nothing is restored (404 names it).
    #[tokio::test]
    async fn a_restore_naming_a_row_that_is_not_in_the_trash_restores_nothing() {
        let svc = trash_service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let trash_id = svc
            .delete_as(a.id, None, None)
            .await
            .unwrap()
            .trash_id
            .unwrap();
        // Another resource's row is not this service's to restore.
        let foreign: i64 = sqlx::query_scalar(
            "INSERT INTO trash (resource, resource_id, title, snapshot, deleted_at) \
             VALUES ('quotes', '1', 'q', '{}', '2026-12-30T00:00:00Z') RETURNING id",
        )
        .fetch_one(svc.db.as_sqlite().unwrap())
        .await
        .unwrap();

        for missing in [9_999, foreign] {
            assert_eq!(
                not_in_trash(svc.restore(&[trash_id, missing]).await),
                missing.to_string()
            );
        }
        assert!(matches!(
            svc.get(a.id).await,
            Err(BantoError::NotFound { .. })
        ));
        assert_eq!(trash_rows(&svc).await.len(), 1);
    }

    /// Design §4.3: a copy that is not today's `Item` is a 422, stays in the
    /// trash, and the error says nothing of the copy.
    #[tokio::test]
    async fn a_copy_that_no_longer_fits_is_a_validation_error_and_stays_in_the_trash() {
        let svc = trash_service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();
        let trash_ids = svc
            .bulk_delete_as(&ids_target(&[(a.id, None), (b.id, None)]), None)
            .await
            .unwrap()
            .trash_ids
            .unwrap();
        let pool = svc.db.as_sqlite().unwrap().clone();
        let original: String = sqlx::query_scalar("SELECT snapshot FROM trash WHERE id = ?")
            .bind(trash_ids[1])
            .fetch_one(&pool)
            .await
            .unwrap();
        let other_id = json!({
            "id": b.id + 100, "name": "secret", "price": 1, "stock": 1,
            "updatedAt": "2026-12-30", "version": 1
        });
        let older_field = json!({
            "id": b.id, "name": "secret", "price": 1, "stock": 1, "note": "secret",
            "updatedAt": "2026-12-30", "version": 1
        });
        for bad in [
            // An older shape (a field the row needs today is missing).
            json!({ "id": b.id, "name": "secret" }).to_string(),
            // A copy that is not of the record the trash row names.
            other_id.to_string(),
            // A field today's row does not have: its value would be lost.
            older_field.to_string(),
        ] {
            sqlx::query("UPDATE trash SET snapshot = ? WHERE id = ?")
                .bind(&bad)
                .bind(trash_ids[1])
                .execute(&pool)
                .await
                .unwrap();
            let err = svc.restore(&trash_ids).await.unwrap_err();
            match &err {
                BantoError::Validation { field_errors } => {
                    assert_eq!(field_errors.len(), 1);
                    assert_eq!(field_errors[0].field, "trashIds");
                    assert!(field_errors[0].message.contains(&trash_ids[1].to_string()));
                }
                other => panic!("expected Validation, got {other:?}"),
            }
            assert!(!format!("{err:?}").contains("secret"), "{err:?}");
            assert_eq!(total(&svc).await, 0, "the row before it is not restored");
            assert_eq!(trash_rows(&svc).await.len(), 2);
        }
        sqlx::query("UPDATE trash SET snapshot = ? WHERE id = ?")
            .bind(&original)
            .bind(trash_ids[1])
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(svc.restore(&trash_ids).await.unwrap(), vec![a, b]);
    }

    #[tokio::test]
    async fn restore_rejects_empty_oversized_and_duplicate_requests() {
        let svc = trash_service().await;
        let a = svc.create(input("A", None)).await.unwrap();
        let trash_id = svc
            .delete_as(a.id, None, None)
            .await
            .unwrap()
            .trash_id
            .unwrap();
        let oversized: Vec<i64> = (1..=MAX_RESTORE_ROWS as i64 + 1).collect();
        for ids in [vec![], oversized, vec![trash_id, trash_id]] {
            assert!(matches!(
                svc.restore(&ids).await,
                Err(BantoError::BadRequest(_))
            ));
        }
        assert_eq!(trash_rows(&svc).await.len(), 1);
    }

    /// A delete without a version takes no lock before its `DELETE`: whatever
    /// an update that ran just before left in the row is what the copy holds.
    #[tokio::test]
    async fn the_copy_is_the_row_the_delete_removed_not_one_read_earlier() {
        let svc = trash_service().await;
        let created = svc.create(input("Before", None)).await.unwrap();
        let (updated, deleted) = tokio::join!(
            svc.update(created.id, input("After", None)),
            svc.delete_as(created.id, None, None),
        );
        let deleted = deleted.expect("the delete has no version to be stale");
        if let Ok(updated) = &updated {
            assert_eq!(&deleted.item, updated, "the update ran first");
        }
        let rows = trash_rows(&svc).await;
        assert_eq!(
            serde_json::from_str::<Item>(&rows[0].3).unwrap(),
            deleted.item
        );
        let restored = svc.restore(&[deleted.trash_id.unwrap()]).await.unwrap();
        assert_eq!(restored, vec![deleted.item]);
    }

    /// Without `with_trash` nothing changes: no trash id, no copy, the old
    /// wire answer, one event.
    #[tokio::test]
    async fn a_service_without_the_trash_deletes_for_good_as_before() {
        let svc = service().await;
        assert!(!svc.uses_trash());
        assert!(trash_service().await.uses_trash());
        let a = svc.create(input("A", None)).await.unwrap();
        let b = svc.create(input("B", None)).await.unwrap();
        let (tx, mut rx) = broadcast::channel(8);
        let svc = svc.with_events(tx);

        let deleted = svc.delete_as(a.id, Some(1), Some("alice")).await.unwrap();
        assert_eq!(deleted.item, a);
        assert_eq!(deleted.trash_id, None);
        let bulk = svc
            .bulk_delete_as(&ids_target(&[(b.id, None)]), Some("alice"))
            .await
            .unwrap();
        assert_eq!(bulk.trash_ids, None);
        assert_eq!(
            serde_json::to_value(BulkDeleteResult::from(&bulk)).unwrap(),
            json!({ "deleted": 1 })
        );
        assert!(trash_rows(&svc).await.is_empty());
        let mut resources = Vec::new();
        while let Ok(ServerEvent::ResourceChanged { resource }) = rx.try_recv() {
            resources.push(resource);
        }
        assert_eq!(resources, ["items", "items"]);
    }

    #[test]
    fn restore_detail_lists_row_ids_and_nothing_of_the_rows() {
        let item = |id: i64| Item {
            id,
            name: format!("secret {id}"),
            price: 1,
            stock: 1,
            updated_at: "2026-12-30".into(),
            version: 3,
        };
        let one = [item(7)];
        assert_eq!(item_restore_detail(&one), json!({ "count": 1, "ids": [7] }));
        assert_eq!(item_restore_entity_id(&one).as_deref(), Some("7"));
        let two = [item(7), item(9)];
        assert_eq!(
            item_restore_detail(&two),
            json!({ "count": 2, "ids": [7, 9] })
        );
        assert_eq!(item_restore_entity_id(&two), None);

        let many: Vec<Item> = (1..=BULK_DELETE_AUDIT_IDS as i64 + 1).map(item).collect();
        let truncated = item_restore_detail(&many);
        assert_eq!(truncated["count"], many.len());
        assert_eq!(
            truncated["ids"].as_array().unwrap().len(),
            BULK_DELETE_AUDIT_IDS
        );
        assert_eq!(truncated["idsTruncated"], true);
        assert!(!truncated.to_string().contains("secret"));
    }
}
