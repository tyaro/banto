//! Audit trail service (spec M14, `docs/roadmap.md`): who did what, when,
//! over which transport, and whether it was allowed. Backed by the
//! `audit_log` table (migration `0005_audit_log.sql`), same service-layer
//! pattern as `admin_template_core::items::ItemsService` - testable in a
//! plain `cargo test`, no `tauri`/`axum` dependency.
//!
//! Moved from `admin-template-core::audit` to this crate in theme C PR-C1
//! (docs/template-scope.md §7 移行順 ①): the logic is domain-agnostic, so it
//! belongs in the shared crate rather than in code every adopter copies.
//!
//! **This service does not know about actors, RBAC, or HTTP** - it only
//! knows how to store/list/prune rows. Every REST handler and Tauri command
//! that mutates state (or gets rejected by an RBAC guard) is responsible for
//! building an [`AuditEntry`] itself and calling
//! [`AuditLogService::record`] - see `admin_template_core::rest`'s and
//! `src-tauri`'s `require_role`/`require_role_at_least` call sites for where
//! the actor (`Identity`) and the REST/Tauri "origin" are known.
//!
//! SECURITY: [`AuditEntry::detail`] is a JSON **summary** (spec: "値の全量は
//! 入れない") - changed field NAMES, a new role, a method+path, etc. Nothing
//! that calls into this module may ever put a password, password hash, or
//! bearer token into `detail`. There is no runtime guard against this (the
//! type is a free-form `serde_json::Value`) - it is enforced by review at
//! every call site instead.
//!
//! ## The spool: an audit write the database cannot take (ADR-0019)
//!
//! [`AuditLogService::record`] must not fail or block the operation it
//! audits, and before ADR-0019 an entry it could not write was only logged
//! (`eprintln`) and lost. An app can opt in to a **spool**
//! ([`AuditLogService::with_spool`], tyaro/banto-industrial#437): `record`
//! then
//!
//! 1. fixes a `pending_id` (UUIDv4) and the `ts` before writing, and INSERTs
//!    them with the row (`ON CONFLICT (pending_id) DO NOTHING`, the unique
//!    index of migration `0008_audit_log_pending_id.sql`);
//! 2. waits for the INSERT at most [`SpoolConfig::timeout`] (3 s by
//!    default). On an error, or no answer in time, it writes the entry to a
//!    file in the spool directory and returns. A timed-out INSERT is **not**
//!    cancelled - it runs on in a spawned task and may still complete;
//! 3. flushes the spool into `audit_log` later
//!    ([`AuditLogService::flush_spool`]: at startup when the app calls it,
//!    after a successful `record` when entries are waiting or the spool
//!    directory has not been read for [`SpoolConfig::flush_interval`], and
//!    from [`AuditLogService::spawn_spool_flusher`]'s periodic task, which
//!    reads the directory every interval even when this process spooled
//!    nothing - another process sharing the directory may have). The flush
//!    INSERTs with the same `pending_id` and `ts`, so an entry whose original
//!    INSERT completed late is not written twice, and several processes
//!    flushing one directory are safe too. Rows written by a flush carry
//!    `"spooled": true` in `detail` (merged into an object `detail`; any
//!    other `detail` is wrapped as `{"value": <detail>, "spooled": true}`).
//!
//! `ts` is the time of the `record` call, in the text the column DEFAULT
//! would have produced: SQLite `datetime('now')` (`YYYY-MM-DD HH:MM:SS`,
//! UTC); PostgreSQL `now()::text` (the UTC microsecond time is cast through
//! `timestamptz` to `text` by the INSERT, so it follows the session's
//! `TimeZone`/`DateStyle` exactly like the DEFAULT). A flushed row therefore
//! sorts and filters by when it happened, not when it was flushed - and a
//! retention prune ([`AuditLogService::prune`]) may delete it right after the
//! flush if it is already older than the retention period.
//!
//! [`AuditLogService::record_many`] (Issue #1362) writes the entries of one
//! operation in one transaction and spends the timeout once for the whole
//! call; on an error or a timeout every entry is spooled, one file each, with
//! the `pending_id` and `ts` fixed before the INSERT - so the flush above
//! handles them unchanged.
//!
//! **Without a spool nothing changes**: `record` awaits [`try_record`]
//! inline (no timeout, no `pending_id`, `ts` from the DEFAULT), so an app
//! that has not applied migration `0008` keeps working. [`try_record`]
//! never spools - its callers want the operation to fail when the audit
//! write does.
//!
//! ## Where the warning lines go
//!
//! By default every warning line this service logs (a `record` failure
//! without a spool, and all spool messages: spooled, flushed, dropped,
//! failed, quarantined, unreadable or unremovable file, flush failed) is
//! printed with `eprintln!` (ADR-0004). An app without a stderr - a Windows
//! service - routes them to its own log with
//! [`AuditLogService::with_log_sink`] ([`AuditLogSink`]); the sink gets the
//! same text `eprintln!` would print, without the trailing newline.
//!
//! [`try_record`]: AuditLogService::try_record

pub mod diff;
mod spool;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use banto_core::{BantoError, ListParams, ListResult};
use banto_storage::{ColumnMap, Db, Dialect};
use serde::Serialize;
use sqlx::{QueryBuilder, Sqlite};

use crate::settings::SettingsService;
use spool::{PendingEntry, Spool};
pub use spool::{SpoolBacklog, SpoolConfig, SpoolFlushReport};

/// One row of the `audit_log` table, wire-shaped for the audit-log viewer
/// (spec M14's admin-only grid). `detail` is the raw JSON-encoded summary
/// string as stored (not re-parsed into a `Value`) - the frontend grid can
/// `JSON.parse` it on demand for display, mirroring how `detail` is written
/// (see [`AuditLogService::try_record`]).
#[derive(Debug, Clone, PartialEq, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogEntry {
    pub id: i64,
    pub ts: String,
    pub actor_username: Option<String>,
    /// `users.id` of the actor (ADR-0034 section 3): the account's row, or
    /// the built-in `admin` row for a session marked
    /// `audit_as_builtin_admin`. `None` when the actor is no `users` row.
    pub actor_id: Option<i64>,
    pub actor_role: Option<String>,
    /// The channel the actor came through (wire `actorKind`): `account`,
    /// `local`, `grant:<kind>`, `cli`, or an app's own word. `None` for a row
    /// without an actor. A record only - never an input to authorization.
    pub actor_kind: Option<String>,
    /// `users.account_uid` of the actor (wire `actorUid`, ADR-0042 section 8):
    /// the account's own for an account session, the assertion's `sub` for a
    /// joining app's session - the same value in the issuer's log and in every
    /// joining app's. `None` for an actor that is no account (a grant, the
    /// built-in `admin`, `local`, `cli`) and for a row written before the
    /// column existed. A record only - never an input to authorization.
    pub actor_uid: Option<String>,
    pub action: String,
    pub resource: String,
    pub entity_id: Option<String>,
    pub detail: Option<String>,
    pub origin: String,
    pub result: String,
}

/// One page of the audit-log viewer's read with its snapshot boundary
/// (Issue #248, [`AuditLogService::list_as_of`]). `rows`/`totalCount` are
/// spelled exactly like `banto_core::ListResult` (which lives in
/// `banto-core` and cannot grow a field), plus the boundary this answer
/// used, `asOfId` - a client that reads only `rows`/`totalCount` keeps
/// working unchanged.
///
/// Both `rows` and `total_count` are taken from the rows with
/// `id <= as_of_id`. On an empty table `as_of_id` is `0` (ids start at 1, so
/// it is a boundary containing no row), never `null`.
///
/// `deletion_epoch` (`deletionEpoch`, Issue #248 review) is the retention
/// prune's counter ([`DELETION_EPOCH_KEY`]) read in the same transaction:
/// it advances with every prune that deleted rows, in the prune's own
/// transaction. A viewer compares it (and the count) with its generation's
/// first answer - see [`AuditLogService::list_as_of`] for why the count
/// alone is not enough.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogList {
    pub rows: Vec<AuditLogEntry>,
    pub total_count: u64,
    pub as_of_id: i64,
    pub deletion_epoch: i64,
}

/// `settings` key of the retention prune's deletion epoch (Issue #248
/// review, [`AuditLogList::deletion_epoch`]). Absent (never pruned) or not an
/// integer reads as `0`. Lives in `settings` (a Banto base table every
/// adopter has, conventions §11) so no migration is needed.
pub const DELETION_EPOCH_KEY: &str = "audit.deletion_epoch";

/// The stored epoch text as a number (`0` when absent or not an integer).
fn parse_epoch(value: Option<String>) -> i64 {
    value.and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// One record to write to the `audit_log` table (spec M14). Borrowed string
/// fields keep call sites cheap - this is built fresh at each call site and
/// consumed immediately by [`AuditLogService::record`]/[`AuditLogService::try_record`],
/// never stored.
///
/// See this module's doc comment for the hard rule on what `detail` may
/// carry.
#[derive(Debug, Clone)]
pub struct AuditEntry<'a> {
    /// Username snapshot of the actor, or `None` for an unauthenticated
    /// event (e.g. a login failure before any session exists).
    pub actor_username: Option<&'a str>,
    /// `users.id` of the actor, when the actor is a `users` row (ADR-0034
    /// section 3). No foreign key: the entry outlives the account.
    pub actor_id: Option<i64>,
    /// The actor's role AT THE TIME of the action (spec: not looked up
    /// later - a role change afterward must not rewrite history).
    pub actor_role: Option<&'a str>,
    /// The channel the actor came through ([`AuditActor::kind`]); `None`
    /// for an entry without an actor.
    pub actor_kind: Option<&'a str>,
    /// `users.account_uid` of the actor ([`AuditActor::uid`], ADR-0042 section
    /// 8); `None` for an actor that is no account and for an entry without
    /// an actor.
    pub actor_uid: Option<&'a str>,
    /// e.g. `"create"`, `"update"`, `"delete"`, `"login"`, `"login_failed"`,
    /// `"logout"`, `"setup"`, `"password_reset"`, `"settings_change"`,
    /// `"denied"`.
    pub action: &'a str,
    /// e.g. `"items"`, `"users"`, `"settings"`, `"auth"`.
    pub resource: &'a str,
    pub entity_id: Option<&'a str>,
    /// Caller-generated metadata only. With record-scope migration 0010,
    /// top-level `parentResource` and `parentId` redirect history when both
    /// are strings. Never spread request JSON into this object; reserve that
    /// pair for a trusted relationship such as an attachment's parent.
    pub detail: Option<serde_json::Value>,
    /// `"rest"` or `"tauri"`.
    pub origin: &'a str,
    /// `"ok"`, `"denied"`, or `"failed"`.
    pub result: &'a str,
}

// The INSERT of one audit entry, expanded for each executor (a pool, or a
// connection inside the caller's transaction) without a generic SQL layer.
//
// sqlx 0.9: `sqlx::query` requires `impl SqlSafeStr`, which a runtime `String`
// does not implement directly. AssertSqlSafe is safe here because the only
// interpolated fragment is `dialect.placeholders(11)`, which is internally
// generated from the `Dialect` enum (never caller input) - every actual value
// is bound via `.bind(...)`.
macro_rules! insert_entry {
    ($exec:expr, $dialect:expr, $entry:expr) => {{
        let detail = $entry
            .detail
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|err| {
                BantoError::Other(format!("監査ログのdetailシリアライズに失敗しました: {err}"))
            })?;
        let sql = format!(
            "INSERT INTO audit_log (actor_username, actor_id, actor_role, actor_kind, actor_uid, action, resource, entity_id, detail, origin, result) \
             VALUES ({})",
            $dialect.placeholders(11),
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind($entry.actor_username)
            .bind($entry.actor_id)
            .bind($entry.actor_role)
            .bind($entry.actor_kind)
            .bind($entry.actor_uid)
            .bind($entry.action)
            .bind($entry.resource)
            .bind($entry.entity_id)
            .bind(detail)
            .bind($entry.origin)
            .bind($entry.result)
            .execute($exec)
            .await
            .map(|_| ())
            .map_err(banto_storage::storage_error)
    }};
}

/// Write one audit entry on a SQLite connection that is inside the caller's
/// transaction: the row is committed (or rolled back) with the change it
/// records. For a caller with no running app around it - the headless
/// first-account CLI (ADR-0034 section 7). Everything else records through
/// [`AuditLogService::record`], which never fails the audited operation.
pub async fn record_on_sqlite(
    conn: &mut sqlx::SqliteConnection,
    entry: &AuditEntry<'_>,
) -> Result<(), BantoError> {
    insert_entry!(&mut *conn, banto_storage::Dialect::Sqlite, entry)
}

/// PostgreSQL twin of [`record_on_sqlite`].
#[cfg(feature = "postgres")]
pub async fn record_on_postgres(
    conn: &mut sqlx::PgConnection,
    entry: &AuditEntry<'_>,
) -> Result<(), BantoError> {
    insert_entry!(&mut *conn, banto_storage::Dialect::Postgres, entry)
}

/// `actor_kind` of an account session (ADR-0034 section 3).
pub const ACTOR_KIND_ACCOUNT: &str = "account";
/// `actor_kind` of the desktop's no-login session.
pub const ACTOR_KIND_LOCAL: &str = "local";
/// `actor_kind` of the offline CLI (ADR-0034 section 7).
pub const ACTOR_KIND_CLI: &str = "cli";

/// `actor_kind` of a grant session of `kind`: `grant:<kind>`.
pub fn grant_actor_kind(kind: &str) -> String {
    format!("grant:{kind}")
}

/// Who an audit row is attributed to (ADR-0034 section 3): the
/// `actor_username` / `actor_id` / `actor_role` / `actor_kind` / `actor_uid`
/// columns.
///
/// It is a SNAPSHOT. The guard that authorizes a request (REST's
/// `require_auth`, the desktop's `require_role`) builds one from the session
/// it let through, and the handler hands that same value to the success row
/// and to the denial row. Nothing reads the session again when the row is
/// written, so a session that ended while the write ran still leaves the
/// actor that was authorized.
///
/// A principal that is no session (an API key, an MCP tool) builds its own:
/// `id` is `None` unless it is a `users` row, `kind` is the app's own word for
/// the channel. `kind` is a record only - never an input to authorization
/// (conventions section 10) - and must never carry a token. Its `uid` is
/// `None`: it is no account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditActor {
    pub username: String,
    pub id: Option<i64>,
    /// The role the action ran with. For a session attributed to the built-in
    /// `admin` this is still the SESSION's role (a viewer stays `viewer`).
    pub role: String,
    pub kind: String,
    /// The account's never-reused `users.account_uid` (ADR-0042 section 8,
    /// the `actor_uid` column): an account session's own, or - in an app that
    /// joins another app's accounts - the assertion's `sub`, where `id` is
    /// `None`. One person's rows carry the same value in the issuer's log and
    /// in every joining app's, which `id` (a per-database `users.id`) cannot.
    ///
    /// `None` for an actor that is no account: a grant, the built-in `admin`
    /// (it has no `account_uid`, so a session attributed to it has none
    /// either), `local`, `cli`, an API key. A record only - never an input to
    /// authorization - and not a secret.
    pub uid: Option<String>,
}

/// A session as its wiring knows it, the input of [`AuditActor::attribute`].
#[derive(Debug, Clone, Copy)]
pub struct ActorSession<'a> {
    /// The account's username, a grant's fixed id, or `local`.
    pub username: &'a str,
    /// `users.id` for an account session, `None` otherwise.
    pub account_id: Option<i64>,
    /// `users.account_uid` for an account session (in a joining app: the
    /// assertion's `sub`), `None` otherwise.
    pub account_uid: Option<&'a str>,
    pub role: &'a str,
    /// [`ACTOR_KIND_ACCOUNT`], [`ACTOR_KIND_LOCAL`], [`grant_actor_kind`], ...
    pub kind: &'a str,
    /// The mark the wiring put on the session (`GrantSpec.audit_as_builtin_admin`,
    /// or the desktop's no-login session).
    pub audit_as_builtin_admin: bool,
}

impl AuditActor {
    /// The actor of an account that is not (yet) a session: a login that
    /// just succeeded, a first-run setup. Same columns as an account
    /// session's ([`AuditActor::attribute`] without the mark). `uid` is the
    /// row's `users.account_uid` (`UserIdentity::account_uid`).
    pub fn account(username: &str, id: i64, uid: Option<&str>, role: &str) -> Self {
        Self {
            username: username.to_string(),
            id: Some(id),
            role: role.to_string(),
            kind: ACTOR_KIND_ACCOUNT.to_string(),
            uid: uid.map(str::to_string),
        }
    }

    /// The actor of an account that lives in ANOTHER app's `users` table
    /// (ADR-0042 section 8): a joining app's login, before the session
    /// exists. `uid` is the assertion's `sub`; there is no `users.id` here,
    /// so `id` is `None`. Same columns as that session's
    /// ([`AuditActor::attribute`] with no `account_id`).
    pub fn shared_account(username: &str, uid: &str, role: &str) -> Self {
        Self {
            username: username.to_string(),
            id: None,
            role: role.to_string(),
            kind: ACTOR_KIND_ACCOUNT.to_string(),
            uid: Some(uid.to_string()),
        }
    }

    /// THE attribution rule (ADR-0034 section 3), shared by REST and the
    /// desktop commands. It looks at the mark only - never at the session's
    /// id or name (conventions section 10):
    ///
    /// - marked: `username` is the built-in `admin`'s, `id` is
    ///   `builtin_admin_id` (the row the wiring read once at startup by
    ///   `kind = 'builtin'`; `None` only when the wiring did not pass it);
    /// - not marked: the session's own `username`, with `account_id` and
    ///   `account_uid`.
    ///
    /// A marked session has no `uid` whatever the wiring passed: the built-in
    /// `admin` has no `account_uid` (ADR-0042 section 8). `role` and `kind`
    /// are the session's own either way.
    pub fn attribute(session: ActorSession<'_>, builtin_admin_id: Option<i64>) -> Self {
        let (username, id, uid) = if session.audit_as_builtin_admin {
            (crate::users::BUILTIN_ADMIN_USERNAME, builtin_admin_id, None)
        } else {
            (session.username, session.account_id, session.account_uid)
        };
        Self {
            username: username.to_string(),
            id,
            role: session.role.to_string(),
            kind: session.kind.to_string(),
            uid: uid.map(str::to_string),
        }
    }
}

impl AsRef<AuditActor> for AuditActor {
    fn as_ref(&self) -> &AuditActor {
        self
    }
}

impl<'a> AuditEntry<'a> {
    /// An entry attributed to `actor` (`None` = no actor: the five actor
    /// columns are NULL). The one place the columns are filled from an
    /// [`AuditActor`], so no call site can set some of them and forget the
    /// rest.
    pub fn by(
        actor: Option<&'a AuditActor>,
        origin: &'a str,
        action: &'a str,
        resource: &'a str,
        entity_id: Option<&'a str>,
        detail: Option<serde_json::Value>,
        result: &'a str,
    ) -> Self {
        Self {
            actor_username: actor.map(|a| a.username.as_str()),
            actor_id: actor.and_then(|a| a.id),
            actor_role: actor.map(|a| a.role.as_str()),
            actor_kind: actor.map(|a| a.kind.as_str()),
            actor_uid: actor.and_then(|a| a.uid.as_deref()),
            action,
            resource,
            entity_id,
            detail,
            origin,
            result,
        }
    }
}

/// Column whitelist for [`AuditLogService::list`] (spec M14, mirrors
/// `admin_template_core::items::column_map`): wire field name (camelCase, as
/// sent by the audit-log viewer) -> actual `audit_log` SQL column.
/// Every `TEXT` column except `ts` (a timestamp, not free text) is a text
/// column for the quick search (`ListParams::search`,
/// Issue #555); `detail` is searched as its JSON text.
fn column_map() -> ColumnMap {
    ColumnMap::new()
        .column("id", "id")
        .column("ts", "ts")
        .text_column("actorUsername", "actor_username")
        .column("actorId", "actor_id")
        .text_column("actorRole", "actor_role")
        .text_column("actorKind", "actor_kind")
        .text_column("actorUid", "actor_uid")
        .text_column("action", "action")
        .text_column("resource", "resource")
        .text_column("entityId", "entity_id")
        // Migration 0010's indexed generated columns preserve the canonical
        // resource/entity_id and include related rows in a record's history.
        .column("recordResource", "record_resource")
        .column("recordId", "record_id")
        .text_column("detail", "detail")
        .text_column("origin", "origin")
        .text_column("result", "result")
}

/// Audit trail service (spec M14): append-only writes, a filtered/sorted/
/// paginated read (admin-only viewer), and retention-based pruning.
///
/// `Clone` is cheap (`Db` is an `Arc`-backed connection handle), matching
/// `ItemsService`/`UsersService`/`SettingsService`.
#[derive(Clone)]
pub struct AuditLogService {
    db: Db,
    /// `None` = no spool (the behavior before ADR-0019).
    spool: Option<Arc<Spool>>,
    /// Where warning lines go (default: stderr). Held here, not in the
    /// spool, so [`AuditLogService::with_log_sink`] works before or after
    /// [`AuditLogService::with_spool`].
    log: AuditLogSink,
    /// See [`AuditLogService::with_max_rows`]; `None` = no cap.
    max_rows: Option<u64>,
}

/// A destination for the warning lines [`AuditLogService`] logs, set with
/// [`AuditLogService::with_log_sink`]. Called with one line, no trailing
/// newline; may be called from any thread or task, so keep it quick.
pub type AuditLogSink = Arc<dyn Fn(&str) + Send + Sync>;

fn stderr_sink() -> AuditLogSink {
    Arc::new(|line| eprintln!("{line}"))
}

/// The `audit_log` INSERT of an entry that has a `pending_id` (the spool
/// path, ADR-0019). Same statement for the first attempt and the flush.
const SQLITE_INSERT_PENDING: &str = "INSERT INTO audit_log \
     (pending_id, ts, actor_username, actor_id, actor_role, actor_kind, actor_uid, action, resource, entity_id, detail, origin, result) \
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (pending_id) DO NOTHING";
/// PostgreSQL: `ts` is bound as UTC text and cast through `timestamptz` so
/// the stored text is what the column DEFAULT `now()::text` would write.
#[cfg(feature = "postgres")]
const PG_INSERT_PENDING: &str = "INSERT INTO audit_log \
     (pending_id, ts, actor_username, actor_id, actor_role, actor_kind, actor_uid, action, resource, entity_id, detail, origin, result) \
     VALUES ($1, CAST(CAST($2 AS timestamptz) AS text), $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) \
     ON CONFLICT (pending_id) DO NOTHING";

/// `ts` of an entry recorded at `now`, as bound by the pending INSERT (see
/// the module doc).
fn pending_ts(dialect: Dialect, now: SystemTime) -> String {
    let seconds = banto_core::datetime::iso_datetime_from_system_time(now);
    match dialect {
        Dialect::Sqlite => seconds,
        Dialect::Postgres => {
            let micros = now
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.subsec_micros())
                .unwrap_or(0);
            format!("{seconds}.{micros:06}+00")
        }
    }
}

/// The `detail` a flushed row stores: the original with `"spooled": true`.
fn spooled_detail(detail: Option<&serde_json::Value>) -> serde_json::Value {
    match detail {
        None => serde_json::json!({ "spooled": true }),
        Some(serde_json::Value::Object(map)) => {
            let mut map = map.clone();
            map.insert("spooled".to_string(), serde_json::Value::Bool(true));
            serde_json::Value::Object(map)
        }
        Some(other) => serde_json::json!({ "value": other, "spooled": true }),
    }
}

/// INSERT a pending entry (`ON CONFLICT (pending_id) DO NOTHING`). `flushed`
/// marks `detail` as spooled.
async fn insert_pending(db: &Db, entry: &PendingEntry, flushed: bool) -> Result<(), BantoError> {
    let detail = if flushed {
        Some(spooled_detail(entry.detail.as_ref()))
    } else {
        entry.detail.clone()
    };
    let detail = detail
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|err| {
            BantoError::Other(format!("監査ログのdetailシリアライズに失敗しました: {err}"))
        })?;
    match db {
        Db::Sqlite(pool) => sqlx::query(SQLITE_INSERT_PENDING)
            .bind(&entry.pending_id)
            .bind(&entry.ts)
            .bind(&entry.actor_username)
            .bind(entry.actor_id)
            .bind(&entry.actor_role)
            .bind(&entry.actor_kind)
            .bind(&entry.actor_uid)
            .bind(&entry.action)
            .bind(&entry.resource)
            .bind(&entry.entity_id)
            .bind(detail)
            .bind(&entry.origin)
            .bind(&entry.result)
            .execute(pool)
            .await
            .map(|_| ()),
        #[cfg(feature = "postgres")]
        Db::Postgres(pool) => sqlx::query(PG_INSERT_PENDING)
            .bind(&entry.pending_id)
            .bind(&entry.ts)
            .bind(&entry.actor_username)
            .bind(entry.actor_id)
            .bind(&entry.actor_role)
            .bind(&entry.actor_kind)
            .bind(&entry.actor_uid)
            .bind(&entry.action)
            .bind(&entry.resource)
            .bind(&entry.entity_id)
            .bind(detail)
            .bind(&entry.origin)
            .bind(&entry.result)
            .execute(pool)
            .await
            .map(|_| ()),
    }
    .map_err(banto_storage::storage_error)
}

/// Rows per `INSERT` of [`AuditLogService::record_many`]. A row binds at
/// most [`MANY_BINDS_PER_ROW`] values (the spool path: the eleven columns of
/// an entry plus `pending_id` and `ts`), so one statement stays under the
/// 999-bind limit of an older SQLite (`SQLITE_MAX_VARIABLE_NUMBER` before
/// 3.32; 32,766 since) and far under PostgreSQL's 65,535 parameters a
/// statement. 1,000 entries are 14 statements in one transaction.
const MANY_CHUNK: usize = 76;
const MANY_BINDS_PER_ROW: usize = 13;
const SQLITE_BIND_LIMIT: usize = 999;
const _: () = assert!(MANY_CHUNK * MANY_BINDS_PER_ROW <= SQLITE_BIND_LIMIT);

/// `detail` of each entry as the JSON text the column stores, before any
/// statement runs (a `detail` that does not serialize writes no row).
fn detail_texts<'a>(
    details: impl Iterator<Item = Option<&'a serde_json::Value>>,
) -> Result<Vec<Option<String>>, BantoError> {
    details
        .map(|detail| {
            detail
                .map(serde_json::to_string)
                .transpose()
                .map_err(|err| {
                    BantoError::Other(format!("監査ログのdetailシリアライズに失敗しました: {err}"))
                })
        })
        .collect()
}

// The multi-row INSERT of `try_record_many` (no `pending_id`, `ts` from the
// column DEFAULT, exactly like `insert_entry!`), in the caller's
// transaction. Rows go in the order of `$entries`: both databases take the
// rows of one `VALUES` list in order, so `id` follows it.
macro_rules! insert_entries {
    ($tx:expr, $db:ty, $entries:expr, $details:expr) => {{
        let rows: Vec<(&AuditEntry<'_>, &Option<String>)> =
            $entries.iter().zip($details.iter()).collect();
        for chunk in rows.chunks(MANY_CHUNK) {
            let mut insert: QueryBuilder<$db> = QueryBuilder::new(
                "INSERT INTO audit_log (actor_username, actor_id, actor_role, actor_kind, actor_uid, action, resource, entity_id, detail, origin, result) ",
            );
            insert.push_values(chunk, |mut row, (entry, detail)| {
                row.push_bind(entry.actor_username)
                    .push_bind(entry.actor_id)
                    .push_bind(entry.actor_role)
                    .push_bind(entry.actor_kind)
                    .push_bind(entry.actor_uid)
                    .push_bind(entry.action)
                    .push_bind(entry.resource)
                    .push_bind(entry.entity_id)
                    .push_bind(detail.as_deref())
                    .push_bind(entry.origin)
                    .push_bind(entry.result);
            });
            insert
                .build()
                .execute(&mut *$tx)
                .await
                .map_err(banto_storage::storage_error)?;
        }
    }};
}

// The multi-row twin of `SQLITE_INSERT_PENDING` / `PG_INSERT_PENDING` (same
// columns, same `ts` cast on PostgreSQL, same `ON CONFLICT (pending_id) DO
// NOTHING`), in the caller's transaction.
macro_rules! insert_pending_rows {
    ($tx:expr, $db:ty, $entries:expr, $details:expr, $cast_ts:expr) => {{
        let rows: Vec<(&PendingEntry, &Option<String>)> =
            $entries.iter().zip($details.iter()).collect();
        for chunk in rows.chunks(MANY_CHUNK) {
            let mut insert: QueryBuilder<$db> = QueryBuilder::new(
                "INSERT INTO audit_log (pending_id, ts, actor_username, actor_id, actor_role, actor_kind, actor_uid, action, resource, entity_id, detail, origin, result) ",
            );
            insert.push_values(chunk, |mut row, (entry, detail)| {
                row.push_bind(entry.pending_id.as_str());
                if $cast_ts {
                    row.push("CAST(CAST(")
                        .push_bind_unseparated(entry.ts.as_str())
                        .push_unseparated(" AS timestamptz) AS text)");
                } else {
                    row.push_bind(entry.ts.as_str());
                }
                row.push_bind(entry.actor_username.as_deref())
                    .push_bind(entry.actor_id)
                    .push_bind(entry.actor_role.as_deref())
                    .push_bind(entry.actor_kind.as_deref())
                    .push_bind(entry.actor_uid.as_deref())
                    .push_bind(entry.action.as_str())
                    .push_bind(entry.resource.as_str())
                    .push_bind(entry.entity_id.as_deref())
                    .push_bind(detail.as_deref())
                    .push_bind(entry.origin.as_str())
                    .push_bind(entry.result.as_str());
            });
            insert.push(" ON CONFLICT (pending_id) DO NOTHING");
            insert
                .build()
                .execute(&mut *$tx)
                .await
                .map_err(banto_storage::storage_error)?;
        }
    }};
}

/// INSERT every pending entry of one `record_many` in **one transaction**
/// (all rows or none), in order.
///
/// Like [`insert_pending`], each row is `ON CONFLICT (pending_id) DO
/// NOTHING`. That matters when this transaction outlives the caller's wait
/// (ADR-0019): the entries are spooled then, and a flush may write some of
/// them while this is still running. The unique index decides each row once:
///
/// - the flush meets a row this transaction has written but not committed:
///   it waits for the commit (PostgreSQL waits on the index entry; SQLite
///   has one writer) or times out and tries again later - it never removes
///   a file whose row is not in;
/// - this transaction meets a row the flush committed: it skips the row and
///   commits the others. PostgreSQL does that under READ COMMITTED only
///   (under REPEATABLE READ a row committed after the snapshot is a
///   serialization failure, which would roll this back and leave everything
///   to the flush - still once each, but for no gain), so the level is set
///   here and does not depend on the pool's default.
async fn insert_pending_many(db: &Db, entries: &[PendingEntry]) -> Result<(), BantoError> {
    let details = detail_texts(entries.iter().map(|entry| entry.detail.as_ref()))?;
    match db {
        Db::Sqlite(pool) => {
            let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
            insert_pending_rows!(tx, Sqlite, entries, details, false);
            tx.commit().await.map_err(banto_storage::storage_error)
        }
        #[cfg(feature = "postgres")]
        Db::Postgres(pool) => {
            let mut tx = pool
                .begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                .await
                .map_err(banto_storage::storage_error)?;
            insert_pending_rows!(tx, sqlx::Postgres, entries, details, true);
            tx.commit().await.map_err(banto_storage::storage_error)
        }
    }
}

/// The `pending_id`s of one `record_many`: random UUIDv4s like `record`'s,
/// handed out in ascending order. The entries share one `ts` and a flush
/// goes by (`ts`, `pending_id`), so spooled entries are flushed in the order
/// they were given.
fn ordered_pending_ids(count: usize) -> Vec<String> {
    let mut ids: Vec<String> = (0..count)
        .map(|_| uuid::Uuid::new_v4().to_string())
        .collect();
    ids.sort_unstable();
    ids
}

/// Outcome of waiting for one spooled INSERT.
///
/// A timeout does not abort the task (ADR-0019): dropping the `JoinHandle`
/// detaches it, so the INSERT may still complete, and the flush finds that
/// row by `pending_id` instead of writing a second one.
#[derive(Debug, PartialEq, Eq)]
enum InsertWait {
    /// The INSERT finished within the timeout.
    Completed,
    /// Spool the entry. The reason is `timeout` or `error: ...`.
    NeedsSpool(String),
}

/// Wait for `insert` for at most `timeout`.
///
/// An error returns `error:` as soon as the INSERT fails and does not wait
/// out the rest of the timeout. No answer returns `timeout` at exactly
/// `timeout`, without aborting the task (ADR-0019, see [`InsertWait`]). The
/// spool file's `sync_all` is outside this function, so it is not part of
/// the elapsed time measured here.
async fn wait_for_insert(
    timeout: Duration,
    insert: tokio::task::JoinHandle<Result<(), BantoError>>,
) -> InsertWait {
    match tokio::time::timeout(timeout, insert).await {
        Ok(Ok(Ok(()))) => InsertWait::Completed,
        Ok(Ok(Err(err))) => InsertWait::NeedsSpool(format!("error: {err}")),
        Ok(Err(join_err)) => InsertWait::NeedsSpool(format!("error: {join_err}")),
        Err(_) => InsertWait::NeedsSpool("timeout".to_string()),
    }
}

impl AuditLogService {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            spool: None,
            log: stderr_sink(),
            max_rows: None,
        }
    }

    /// Cap the number of rows one [`AuditLogService::list`] /
    /// [`AuditLogService::list_as_of`] request may return (Issue #1324; off by
    /// default). A request without `pagination` or with a larger `limit` is a
    /// `BadRequest` (see `ColumnMap::max_rows`). The template's viewer reads
    /// blocks of 200 rows.
    pub fn with_max_rows(mut self, max: u64) -> Self {
        self.max_rows = Some(max);
        self
    }

    /// Drop the cap of [`AuditLogService::with_max_rows`]. For server code
    /// that bounds its own read, such as the CSV export (a clone of the
    /// service is cheap), never for parameters a client chose.
    pub fn without_max_rows(mut self) -> Self {
        self.max_rows = None;
        self
    }

    /// Send every warning line this service logs - the `record` failure
    /// without a spool, and all spool messages (spooled, flushed, dropped,
    /// failed, quarantined, unreadable or unremovable file, flush failed) -
    /// to `sink` instead of stderr. For an app that has no stderr (a Windows
    /// service) and keeps its own log file. The line is the text `eprintln!`
    /// would print, without the trailing newline. Not calling this keeps the
    /// default (`eprintln!`), unchanged. Works before or after
    /// [`AuditLogService::with_spool`].
    pub fn with_log_sink(mut self, sink: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.log = Arc::new(sink);
        self
    }

    /// Like [`AuditLogService::with_log_sink`], but takes an already-shared
    /// [`AuditLogSink`] (an `Arc<dyn Fn(&str) + Send + Sync>`), so one sink
    /// can be cloned into several services. A separate method because
    /// `Arc<dyn Fn>` does not implement `Fn` and so cannot be passed to the
    /// generic `with_log_sink`; closures keep using that one.
    pub fn with_shared_log_sink(mut self, sink: AuditLogSink) -> Self {
        self.log = sink;
        self
    }

    /// Opt in to the spool (ADR-0019, see the module doc): `record` then
    /// writes an entry the database cannot take within `config.timeout` to
    /// `dir` instead of losing it. `dir` is created if missing and the
    /// entries already waiting there (an earlier run) are loaded, so build
    /// the service once at startup, then call [`AuditLogService::flush_spool`]
    /// and [`AuditLogService::spawn_spool_flusher`].
    ///
    /// Requires migration `0008_audit_log_pending_id.sql` (the `pending_id`
    /// column and its unique index): without it every spooled `record` fails
    /// its INSERT and lands in the spool, and no flush succeeds.
    ///
    /// Use a directory of its own per database (e.g. next to the SQLite file
    /// or in the app's data directory); several processes writing to the
    /// same database may share it.
    pub fn with_spool(
        mut self,
        dir: impl Into<PathBuf>,
        config: SpoolConfig,
    ) -> Result<Self, BantoError> {
        self.spool = Some(Arc::new(Spool::open(dir.into(), config)?));
        Ok(self)
    }

    /// Write one audit entry. `Result`-returning (unlike
    /// [`AuditLogService::record`]) so unit tests can assert on failure
    /// modes; every REST/Tauri call site should use `record` instead, which
    /// never fails the caller's real operation over an audit-write hiccup.
    pub async fn try_record(&self, entry: AuditEntry<'_>) -> Result<(), BantoError> {
        match &self.db {
            Db::Sqlite(pool) => insert_entry!(pool, banto_storage::Dialect::Sqlite, entry),
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => insert_entry!(pool, banto_storage::Dialect::Postgres, entry),
        }
    }

    /// Fire-and-forget wrapper around [`AuditLogService::try_record`] (spec
    /// M14 design decision): a failure to WRITE an audit entry must never
    /// fail the operation being audited (e.g. an `items.create` that
    /// otherwise succeeded) - it is only logged as a warning (`eprintln` by
    /// default, or the sink of [`AuditLogService::with_log_sink`]; this
    /// workspace has no `tracing` dependency, see the root `Cargo.toml`).
    /// Every REST handler and Tauri command calls this, not `try_record`,
    /// directly.
    ///
    /// With a spool ([`AuditLogService::with_spool`], ADR-0019) a failed or
    /// hanging write is spooled instead of lost, and `record` returns within
    /// about [`SpoolConfig::timeout`] - see the module doc. Without one,
    /// unchanged.
    pub async fn record(&self, entry: AuditEntry<'_>) {
        self.record_confirmed(entry).await;
    }

    /// Whether the insert or a durable spool write was acknowledged.
    /// A timed-out insert may still finish, so never retry a false result blindly.
    pub async fn record_confirmed(&self, entry: AuditEntry<'_>) -> bool {
        if let Some(spool) = &self.spool {
            return self.record_spooled(spool, entry).await;
        }
        let action = entry.action.to_string();
        let resource = entry.resource.to_string();
        if let Err(err) = self.try_record(entry).await {
            (self.log)(&format!(
                "banto: 監査ログの記録に失敗しました（action={action}, resource={resource}）: {err}"
            ));
            return false;
        }
        true
    }

    async fn record_spooled(&self, spool: &Arc<Spool>, entry: AuditEntry<'_>) -> bool {
        let pending = PendingEntry::new(
            &entry,
            uuid::Uuid::new_v4().to_string(),
            pending_ts(self.db.dialect(), SystemTime::now()),
        );
        // The INSERT runs in its own task so a timeout does not cancel it:
        // dropping the `JoinHandle` detaches the task, which may still
        // complete later (the flush then finds the row by `pending_id`).
        let db = self.db.clone();
        let attempt = pending.clone();
        let insert = tokio::spawn(async move { insert_pending(&db, &attempt, false).await });
        match wait_for_insert(spool.config.timeout, insert).await {
            InsertWait::Completed => {
                // Local backlog, or a directory not read for
                // `flush_interval` (another process may have spooled to it).
                if spool.should_flush_after_success() {
                    let svc = self.clone();
                    tokio::spawn(async move { svc.flush_spool_if_idle().await });
                }
                true
            }
            InsertWait::NeedsSpool(reason) => spool.write(&self.log, pending, reason).await,
        }
    }

    /// Write `entries` in **one transaction**, in the order given (`id`
    /// ascends in that order): all rows or none. Nothing to write is `Ok`.
    /// An `Err` is not proof that no row is in: when the answer to the COMMIT
    /// itself is lost, all of them may be.
    /// The statements are multi-row INSERTs of [`MANY_CHUNK`] rows, not one
    /// round trip a row. Like [`AuditLogService::try_record`] it returns the
    /// error, takes `ts` from the column DEFAULT and never spools.
    pub async fn try_record_many(&self, entries: &[AuditEntry<'_>]) -> Result<(), BantoError> {
        if entries.is_empty() {
            return Ok(());
        }
        let details = detail_texts(entries.iter().map(|entry| entry.detail.as_ref()))?;
        match &self.db {
            Db::Sqlite(pool) => {
                let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
                insert_entries!(tx, Sqlite, entries, details);
                tx.commit().await.map_err(banto_storage::storage_error)
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
                insert_entries!(tx, sqlx::Postgres, entries, details);
                tx.commit().await.map_err(banto_storage::storage_error)
            }
        }
    }

    /// [`AuditLogService::record`] for many entries at once (Issue #1362: a
    /// bulk edit writes one row for each record it changed): one
    /// transaction, in the order given, and it never fails the caller.
    ///
    /// **"All or none" and the order are promises of that transaction**, not
    /// of entries that went through the spool. Those are flushed one by one,
    /// so for a while (or, if some were lost, for good) only part of them is
    /// in `audit_log`. A flush takes them in the order given, but when a
    /// timed-out transaction commits late, when several processes flush one
    /// directory, or when a file was unreadable for a moment, `id` may not
    /// follow that order. What always holds is at most one row an entry. To
    /// find the rows of one operation use a mark in `detail`, not adjacent
    /// `id`s.
    ///
    /// Without a spool a failed transaction writes no row and logs one line (the
    /// count, and the first entry's `action` and `resource` - never the
    /// contents). With a spool ([`AuditLogService::with_spool`], ADR-0019)
    /// the wait of [`SpoolConfig::timeout`] is spent **once for the whole
    /// call**, not once an entry; on an error or no answer in time every
    /// entry is spooled (see [`AuditLogService::record_many_confirmed`] for
    /// the cases where some cannot be), and one line is logged for the call.
    pub async fn record_many(&self, entries: &[AuditEntry<'_>]) {
        self.record_many_confirmed(entries).await;
    }

    /// [`AuditLogService::record_many`], returning whether **every** entry
    /// was confirmed: `true` when the transaction is known to have committed,
    /// or when each entry is in a spool file. `false` means **at least one
    /// entry could not be confirmed** - not that it is missing, and never
    /// that the call may be repeated: a transaction that timed out, or whose
    /// COMMIT answer was lost, may be in after all. It is returned when there
    /// is no spool and the write reported an error, the spool had room for
    /// only some ([`SpoolConfig::max_files`]; the first ones that fit are
    /// spooled, the rest counted in [`SpoolBacklog::dropped`]), or a spool
    /// file could not be written (counted in [`SpoolBacklog::failed`]; the
    /// others are still written).
    ///
    /// Each entry gets its `pending_id` and the call's `ts` before the
    /// INSERT, and the spool file and the flush reuse them, so an entry is
    /// stored once whichever of the late transaction and the flush gets to
    /// it first.
    pub async fn record_many_confirmed(&self, entries: &[AuditEntry<'_>]) -> bool {
        let Some(first) = entries.first() else {
            return true;
        };
        if let Some(spool) = &self.spool {
            return self.record_many_spooled(spool, entries).await;
        }
        if let Err(err) = self.try_record_many(entries).await {
            (self.log)(&format!(
                "banto: 監査ログの記録に失敗しました（件数={}, action={}, resource={}）: {err}",
                entries.len(),
                first.action,
                first.resource
            ));
            return false;
        }
        true
    }

    async fn record_many_spooled(&self, spool: &Arc<Spool>, entries: &[AuditEntry<'_>]) -> bool {
        let ts = pending_ts(self.db.dialect(), SystemTime::now());
        let pending: Vec<PendingEntry> = entries
            .iter()
            .zip(ordered_pending_ids(entries.len()))
            .map(|(entry, pending_id)| PendingEntry::new(entry, pending_id, ts.clone()))
            .collect();
<<<<<<< HEAD
        // One task and one wait for the whole transaction (see
        // `record_spooled` for why it is a task).
        let db = self.db.clone();
        let attempt = pending.clone();
        let insert = tokio::spawn(async move { insert_pending_many(&db, &attempt).await });
        match wait_for_insert(spool.config.timeout, insert).await {
            InsertWait::Completed => {
                if spool.should_flush_after_success() {
                    let svc = self.clone();
                    tokio::spawn(async move { svc.flush_spool_if_idle().await });
                }
                true
            }
            InsertWait::NeedsSpool(reason) => spool.write_many(&self.log, pending, reason).await,
=======
        self.store_pending_many(spool, pending).await
    }

    /// The transaction, the one wait for it and, if needed, the spooling of
    /// `pending`, all in a task of their own: when the caller's future is
    /// dropped meanwhile, the entries are still stored or spooled, and the
    /// slots [`Spool::write_many`] reserved are released and its failures
    /// counted (left behind, they would use up [`SpoolConfig::max_files`]
    /// until a restart).
    async fn store_pending_many(&self, spool: &Arc<Spool>, pending: Vec<PendingEntry>) -> bool {
        let count = pending.len();
        let svc = self.clone();
        let spool = spool.clone();
        let stored = tokio::spawn(async move {
            // One task and one wait for the whole transaction (see
            // `record_spooled` for why it is a task).
            let db = svc.db.clone();
            let attempt = pending.clone();
            let insert = tokio::spawn(async move { insert_pending_many(&db, &attempt).await });
            match wait_for_insert(spool.config.timeout, insert).await {
                InsertWait::Completed => {
                    if spool.should_flush_after_success() {
                        tokio::spawn(async move { svc.flush_spool_if_idle().await });
                    }
                    true
                }
                InsertWait::NeedsSpool(reason) => spool.write_many(&svc.log, pending, reason).await,
            }
        });
        match stored.await {
            Ok(confirmed) => confirmed,
            Err(err) => {
                (self.log)(&format!(
                    "banto: 監査ログ {count} 件の記録の処理が途中で止まりました: {err}"
                ));
                false
            }
>>>>>>> origin/main
        }
    }

    /// The spool's backlog as seen by this process (ADR-0019). All zero /
    /// `None` without a spool.
    pub fn spool_backlog(&self) -> SpoolBacklog {
        self.spool
            .as_ref()
            .map(|spool| spool.backlog())
            .unwrap_or_default()
    }

    /// Write the spooled entries into `audit_log`, oldest first (`ts`, then
    /// `pending_id`), and remove each file once its row is in (ADR-0019).
    /// Call it once at startup (after the migrations); `record` and
    /// [`AuditLogService::spawn_spool_flusher`] also trigger it. Waits for a
    /// flush already running in this service. A database error or timeout
    /// stops the flush (the rest stay spooled) and is reported in
    /// [`SpoolFlushReport::error`]; `Err` only when the spool directory
    /// cannot be read. Without a spool, does nothing.
    pub async fn flush_spool(&self) -> Result<SpoolFlushReport, BantoError> {
        let Some(spool) = &self.spool else {
            return Ok(SpoolFlushReport::default());
        };
        let _guard = spool.flush_lock.lock().await;
        self.flush_locked(spool).await
    }

    /// [`AuditLogService::flush_spool`] unless one is already running (the
    /// background triggers do not queue up behind it).
    async fn flush_spool_if_idle(&self) {
        let Some(spool) = &self.spool else { return };
        let Ok(_guard) = spool.flush_lock.try_lock() else {
            return;
        };
        if let Err(err) = self.flush_locked(spool).await {
            (self.log)(&format!(
                "banto: 監査ログの保留分を流し込めませんでした: {err}"
            ));
        }
    }

    async fn flush_locked(&self, spool: &Spool) -> Result<SpoolFlushReport, BantoError> {
        let scan = spool.scan(&self.log).await?;
        let total = scan.entries.len() as u64;
        let mut report = SpoolFlushReport {
            quarantined: scan.quarantined,
            ..Default::default()
        };
        for (path, entry) in scan.entries {
            let inserted =
                tokio::time::timeout(spool.config.timeout, insert_pending(&self.db, &entry, true))
                    .await;
            match inserted {
                Ok(Ok(())) => {
                    spool.remove(&self.log, path, &entry.pending_id).await;
                    report.flushed += 1;
                }
                Ok(Err(err)) => {
                    report.error = Some(format!("error: {err}"));
                    break;
                }
                Err(_) => {
                    report.error = Some("timeout".to_string());
                    break;
                }
            }
        }
        spool
            .reconcile(
                report
                    .error
                    .as_ref()
                    .map(|err| format!("流し込みを中断: {err}")),
            )
            .await;
        report.remaining = spool.count() as u64;
        if total > 0 || report.quarantined > 0 {
            (self.log)(&format!(
                "banto: 監査ログの保留分を {} 件 DB へ流し込みました（残り {} 件、隔離 {} 件{}）",
                report.flushed,
                report.remaining,
                report.quarantined,
                report
                    .error
                    .as_ref()
                    .map(|err| format!("、中断: {err}"))
                    .unwrap_or_default()
            ));
        }
        Ok(report)
    }

    /// Start the periodic flush (ADR-0019): every
    /// [`SpoolConfig::flush_interval`] it reads the spool directory and
    /// flushes what it finds - even when this process's own backlog is
    /// empty, because another process sharing the directory may have spooled
    /// entries this one never saw (a `read_dir` per interval; nothing is
    /// logged when the directory is empty). Returns `None` without a spool.
    /// The task holds a clone of this service (and so of its pool) - abort
    /// the handle when shutting down. Must be called inside a Tokio runtime.
    pub fn spawn_spool_flusher(&self) -> Option<tokio::task::JoinHandle<()>> {
        let spool = self.spool.clone()?;
        let svc = self.clone();
        Some(tokio::spawn(async move {
            let mut tick = tokio::time::interval(spool.config.flush_interval);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            tick.tick().await; // the first tick is immediate
            loop {
                tick.tick().await;
                svc.flush_spool_if_idle().await;
            }
        }))
    }

    /// Filtered/sorted/paginated read (spec M14's admin-only viewer) with no
    /// snapshot boundary. Same result as [`AuditLogService::list_as_of`] with
    /// `as_of_id: None` minus the boundary it picked (that boundary is the
    /// newest row at the time of the read, so the result covers the whole
    /// table exactly as before Issue #248). Kept with its original return
    /// type so existing callers (and derived apps) stay unchanged.
    pub async fn list(&self, params: ListParams) -> Result<ListResult<AuditLogEntry>, BantoError> {
        let list = self.list_as_of(params, None).await?;
        Ok(ListResult {
            rows: list.rows,
            total_count: list.total_count,
        })
    }

    /// Filtered/sorted/paginated read (spec M14's admin-only viewer), same
    /// `banto_storage::list_query` pattern as
    /// `admin_template_core::items::ItemsService::list`. Deliberately called
    /// only from the admin-gated `/api/audit-log/list` route / `audit_log_list`
    /// command - this service itself has no RBAC awareness (see this
    /// module's doc comment).
    ///
    /// **`as_of_id` is a snapshot boundary** (Issue #248, spec §4.1): when
    /// given, only rows with `id <= as_of_id` are counted and listed. When
    /// omitted, the boundary is the largest `id` at the time of this read
    /// (`0` for an empty table), which covers every row - so a caller that
    /// omits it gets the same rows and count as before. The boundary used
    /// is returned in [`AuditLogList::as_of_id`]; a block-fetching viewer
    /// (`@banto/admin-core`'s `SnapshotListResource`) pins the one its first
    /// answer returned and sends it with every later block of the same
    /// generation, so rows **added** between two block requests do not
    /// shift `OFFSET`. This relies on `audit_log.id` growing monotonically
    /// and never being reused (SQLite `AUTOINCREMENT`, PostgreSQL
    /// `IDENTITY`; migration `0005_audit_log.sql`) and on audit rows never
    /// being updated.
    ///
    /// The boundary does **not** keep the set fixed by itself: retention
    /// pruning ([`AuditLogService::prune`]) removes rows inside it, and on
    /// PostgreSQL a writer that allocated a lower `id` can commit after the
    /// boundary was picked and add a row inside it (SQLite writes one at a
    /// time, so there a row below the boundary is always committed before a
    /// higher id exists). Either shifts `OFFSET`. The viewer stops reading
    /// the generation when an answer differs from the generation's first in
    /// **the count or the deletion epoch** ([`AuditLogList::deletion_epoch`]):
    /// a late commit alone raises the count, a prune alone lowers the count
    /// and advances the epoch, and a late commit plus an equally large prune
    /// (the count is unchanged) still advances the epoch. The count alone
    /// would miss that last case (a duplicated row, no expiry, Issue #248
    /// review). Rows are never deleted outside `prune` (restoring a backup
    /// replaces the whole database and restarts the app). The callers also
    /// skip the opportunistic prune for bounded reads (see the REST route /
    /// Tauri command) so a page's own reads do not expire it.
    ///
    /// **The boundary, the rows and the count come from one read
    /// transaction** together with the deletion epoch, so one answer never
    /// mixes two points in time (the comparisons above depend on it). PostgreSQL runs it as
    /// `REPEATABLE READ, READ ONLY` - its default `READ COMMITTED` would
    /// give every statement its own snapshot; a SQLite read transaction
    /// already reads one snapshot.
    ///
    /// The order is total: `column_map()` registers `id`, so
    /// `append_order_by` ends `ORDER BY` with `id` in the direction of the
    /// last sort key (Issue #243) - rows sharing a `ts` second keep one
    /// order across blocks.
    pub async fn list_as_of(
        &self,
        params: ListParams,
        as_of_id: Option<i64>,
    ) -> Result<AuditLogList, BantoError> {
        let mut columns = column_map();
        if let Some(max) = self.max_rows {
            columns = columns.max_rows(max);
        }
        // The bounded set is wrapped as a subquery aliased `audit_log`, so the
        // column whitelist (`column_map`) and `apply_list_params` apply to it
        // unchanged (`append_where` writes its own ` WHERE `). Migration 0010
        // computes and indexes record_resource/record_id on write, including
        // spooled and older rows, so the filtered history need not parse the
        // full audit table on each read.
        const SELECT_ROWS: &str =
            "SELECT id, ts, actor_username, actor_id, actor_role, actor_kind, actor_uid, action, resource, entity_id, detail, origin, result \
             FROM (SELECT * FROM audit_log WHERE id <= ";
        const SELECT_COUNT: &str = "SELECT COUNT(*) FROM (SELECT * FROM audit_log WHERE id <= ";
        const BOUNDED_ALIAS: &str = ") AS audit_log";
        const SELECT_MAX_ID: &str = "SELECT MAX(id) FROM audit_log";
        // The key literal here and in `prune` is [`DELETION_EPOCH_KEY`]
        // (`deletion_epoch_uses_the_documented_settings_key` pins it).
        const SELECT_EPOCH: &str = "SELECT value FROM settings WHERE key = 'audit.deletion_epoch'";
        // Per-backend `QueryBuilder`/`list_query` dispatch, same shape as
        // `admin_template_core::items::ItemsService::list` (see that method's
        // comment).
        match &self.db {
            Db::Sqlite(pool) => {
                let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
                let as_of_id = match as_of_id {
                    Some(id) => id,
                    None => sqlx::query_scalar::<_, Option<i64>>(SELECT_MAX_ID)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?
                        .unwrap_or(0),
                };

                let mut rows_builder: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_ROWS);
                rows_builder.push_bind(as_of_id);
                rows_builder.push(BOUNDED_ALIAS);
                banto_storage::list_query::sqlite::apply_list_params(
                    &mut rows_builder,
                    &columns,
                    &params,
                )?;
                let rows: Vec<AuditLogEntry> = rows_builder
                    .build_query_as::<AuditLogEntry>()
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;

                let mut count_builder: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_COUNT);
                count_builder.push_bind(as_of_id);
                count_builder.push(BOUNDED_ALIAS);
                banto_storage::list_query::sqlite::append_list_where(
                    &mut count_builder,
                    &columns,
                    &params,
                )?;
                let total_count: i64 = count_builder
                    .build_query_scalar()
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;

                let deletion_epoch = parse_epoch(
                    sqlx::query_scalar::<_, String>(SELECT_EPOCH)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?,
                );

                tx.commit().await.map_err(banto_storage::storage_error)?;
                Ok(AuditLogList {
                    rows,
                    total_count: total_count as u64,
                    as_of_id,
                    deletion_epoch,
                })
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
                // Must be the transaction's first statement (PostgreSQL rejects
                // it after a query has run).
                sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                    .execute(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;
                let as_of_id = match as_of_id {
                    Some(id) => id,
                    None => sqlx::query_scalar::<_, Option<i64>>(SELECT_MAX_ID)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?
                        .unwrap_or(0),
                };

                let mut rows_builder: QueryBuilder<sqlx::Postgres> = QueryBuilder::new(SELECT_ROWS);
                rows_builder.push_bind(as_of_id);
                rows_builder.push(BOUNDED_ALIAS);
                banto_storage::list_query::postgres::apply_list_params(
                    &mut rows_builder,
                    &columns,
                    &params,
                )?;
                let rows: Vec<AuditLogEntry> = rows_builder
                    .build_query_as::<AuditLogEntry>()
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;

                let mut count_builder: QueryBuilder<sqlx::Postgres> =
                    QueryBuilder::new(SELECT_COUNT);
                count_builder.push_bind(as_of_id);
                count_builder.push(BOUNDED_ALIAS);
                banto_storage::list_query::postgres::append_list_where(
                    &mut count_builder,
                    &columns,
                    &params,
                )?;
                let total_count: i64 = count_builder
                    .build_query_scalar()
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(banto_storage::storage_error)?;

                let deletion_epoch = parse_epoch(
                    sqlx::query_scalar::<_, String>(SELECT_EPOCH)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?,
                );

                tx.commit().await.map_err(banto_storage::storage_error)?;
                Ok(AuditLogList {
                    rows,
                    total_count: total_count as u64,
                    as_of_id,
                    deletion_epoch,
                })
            }
        }
    }

    /// The opportunistic prune in front of the audit-log list, shared by the
    /// REST route and the Tauri command: applies the stored retention policy,
    /// best-effort (a settings or prune failure must never block an admin from
    /// viewing existing entries, so both are discarded).
    ///
    /// **A bounded read (`as_of_id` given = block 2+ of a viewer generation)
    /// does not prune** (Issue #248, same as banto-industrial #448/#464): a
    /// prune deletes rows inside the boundary, which the viewer must treat as
    /// an expired snapshot. With the row cap reached and entries still being
    /// written, every list call deletes the oldest rows, so pruning here would
    /// expire every generation at its second block. The unbounded read (the
    /// first block of a generation, i.e. the viewer's "reload") still prunes.
    pub async fn prune_before_list(&self, settings: &SettingsService, as_of_id: Option<i64>) {
        if as_of_id.is_none() {
            if let Ok(config) = settings.audit_config().await {
                let _ = self
                    .prune(config.retention_days, config.retention_rows)
                    .await;
            }
        }
    }

    /// Retention-based pruning (spec M14): delete rows older than
    /// `retention_days` (if `Some`), then - separately - delete the oldest
    /// rows beyond `retention_rows` (if `Some`), oldest-first by `id`
    /// (`AUTOINCREMENT` guarantees `id` order matches insertion order,
    /// which is a more reliable "oldest" tiebreak than `ts` alone since
    /// several rows can share the same second). `None` means unlimited for
    /// that dimension (spec: "0以下は「無制限」として None 扱い" - callers
    /// normalize at the settings layer, see
    /// `crate::settings::SettingsService::audit_config`; this method also
    /// treats a non-positive value defensively as "skip this dimension").
    ///
    /// Called opportunistically (spec: "サーバ/アプリ起動時に1回 + list実行時に
    /// 軽く") rather than from a dedicated background task - see the REST/
    /// Tauri call sites' comments for why that is sufficient here.
    ///
    /// **The deletions and the deletion epoch move together** (Issue #248
    /// review): both deletes run in one transaction that, when it deleted
    /// anything, also advances [`DELETION_EPOCH_KEY`] in `settings`. A
    /// reader's snapshot therefore sees either the rows and the old epoch or
    /// neither and the new one - the invariant [`AuditLogList::deletion_epoch`]
    /// relies on. The row-cap delete computes its excess inside the `DELETE`
    /// (no read-then-write gap between counting and deleting).
    ///
    /// Returns the total number of rows deleted.
    pub async fn prune(
        &self,
        retention_days: Option<i64>,
        retention_rows: Option<i64>,
    ) -> Result<u64, BantoError> {
        let days = retention_days.filter(|d| *d > 0);
        let max_rows = retention_rows.filter(|r| *r > 0);
        if days.is_none() && max_rows.is_none() {
            return Ok(0);
        }

        // The "N days ago" interval arithmetic is the largest dialect gap in
        // this crate: SQLite's `datetime('now', '-N days')` modifier has no
        // Postgres analogue, so each backend gets its own hand-written SQL.
        // The SQLite string is byte-identical to the pre-V2 query. Postgres
        // casts the TEXT `ts` to `timestamptz` (it has no `text <
        // timestamptz` operator; the stored `now()::text` values round-trip)
        // and binds `days` as `int8` while `make_interval` wants `int4`.
        const SQLITE_DAYS: &str =
            "DELETE FROM audit_log WHERE ts < datetime('now', '-' || ? || ' days')";
        // Oldest-first-by-`id` delete of everything beyond the cap; the excess
        // is computed in the same statement.
        const SQLITE_ROWS: &str = "DELETE FROM audit_log WHERE id IN \
             (SELECT id FROM audit_log ORDER BY id ASC \
              LIMIT max(0, (SELECT COUNT(*) FROM audit_log) - ?))";
        // `CAST('garbage' AS INTEGER)` is 0 in SQLite, so a hand-edited value
        // restarts from 1 instead of failing the prune.
        const SQLITE_BUMP: &str = "INSERT INTO settings (key, value) VALUES ('audit.deletion_epoch', '1') \
             ON CONFLICT(key) DO UPDATE SET value = CAST(CAST(settings.value AS INTEGER) + 1 AS TEXT)";

        match &self.db {
            Db::Sqlite(pool) => {
                let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
                let mut deleted: u64 = 0;
                if let Some(days) = days {
                    deleted += sqlx::query(SQLITE_DAYS)
                        .bind(days)
                        .execute(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?
                        .rows_affected();
                }
                if let Some(max_rows) = max_rows {
                    deleted += sqlx::query(SQLITE_ROWS)
                        .bind(max_rows)
                        .execute(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?
                        .rows_affected();
                }
                if deleted > 0 {
                    sqlx::query(SQLITE_BUMP)
                        .execute(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                }
                tx.commit().await.map_err(banto_storage::storage_error)?;
                Ok(deleted)
            }
            #[cfg(feature = "postgres")]
            Db::Postgres(pool) => {
                const PG_DAYS: &str = "DELETE FROM audit_log WHERE ts::timestamptz < NOW() - make_interval(days => $1::int)";
                const PG_ROWS: &str = "DELETE FROM audit_log WHERE id IN \
                     (SELECT id FROM audit_log ORDER BY id ASC \
                      LIMIT GREATEST(0, (SELECT COUNT(*) FROM audit_log) - $1))";
                // `ON CONFLICT DO UPDATE` locks the row, so two concurrent
                // prunes each advance the epoch. A value that is not an integer
                // (hand-edited) restarts from 1 instead of failing the prune.
                const PG_BUMP: &str = "INSERT INTO settings (key, value) VALUES ('audit.deletion_epoch', '1') \
                     ON CONFLICT (key) DO UPDATE SET value = ((CASE WHEN settings.value ~ '^-?[0-9]{1,18}$' \
                     THEN settings.value::bigint ELSE 0 END) + 1)::text";
                let mut tx = pool.begin().await.map_err(banto_storage::storage_error)?;
                let mut deleted: u64 = 0;
                if let Some(days) = days {
                    deleted += sqlx::query(PG_DAYS)
                        .bind(days)
                        .execute(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?
                        .rows_affected();
                }
                if let Some(max_rows) = max_rows {
                    deleted += sqlx::query(PG_ROWS)
                        .bind(max_rows)
                        .execute(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?
                        .rows_affected();
                }
                if deleted > 0 {
                    sqlx::query(PG_BUMP)
                        .execute(&mut *tx)
                        .await
                        .map_err(banto_storage::storage_error)?;
                }
                tx.commit().await.map_err(banto_storage::storage_error)?;
                Ok(deleted)
            }
        }
    }
}

#[cfg(test)]
mod tests;
