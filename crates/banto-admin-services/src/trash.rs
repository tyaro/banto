//! The trash (Issue #1361, docs/design/trash-design.md §4): where a
//! resource's service keeps a deleted row's copy until it is restored or
//! purged.
//!
//! The table (`trash`) holds one row per deleted record: which record
//! (`resource`, `resource_id` - unique as a pair), the name the list shows
//! (`title`), the copy (`snapshot`, JSON text) and who deleted it when. The
//! row's `id` names **one deletion**: restoring and purging point at it, not
//! at the record's id, and it is never handed out again - so a stale "undo"
//! of an earlier deletion cannot undo a later deletion of the same record.
//!
//! The table is owned by the app (conventions §11): its DDL is the app's
//! migration `0026_trash.sql` (`0011_trash.sql` in the joining app's set), and
//! the tests here re-state it inline.
//!
//! ## What the caller keeps
//!
//! - **One transaction.** [`put_on_sqlite`] / [`take_on_sqlite`] (and the
//!   PostgreSQL twins) run on the connection of the caller's own sqlx
//!   transaction (`&mut *tx`), like `audit::record_on_sqlite`: the copy goes
//!   in with the `DELETE` of the row it copies, and comes out with the
//!   `INSERT` that restores it. Each call is all-or-nothing by itself (a
//!   savepoint), so an `Err` leaves the caller's transaction as it was - but
//!   the caller still decides the transaction, and must not commit a delete
//!   whose copy was refused.
//! - **Authorization is the wiring's.** Like every service here (conventions
//!   §2) nothing in this module knows roles: who may restore, list or purge is
//!   checked by the REST route / Tauri command.
//! - **The copy stays inside.** `snapshot` holds a whole row, so it is in no
//!   wire type ([`TrashListItem`] has no such field), in no `Debug` output and
//!   in no error text of this module. A caller must not put it in an audit
//!   `detail` or a response either.
//!
//! ## Purging is two steps
//!
//! Removing a row for good also removes the record's attachments, which are
//! files and not part of any transaction. So: (1) [`TrashService::begin_purge`]
//! (or [`TrashService::begin_purge_expired`]) marks the row (`purging_at`),
//! empties its `snapshot`, `title` and `deleted_by` and commits - from here
//! the row cannot be restored, is not listed, and holds nothing of the record
//! but its resource, id and times; (2) the wiring removes the record's
//! attachments; (3) [`TrashService::finish_purge`] deletes the row, but only
//! once it has been marked for [`PURGE_GRACE_HOURS`] - and the wiring only
//! asks for it when no attachment row of the record is left. Until then every
//! clean-up gets the row from [`TrashService::pending_purges`] and repeats
//! (2): an upload that was under way when the purge began may still add an
//! attachment, and the marked row is what lets a clean-up find it.
//!
//! ## Time
//!
//! `deleted_at` is the host's clock as ISO 8601 UTC text
//! (`2026-12-30T12:34:56Z`, the same text `banto-attachments` writes into
//! `created_at`). Every value has the same width, so the retention purge
//! ([`TrashService::begin_purge_expired`]) compares the text in both dialects.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::time::{Duration, SystemTime};

use banto_core::datetime::iso8601_utc_from_system_time;
use banto_core::{BantoError, ListParams, ListResult};
use banto_storage::{ColumnMap, Db};
use serde::Serialize;
use sqlx::{Connection, QueryBuilder, Sqlite};

/// How long a row is kept in the trash at least: after this
/// [`TrashService::begin_purge_expired`] removes it at the next clean-up
/// (design T5: a constant, changed in code). Not a promise that the row is
/// gone at that moment - until a clean-up runs it can still be restored.
pub const RETENTION_DAYS: u64 = 30;

/// How long a row marked by [`TrashService::begin_purge`] is kept at least
/// before [`TrashService::finish_purge`] deletes it (design §7): the time in
/// which an upload that raced the purge can still leave an attachment for the
/// next clean-up to find.
pub const PURGE_GRACE_HOURS: u64 = 24;

/// The `resource` of the [`BantoError::NotFound`] this module returns when a
/// requested row is not in the trash (already restored, or purged).
pub const RESOURCE: &str = "trash";

/// Rows per `INSERT` in a put: six binds a row, under the 999-bind limit of
/// an older SQLite.
const PUT_CHUNK: usize = 100;
const PUT_BINDS_PER_ROW: usize = 6;
/// Ids per `IN (...)` list (plus one bind for `resource`), under the same
/// limit.
const ID_CHUNK: usize = 900;
/// Rows one statement of the retention purge marks.
pub const PURGE_BATCH: i64 = 500;

const SQLITE_BIND_LIMIT: usize = 999;
const _: () = assert!(PUT_CHUNK * PUT_BINDS_PER_ROW <= SQLITE_BIND_LIMIT);
const _: () = assert!(ID_CHUNK < SQLITE_BIND_LIMIT);

/// One row to put in the trash.
#[derive(Clone)]
pub struct TrashEntry {
    /// The deleted row's id as text (the shape `attachments.resource_id`
    /// uses). Distinct within one put.
    pub resource_id: String,
    /// The name the trash list shows and searches (`items`: its `name`).
    pub title: String,
    /// The row's copy (child rows included), as the owning service will read
    /// it back when restoring. Never leaves the process.
    pub snapshot: serde_json::Value,
}

impl fmt::Debug for TrashEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrashEntry")
            .field("resource_id", &self.resource_id)
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

/// A row taken out of the trash ([`take_on_sqlite`]). Deliberately not
/// `Serialize`: it carries the copy.
#[derive(Clone, PartialEq)]
pub struct TrashedRow {
    /// The trash id the row had (one deletion).
    pub id: i64,
    pub resource: String,
    pub resource_id: String,
    pub title: String,
    /// The copy, as it was put.
    pub snapshot: serde_json::Value,
    pub deleted_at: String,
    pub deleted_by: Option<String>,
}

impl fmt::Debug for TrashedRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrashedRow")
            .field("id", &self.id)
            .field("resource", &self.resource)
            .field("resource_id", &self.resource_id)
            .field("title", &self.title)
            .field("deleted_at", &self.deleted_at)
            .field("deleted_by", &self.deleted_by)
            .finish_non_exhaustive()
    }
}

/// One row of the trash list ([`TrashService::list`]): everything but the
/// copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TrashListItem {
    /// The trash id: what restoring and purging point at.
    pub id: i64,
    pub resource: String,
    pub resource_id: String,
    pub title: String,
    /// ISO 8601 UTC (`2026-12-30T12:34:56Z`).
    pub deleted_at: String,
    /// Username snapshot, display only.
    pub deleted_by: Option<String>,
}

/// A row that is being removed for good ([`TrashService::begin_purge`],
/// [`TrashService::begin_purge_expired`], [`TrashService::pending_purges`]):
/// what the wiring needs to remove the record's attachments, to write the
/// audit entry, and to finish ([`TrashService::finish_purge`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PurgedRow {
    pub id: i64,
    pub resource: String,
    pub resource_id: String,
}

/// A `trash` row as stored. No `Debug`: `snapshot` is the copy's text.
#[derive(sqlx::FromRow)]
struct StoredRow {
    id: i64,
    resource: String,
    resource_id: String,
    title: String,
    snapshot: String,
    deleted_at: String,
    deleted_by: Option<String>,
}

impl StoredRow {
    fn into_trashed(self) -> Result<TrashedRow, BantoError> {
        // The parse error is dropped: it is a library's text about the copy.
        let snapshot = serde_json::from_str(&self.snapshot).map_err(|_| {
            BantoError::Storage(format!(
                "trash row {} ({}/{}): the snapshot is not JSON",
                self.id, self.resource, self.resource_id
            ))
        })?;
        Ok(TrashedRow {
            id: self.id,
            resource: self.resource,
            resource_id: self.resource_id,
            title: self.title,
            snapshot,
            deleted_at: self.deleted_at,
            deleted_by: self.deleted_by,
        })
    }
}

/// The copies as stored text, after refusing a repeated `resource_id` (the
/// two dialects would disagree on it: PostgreSQL fails the statement, SQLite
/// keeps the last).
fn snapshot_texts(entries: &[TrashEntry]) -> Result<Vec<String>, BantoError> {
    let mut seen = HashSet::with_capacity(entries.len());
    let mut texts = Vec::with_capacity(entries.len());
    for entry in entries {
        if !seen.insert(entry.resource_id.as_str()) {
            return Err(BantoError::Storage(format!(
                "trash: resource_id {} is given twice in one put",
                entry.resource_id
            )));
        }
        // The error is dropped for the same reason as in `into_trashed`.
        texts.push(serde_json::to_string(&entry.snapshot).map_err(|_| {
            BantoError::Storage(format!(
                "trash: the snapshot of resource_id {} cannot be written as JSON",
                entry.resource_id
            ))
        })?);
    }
    Ok(texts)
}

/// `ids` without repeats, in the order of first appearance.
fn distinct<T: Clone + Eq + std::hash::Hash>(ids: &[T]) -> Vec<T> {
    let mut seen = HashSet::with_capacity(ids.len());
    ids.iter()
        .filter(|id| seen.insert((*id).clone()))
        .cloned()
        .collect()
}

fn not_in_trash(id: impl Into<String>) -> BantoError {
    BantoError::NotFound {
        resource: RESOURCE.to_string(),
        id: id.into(),
    }
}

// The put, expanded per backend (`QueryBuilder` is per-backend, the same
// trade-off as `audit`'s `insert_entry!`). Runs inside a savepoint so a
// failure in a later chunk leaves no earlier chunk behind.
//
// A record that still has a row in the trash is refused by the unique index,
// never replaced - above all not a row that is being purged: it is what lets
// a clean-up find the record's leftover attachments.
macro_rules! put_rows {
    ($conn:expr, $db:ty, $resource:expr, $deleted_by:expr, $entries:expr) => {{
        let texts = snapshot_texts($entries)?;
        let deleted_at = iso8601_utc_from_system_time(SystemTime::now());
        let rows: Vec<(&TrashEntry, &String)> = $entries.iter().zip(texts.iter()).collect();
        let mut savepoint = $conn.begin().await.map_err(banto_storage::storage_error)?;
        let mut ids: HashMap<String, i64> = HashMap::with_capacity(rows.len());
        for chunk in rows.chunks(PUT_CHUNK) {
            let mut insert: QueryBuilder<$db> = QueryBuilder::new(
                "INSERT INTO trash (resource, resource_id, title, snapshot, deleted_at, deleted_by) ",
            );
            insert.push_values(chunk, |mut row, (entry, text)| {
                row.push_bind($resource)
                    .push_bind(entry.resource_id.as_str())
                    .push_bind(entry.title.as_str())
                    .push_bind(text.as_str())
                    .push_bind(deleted_at.as_str())
                    .push_bind($deleted_by);
            });
            insert.push(" RETURNING id, resource_id");
            let inserted: Vec<(i64, String)> = insert
                .build_query_as::<(i64, String)>()
                .fetch_all(&mut *savepoint)
                .await
                .map_err(|err| {
                    if banto_storage::is_unique_violation(&err) {
                        BantoError::Storage(format!(
                            "trash: a record of {} already has a row in the trash",
                            $resource
                        ))
                    } else {
                        banto_storage::storage_error(err)
                    }
                })?;
            ids.extend(inserted.into_iter().map(|(id, resource_id)| (resource_id, id)));
        }
        // By `resource_id`, not by position: the order of `RETURNING` rows is
        // the database's.
        let mut out = Vec::with_capacity($entries.len());
        for entry in $entries {
            let Some(id) = ids.get(&entry.resource_id) else {
                return Err(BantoError::Storage(format!(
                    "trash: no row came back for resource_id {}",
                    entry.resource_id
                )));
            };
            out.push(*id);
        }
        savepoint
            .commit()
            .await
            .map_err(banto_storage::storage_error)?;
        Ok(out)
    }};
}

// The take, expanded per backend. `DELETE ... RETURNING` reads and removes in
// one statement, so of two takes (or a take and a purge) of the same row only
// one gets it: SQLite has one writer at a time, and PostgreSQL makes the
// second wait for the row's lock and then finds it gone (or marked: the
// `purging_at IS NULL` condition is checked again on the row as it is then).
// Runs inside a savepoint so a request with a missing row removes nothing.
macro_rules! take_rows {
    ($conn:expr, $db:ty, $resource:expr, $ids:expr) => {{
        let ids: Vec<i64> = distinct($ids);
        let mut savepoint = $conn.begin().await.map_err(banto_storage::storage_error)?;
        let mut taken: HashMap<i64, StoredRow> = HashMap::with_capacity(ids.len());
        for chunk in ids.chunks(ID_CHUNK) {
            let mut delete: QueryBuilder<$db> =
                QueryBuilder::new("DELETE FROM trash WHERE purging_at IS NULL AND resource = ");
            delete.push_bind($resource).push(" AND id IN (");
            {
                let mut list = delete.separated(", ");
                for id in chunk {
                    list.push_bind(*id);
                }
            }
            delete.push(
                ") RETURNING id, resource, resource_id, title, snapshot, deleted_at, deleted_by",
            );
            let rows: Vec<StoredRow> = delete
                .build_query_as::<StoredRow>()
                .fetch_all(&mut *savepoint)
                .await
                .map_err(banto_storage::storage_error)?;
            taken.extend(rows.into_iter().map(|row| (row.id, row)));
        }
        if let Some(missing) = ids.iter().find(|id| !taken.contains_key(*id)) {
            savepoint
                .rollback()
                .await
                .map_err(banto_storage::storage_error)?;
            return Err(not_in_trash(missing.to_string()));
        }
        let mut out = Vec::with_capacity(ids.len());
        for id in &ids {
            // Present: checked just above.
            if let Some(row) = taken.remove(id) {
                out.push(row.into_trashed()?);
            }
        }
        savepoint
            .commit()
            .await
            .map_err(banto_storage::storage_error)?;
        Ok(out)
    }};
}

/// Put the copies of `resource`'s rows in the trash, on a SQLite connection
/// that is inside the caller's transaction (see the module doc): the rows are
/// committed, or rolled back, with the delete they belong to. Put the rows
/// the delete actually removed (`DELETE ... RETURNING`, or rows read under a
/// lock), not rows read earlier.
///
/// Returns the trash ids, one per entry in the order of `entries` - what a
/// later restore points at. `deleted_by` is the username snapshot the wiring
/// passes (display only). All rows go in or none does. An empty `entries` does
/// nothing.
///
/// **A resource that uses the trash never reuses a record id** (`AUTOINCREMENT`
/// / `IDENTITY`; the attachments of a purged record are found by that id). A
/// record that still has a row in the trash, being purged or not, is therefore
/// refused ([`BantoError::Storage`], the database's unique index) and its row
/// stays as it was. Restoring takes the row out first, so delete - restore -
/// delete again is not affected.
pub async fn put_on_sqlite(
    conn: &mut sqlx::SqliteConnection,
    resource: &str,
    deleted_by: Option<&str>,
    entries: &[TrashEntry],
) -> Result<Vec<i64>, BantoError> {
    put_rows!(conn, Sqlite, resource, deleted_by, entries)
}

/// PostgreSQL twin of [`put_on_sqlite`].
#[cfg(feature = "postgres")]
pub async fn put_on_postgres(
    conn: &mut sqlx::PgConnection,
    resource: &str,
    deleted_by: Option<&str>,
    entries: &[TrashEntry],
) -> Result<Vec<i64>, BantoError> {
    put_rows!(conn, sqlx::Postgres, resource, deleted_by, entries)
}

/// Take the rows with these trash ids out of the trash (read and remove), on
/// a SQLite connection that is inside the caller's transaction (see the
/// module doc): the rows leave the trash only if the caller commits the
/// inserts that restore them.
///
/// `resource` is the resource the caller restores: an id that belongs to
/// another resource is treated as missing. Returns the rows in the order
/// asked (a repeated id counts once). **All or nothing**: if any id is not in
/// the trash - never there, another resource's, already restored, being
/// purged or purged - the answer is [`BantoError::NotFound`] (`resource`
/// [`RESOURCE`], `id` the first missing trash id) and no row was taken. Of
/// two takes of the same row running at once, or a take and a
/// [`TrashService::begin_purge`], one gets it and the other gets that
/// `NotFound`.
pub async fn take_on_sqlite(
    conn: &mut sqlx::SqliteConnection,
    resource: &str,
    trash_ids: &[i64],
) -> Result<Vec<TrashedRow>, BantoError> {
    take_rows!(conn, Sqlite, resource, trash_ids)
}

/// PostgreSQL twin of [`take_on_sqlite`]. Meant for the default `READ
/// COMMITTED`: under a stricter level the second of two concurrent takes
/// fails with a serialization error instead of `NotFound`.
#[cfg(feature = "postgres")]
pub async fn take_on_postgres(
    conn: &mut sqlx::PgConnection,
    resource: &str,
    trash_ids: &[i64],
) -> Result<Vec<TrashedRow>, BantoError> {
    take_rows!(conn, sqlx::Postgres, resource, trash_ids)
}

/// Wire field -> column of the trash list. `title` is the only text column,
/// so the quick search (`ListParams::search`) looks at the name and nowhere
/// else; `snapshot` is not registered and can be neither filtered nor sorted
/// on. `folded`: see [`TrashService::with_folded_search`].
fn column_map(folded: bool) -> ColumnMap {
    let columns = ColumnMap::new()
        .column("id", "id")
        .column("resource", "resource")
        .column("resourceId", "resource_id")
        .column("deletedAt", "deleted_at")
        .column("deletedBy", "deleted_by");
    if folded {
        columns.folded_text_column("title", "title")
    } else {
        columns.text_column("title", "title")
    }
}

// The list reads through a subquery so the `WHERE` that `list_query` appends
// only ever narrows the rows that are not being purged.
const SELECT_LIST: &str = "SELECT id, resource, resource_id, title, deleted_at, deleted_by \
     FROM (SELECT * FROM trash WHERE purging_at IS NULL) AS trash";
const SELECT_COUNT: &str =
    "SELECT COUNT(*) FROM (SELECT * FROM trash WHERE purging_at IS NULL) AS trash";
const PURGED_COLUMNS: &str = " RETURNING id, resource, resource_id";

// One page of the list, expanded per backend (`list_query` is per-backend).
macro_rules! list_rows {
    ($pool:expr, $db:ty, $module:ident, $folded:expr, $params:expr) => {{
        let columns = column_map($folded);
        let mut rows_builder: QueryBuilder<$db> = QueryBuilder::new(SELECT_LIST);
        banto_storage::list_query::$module::apply_list_params(
            &mut rows_builder,
            &columns,
            $params,
        )?;
        let rows: Vec<TrashListItem> = rows_builder
            .build_query_as::<TrashListItem>()
            .fetch_all($pool)
            .await
            .map_err(banto_storage::storage_error)?;
        let mut count_builder: QueryBuilder<$db> = QueryBuilder::new(SELECT_COUNT);
        banto_storage::list_query::$module::append_list_where(
            &mut count_builder,
            &columns,
            $params,
        )?;
        let total_count: i64 = count_builder
            .build_query_scalar()
            .fetch_one($pool)
            .await
            .map_err(banto_storage::storage_error)?;
        Ok(ListResult {
            rows,
            total_count: total_count as u64,
        })
    }};
}

// Step 1 of a purge for the rows `ids`, all or nothing, in one transaction of
// its own: mark, empty the copy and the name, and say which records. One
// `UPDATE ... RETURNING` with `purging_at IS NULL` in its `WHERE`, so a purge
// and a take of one row never both succeed (see `take_rows!`).
macro_rules! begin_purge_rows {
    ($pool:expr, $db:ty, $ids:expr, $now:expr) => {{
        let ids: Vec<i64> = distinct($ids);
        let mut tx = $pool.begin().await.map_err(banto_storage::storage_error)?;
        let mut marked: Vec<PurgedRow> = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(ID_CHUNK) {
            let mut update: QueryBuilder<$db> = QueryBuilder::new("UPDATE trash SET purging_at = ");
            update
                .push_bind($now)
                .push(", snapshot = '', title = '', deleted_by = NULL WHERE purging_at IS NULL AND id IN (");
            {
                let mut list = update.separated(", ");
                for id in chunk {
                    list.push_bind(*id);
                }
            }
            update.push(")").push(PURGED_COLUMNS);
            marked.extend(
                update
                    .build_query_as::<PurgedRow>()
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?,
            );
        }
        let found: HashSet<i64> = marked.iter().map(|row| row.id).collect();
        if let Some(missing) = ids.iter().find(|id| !found.contains(*id)) {
            tx.rollback().await.map_err(banto_storage::storage_error)?;
            return Err(not_in_trash(missing.to_string()));
        }
        tx.commit().await.map_err(banto_storage::storage_error)?;
        marked.sort_by_key(|row| row.id);
        Ok(marked)
    }};
}

// Step 1 for up to `PURGE_BATCH` rows deleted before `cutoff`: one statement,
// so one transaction - an error marked nothing. The outer `purging_at IS NULL` is what PostgreSQL checks again after waiting
// for a row another purge marked meanwhile.
macro_rules! begin_purge_expired_rows {
    ($pool:expr, $sql:expr, $now:expr, $cutoff:expr) => {{
        let mut marked: Vec<PurgedRow> = sqlx::query_as::<_, PurgedRow>($sql)
            .bind($now)
            .bind($cutoff)
            .bind(PURGE_BATCH)
            .fetch_all($pool)
            .await
            .map_err(banto_storage::storage_error)?;
        marked.sort_by_key(|row| row.id);
        Ok(marked)
    }};
}

// Step 3: delete the rows `ids` that were marked at or before `cutoff`. Only
// marked rows, so a row that is still in the trash cannot be removed through
// here; and the grace period is checked here, never left to the caller.
macro_rules! finish_purge_rows {
    ($pool:expr, $db:ty, $ids:expr, $cutoff:expr) => {{
        let ids: Vec<i64> = distinct($ids);
        let mut removed: u64 = 0;
        for chunk in ids.chunks(ID_CHUNK) {
            let mut delete: QueryBuilder<$db> = QueryBuilder::new(
                "DELETE FROM trash WHERE purging_at IS NOT NULL AND purging_at <= ",
            );
            delete.push_bind($cutoff).push(" AND id IN (");
            {
                let mut list = delete.separated(", ");
                for id in chunk {
                    list.push_bind(*id);
                }
            }
            delete.push(")");
            removed += delete
                .build()
                .execute($pool)
                .await
                .map_err(banto_storage::storage_error)?
                .rows_affected();
        }
        Ok(removed)
    }};
}

/// The trash's own operations: the list, and the steps of removing rows for
/// good. Putting
/// and taking are the free functions above, because they join the caller's
/// transaction.
///
/// `Clone` is cheap (`Db` is an `Arc`-backed handle, conventions §2).
#[derive(Clone)]
pub struct TrashService {
    db: Db,
    /// See [`TrashService::with_folded_search`].
    folded_search: bool,
}

impl TrashService {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            folded_search: false,
        }
    }

    /// Compare the names in [`TrashService::list`] with spelling variants
    /// folded away (Issue #1357; off by default): the quick search and the
    /// `contains` / `starts_with` filters on `title` then find `ｱﾌﾞﾗ`, `あぶら`
    /// and `アブラ` by each other (`ColumnMap::folded_text_column`).
    ///
    /// On SQLite the pool must have the function `banto_fold`: a pool of
    /// `banto_storage::sqlite::connect` has it, one built by hand needs
    /// `banto_storage::sqlite::register_search_functions` in its
    /// `after_connect`. Without it such a search fails with `no such function:
    /// banto_fold`. Give the screen's `title` column `searchFold` too.
    pub fn with_folded_search(mut self) -> Self {
        self.folded_search = true;
        self
    }

    /// Filtered/sorted/paginated read of the trash, without the copies and
    /// without the rows that are being purged. Wire
    /// fields: `id`, `resource`, `resourceId`, `title`, `deletedAt`,
    /// `deletedBy`. The quick search looks at `title` only; narrow to one
    /// resource with an `eq` filter on `resource`. Without a sort the order
    /// is by `id`.
    ///
    /// The titles are other people's deleted records: the wiring gates this
    /// (design T4: the trash screen is the admin's).
    pub async fn list(&self, params: ListParams) -> Result<ListResult<TrashListItem>, BantoError> {
        match &self.db {
            Db::Sqlite(pool) => list_rows!(pool, Sqlite, sqlite, self.folded_search, &params),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                list_rows!(pool, sqlx::Postgres, postgres, self.folded_search, &params)
            }
        }
    }

    /// Whether the record `resource` / `resource_id` has a row in the trash -
    /// waiting to be restored, **or being purged** (a marked row is the
    /// record of a deletion that is not finished). What hangs on a record
    /// (its attachments) asks this to stay out of sight while the record is
    /// in the trash (design section 7). Any resource name may be asked; one
    /// that never used the trash is simply `false`. An `Err` is a database
    /// failure - the caller must not read it as "not in the trash".
    pub async fn holds(&self, resource: &str, resource_id: &str) -> Result<bool, BantoError> {
        match &self.db {
            Db::Sqlite(pool) => {
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM trash WHERE resource = ? AND resource_id = ?",
                )
                .bind(resource)
                .bind(resource_id)
                .fetch_one(pool)
                .await
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM trash WHERE resource = $1 AND resource_id = $2",
                )
                .bind(resource)
                .bind(resource_id)
                .fetch_one(pool)
                .await
            }
        }
        .map(|count| count > 0)
        .map_err(banto_storage::storage_error)
    }

    /// Step 1 of removing the rows with these trash ids for good (see the
    /// module doc), as of `now` (pass `SystemTime::now()`): mark them, empty
    /// their copy, name and `deleted_by`, commit, and return which records
    /// they were (ascending `id`). From here they cannot be restored and are
    /// not listed. The wiring then removes each record's attachments; the
    /// rows themselves go later, through [`TrashService::finish_purge`].
    ///
    /// **All or nothing**: if any id is not in the trash (restored, being
    /// purged or purged meanwhile) the answer is [`BantoError::NotFound`]
    /// (`resource` [`RESOURCE`], `id` the first missing id) and nothing was
    /// marked. A purge and a restore of the same row never both succeed. An
    /// empty `ids` marks nothing.
    pub async fn begin_purge(
        &self,
        ids: &[i64],
        now: SystemTime,
    ) -> Result<Vec<PurgedRow>, BantoError> {
        let now = iso8601_utc_from_system_time(now);
        match &self.db {
            Db::Sqlite(pool) => begin_purge_rows!(pool, Sqlite, ids, now.as_str()),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => begin_purge_rows!(pool, sqlx::Postgres, ids, now.as_str()),
        }
    }

    /// Step 1 for the rows that have been in the trash for more than
    /// [`RETENTION_DAYS`], at most [`PURGE_BATCH`] of them in one call, as of `now` (pass `SystemTime::now()`): the same
    /// marking as [`TrashService::begin_purge`], and the same follow-up by the
    /// wiring. A row deleted exactly [`RETENTION_DAYS`] ago stays; one second
    /// older goes. `now` is also the time the rows are marked with.
    ///
    /// **Call it again until it returns no row.** One call is one
    /// transaction, so an `Err` marked nothing and the rows of the calls
    /// before it are already in the caller's hands - a marked row cannot be
    /// restored any more, so the caller must be able to record it even when a
    /// later call fails. Running it twice at once is harmless: each row is
    /// returned by the one call that marked it.
    pub async fn begin_purge_expired(&self, now: SystemTime) -> Result<Vec<PurgedRow>, BantoError> {
        let cutoff = expiry_cutoff(now);
        let stamp = iso8601_utc_from_system_time(now);
        match &self.db {
            Db::Sqlite(pool) => begin_purge_expired_rows!(
                pool,
                "UPDATE trash SET purging_at = ?, snapshot = '', title = '', deleted_by = NULL \
                 WHERE purging_at IS NULL AND id IN \
                 (SELECT id FROM trash WHERE purging_at IS NULL AND deleted_at < ? \
                  ORDER BY id LIMIT ?) \
                 RETURNING id, resource, resource_id",
                stamp.as_str(),
                cutoff.as_str()
            ),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => begin_purge_expired_rows!(
                pool,
                "UPDATE trash SET purging_at = $1, snapshot = '', title = '', deleted_by = NULL \
                 WHERE purging_at IS NULL AND id IN \
                 (SELECT id FROM trash WHERE purging_at IS NULL AND deleted_at < $2 \
                  ORDER BY id LIMIT $3) \
                 RETURNING id, resource, resource_id",
                stamp.as_str(),
                cutoff.as_str()
            ),
        }
    }

    /// Every row a purge marked and [`TrashService::finish_purge`] has not
    /// deleted yet (ascending `id`). Each clean-up removes these records'
    /// attachments again - also for a row whose attachments were all removed
    /// before, because an upload that raced the purge may have added one
    /// since - and then asks `finish_purge` for the records that have no
    /// attachment row left.
    pub async fn pending_purges(&self) -> Result<Vec<PurgedRow>, BantoError> {
        const SQL: &str = "SELECT id, resource, resource_id FROM trash \
             WHERE purging_at IS NOT NULL ORDER BY id";
        match &self.db {
            Db::Sqlite(pool) => sqlx::query_as::<_, PurgedRow>(SQL).fetch_all(pool).await,
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => sqlx::query_as::<_, PurgedRow>(SQL).fetch_all(pool).await,
        }
        .map_err(banto_storage::storage_error)
    }

    /// Step 3: delete the marked rows with these trash ids, as of `now` (pass
    /// `SystemTime::now()`). **The caller passes only rows whose record has
    /// no attachment row left** - this module cannot see attachments. What it
    /// does check itself, always: a row goes only if it was marked at least
    /// [`PURGE_GRACE_HOURS`] before `now` (exactly that long ago goes; one
    /// second less stays).
    ///
    /// Returns how many rows it deleted. The rest is left alone: a row marked
    /// too recently, one that is not there any more (a retry is fine), one
    /// that was never marked (still in the trash). A marked row keeps coming
    /// back from [`TrashService::pending_purges`].
    pub async fn finish_purge(&self, ids: &[i64], now: SystemTime) -> Result<u64, BantoError> {
        let cutoff = iso8601_utc_from_system_time(
            now.checked_sub(Duration::from_secs(PURGE_GRACE_HOURS * 60 * 60))
                .unwrap_or(SystemTime::UNIX_EPOCH),
        );
        match &self.db {
            Db::Sqlite(pool) => finish_purge_rows!(pool, Sqlite, ids, cutoff.as_str()),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                finish_purge_rows!(pool, sqlx::Postgres, ids, cutoff.as_str())
            }
        }
    }
}

/// `deleted_at` values below this text are past the retention period at
/// `now`. A `now` too early to subtract from expires nothing.
fn expiry_cutoff(now: SystemTime) -> String {
    let retention = Duration::from_secs(RETENTION_DAYS * 24 * 60 * 60);
    iso8601_utc_from_system_time(now.checked_sub(retention).unwrap_or(SystemTime::UNIX_EPOCH))
}

#[cfg(test)]
mod tests;
