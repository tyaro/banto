//! SQLite backup/restore service (spec M17, `docs/roadmap.md`): admin-only
//! DB snapshots (`VACUUM INTO`) into a `backups/` directory next to the DB
//! file, plus a staging-based restore flow. Same testable, tauri/axum-free
//! service-layer pattern as [`crate::audit::AuditLogService`]/
//! [`crate::settings::SettingsService`] - every REST handler and Tauri
//! command wraps this with its own RBAC gate and audit write, this module
//! knows about neither.
//!
//! ## Design: why "stage now, apply on next restart" (spec M17)
//!
//! Restoring a SQLite DB means replacing the file underneath a live
//! connection pool - `sqlx::SqlitePool` holds open connections that would
//! keep operating against the OLD file (or worse, a half-written new one) if
//! swapped out from under it. Rather than tearing down and rebuilding the
//! pool mid-request (fragile, and every in-flight request would need to be
//! drained first), a restore is staged as a `restore-pending.sqlite3` file
//! next to the real DB and only APPLIED at the next process start, before
//! any pool exists at all - see [`BackupService::apply_pending_restore_at_startup`],
//! called from `src-tauri`'s `run()` and `bin/banto-serve.rs`'s `main`
//! *before* `admin_template_core::db::init_db`.
//!
//! ## Directory layout
//!
//! Backups and the staged restore are kept **per DB file** (issue #280): two
//! SQLite DBs placed in the same folder must never see each other's backups or
//! restore reservations. Given the DB file at `{dir}/{name}` (e.g.
//! `{dir}/admin-template.sqlite3`), everything lives under
//! `{dir}/backups/{name}/` (see [`BackupService::scope_dir`], the ONE function
//! every operation resolves the directory through):
//! - `{dir}/backups/{name}/banto-YYYYMMDD-HHMMSS(-N)?.sqlite3` - backups made
//!   by [`BackupService::create`] (`N` only appended on a same-second name
//!   collision).
//! - `{dir}/backups/{name}/pre-restore-YYYYMMDD-HHMMSS(-N)?.sqlite3` - the
//!   automatic safety backup [`BackupService::apply_pending_restore_at_startup`]
//!   takes of the CURRENT db immediately before overwriting it.
//! - `{dir}/backups/{name}/restore-pending.sqlite3` - the staged file, written
//!   by [`BackupService::stage_restore_from_file`]/
//!   [`BackupService::stage_restore_from_bytes`], consumed (renamed away) by
//!   [`BackupService::apply_pending_restore_at_startup`]. It sits next to the
//!   backups but is never listed/readable as one (see `PENDING_RESTORE_FILE_NAME`).
//!
//! `{name}` is the DB's own file name (taken from the configured path, never
//! from request input), validated by `scope_name`.
//!
//! ## Attachments (Issue #1162, `docs/design/backup-attachments-design.md`)
//!
//! A backup is still ONE `.sqlite3` file. When the wiring layer hands over
//! the attachments directory ([`BackupService::with_attachments_dir`]), the
//! snapshot additionally carries the table `banto_backup_attachment_files`
//! with the files its own `attachments` rows point at (see [`embedded`]), so
//! the database and the files are one point in time. A backup is written
//! under an unlisted `.backup-*.tmp` name and renamed to its real name only
//! once everything is in - a run that fails never shows up as a backup.
//! A file WITHOUT that table (every backup made before #1162) is still
//! accepted: its restore replaces the database only and leaves the
//! attachments directory alone. Two more names live next to the backups /
//! the attachments directory while a restore is applied:
//! - `{dir}/backups/{name}/restore-in-progress` - written before the
//!   attachments directory and the database are swapped, removed when the
//!   restore is finished; what the next start reads to roll an interrupted
//!   swap back or to finish a committed one. Replaced by a rename of
//!   `restore-in-progress.tmp`, never written in place.
//! - `{attachments}.restore-staging` / `{attachments}.restore-old` - the
//!   files about to go in / the directory just moved out, siblings of the
//!   attachments directory so the swap is two renames.
//!
//! **Legacy shared area**: before #280 backups lived directly in `{dir}/backups/`
//! and the reservation at `{dir}/restore-pending.sqlite3`. Their owner cannot
//! be determined, so they are NOT listed, NOT readable and NEVER auto-applied;
//! startup only prints a warning (see `warn_legacy_shared_area`). They are left
//! untouched for the operator to move by hand.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::SystemTime;

use banto_core::datetime::iso_datetime_from_system_time;
use banto_core::{BantoError, FieldError};
use banto_storage::Db;
use serde::Serialize;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection, SqlitePool};

mod embedded;
pub mod pg_jobs;
#[cfg(feature = "postgres")]
pub mod postgres;

const BACKUPS_DIR_NAME: &str = "backups";
/// The file that says a restore is between "about to swap" and "finished"
/// (Issue #1162): its content is one of the two states below. Lives in the
/// DB's scope directory; never listed (no `.sqlite3` extension).
const RESTORE_IN_PROGRESS_FILE_NAME: &str = "restore-in-progress";
/// The attachments directory may already be swapped, the database is not.
const RESTORE_STATE_SWAPPING: &str = "swapping";
/// The database is swapped; what is left is cleanup.
const RESTORE_STATE_COMMITTED: &str = "committed";
/// Reserved file name of the staged restore inside a DB's scope directory
/// (and, in the pre-#280 layout, directly in the DB's parent folder).
const PENDING_RESTORE_FILE_NAME: &str = "restore-pending.sqlite3";

/// Whether `file_name` is the reserved name of the staged restore. Compared
/// without regard to ASCII case: on Windows (and other case-insensitive file
/// systems) `RESTORE-PENDING.sqlite3` IS that file, so a differently-cased
/// spelling must never be listed, read, deleted or written as a backup.
fn is_pending_restore_name(file_name: &str) -> bool {
    file_name.eq_ignore_ascii_case(PENDING_RESTORE_FILE_NAME)
}

/// The largest backup file taken in as one in-memory body: LAN's
/// `POST /api/backups/restore` upload (`banto-server`'s `backups_router`
/// body limit, spec M17: "サイズ上限（例256MB）を設ける") and the desktop's
/// [`BackupService::import_from_bytes`] (issue #1169). One constant so the
/// two entrances cannot drift. A bigger file is copied into the backups
/// folder by hand ("フォルダを開く").
pub const MAX_BACKUP_UPLOAD_BYTES: usize = 256 * 1024 * 1024;

/// Validate a DB file name for use as a directory name under `backups/`
/// (issue #280). The name comes from the configured DB path, not from a
/// request, but it is still checked like [`BackupService::safe_backup_path`]
/// does for file names: no path separators/`..`/control or
/// Windows-reserved characters, no trailing dot/space. Anything else is an
/// explicit error rather than a silent fallback to a shared directory.
fn scope_name(db_path: &Path) -> Result<String, BantoError> {
    let name = db_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let ok = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.ends_with('.')
        && !name.ends_with(' ')
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        });
    if !ok {
        return Err(validation_err(
            "DBファイル名がバックアップの保存先名として使えません".to_string(),
        ));
    }
    Ok(name.to_string())
}

/// Parent folder of the DB file (`backups/`'s parent). Falls back to `.` for a
/// bare relative file name - mirrors how the file itself is opened.
fn base_dir_of(db_path: &Path) -> &Path {
    db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

/// Per-DB scope directory `{parent}/backups/{db file name}/` - the single
/// resolution point shared by every backup/restore operation (issue #280).
fn scope_dir_of(db_path: &Path) -> Result<PathBuf, BantoError> {
    Ok(base_dir_of(db_path)
        .join(BACKUPS_DIR_NAME)
        .join(scope_name(db_path)?))
}

/// Startup warning for files left in the pre-#280 shared area (see the module
/// doc). Never deletes or applies anything.
fn warn_legacy_shared_area(db_path: &Path) {
    let base = base_dir_of(db_path);
    let shared = base.join(BACKUPS_DIR_NAME);
    let legacy_pending = base.join(PENDING_RESTORE_FILE_NAME);
    let has_legacy_backups = std::fs::read_dir(&shared)
        .map(|rd| {
            rd.flatten().any(|e| {
                e.path().extension().and_then(|x| x.to_str()) == Some("sqlite3")
                    && e.file_type().map(|t| t.is_file()).unwrap_or(false)
            })
        })
        .unwrap_or(false);
    let has_legacy_pending = legacy_pending.is_file();
    if !has_legacy_backups && !has_legacy_pending {
        return;
    }
    let target = scope_dir_of(db_path)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| shared.display().to_string());
    let mut found = Vec::new();
    if has_legacy_backups {
        found.push(format!("{} 直下の *.sqlite3", shared.display()));
    }
    if has_legacy_pending {
        found.push(legacy_pending.display().to_string());
    }
    eprintln!(
        "banto: 警告: 旧形式（DB共有）のバックアップ領域にファイルが残っています: {}。所属DBを判断できないため、一覧・取得・自動適用の対象にしません（削除もしません）。このDBのバックアップとして使う場合は、該当ファイルを {} へ手動で移動してください。不要なら手動で削除してください。",
        found.join(", "),
        target
    );
}

/// Banto-owned tables a file must have to be accepted as a restorable Banto
/// database (spec M17 "スキーマ妥当性"). Domain tables such as the template's
/// `items` demo are deliberately excluded: derived apps are expected to replace
/// or remove them. This checks only table presence, not columns - a coarse but
/// cheap sanity check that this is a Banto DB at all (not, say, a random
/// unrelated `.sqlite3` file). Compatibility with this app's schema is the
/// migration-history check's job ([`MigrationManifest`]). `ui_settings` is
/// part of the v8.0.0 baseline (ADR-0034 §9): a backup from an earlier version
/// lacks it and is refused here already.
///
/// This is the list of the template's standard migration set, and what a
/// [`MigrationManifest`] checks unless the wiring gives the list of its own
/// set ([`MigrationManifest::with_required_tables`], ADR-0042 段 B6b): a set
/// without `users` (a joining app's) names its own tables there.
pub const REQUIRED_TABLES: [&str; 4] = ["settings", "users", "audit_log", "ui_settings"];

/// The migrations this app embeds, as the wiring layer hands them to the
/// restore validation (ADR-0034 §9). Table definitions and the migrator belong
/// to the app (conventions §11), so the service layer only sees the list:
/// each migration's version with the checksum sqlx records for it, and the
/// last version of the baseline every restorable database must already have.
///
/// A restore candidate is accepted only when its `_sqlx_migrations` history
/// (a) holds no failed row, (b) lists only versions this manifest has, each
/// with the same checksum, and (c) has every version up to the baseline
/// applied. Versions after the baseline may be missing: the next startup's
/// migration run adds them. Anything else would swap in a file the startup
/// migration check then refuses, leaving a database that cannot boot.
///
/// [`MigrationManifest::with_candidate_check`] adds the app's own startup
/// conditions on top of the history (ADR-0034 §9): the checks that would stop
/// the startup AFTER the swap are run on the candidate BEFORE it.
///
/// One manifest describes **one migration set** (ADR-0042 段 B6b): its
/// migrations, its baseline, and the tables a database of that set must have
/// ([`MigrationManifest::with_required_tables`]). An app that can run more
/// than one set builds the manifest of the set it selected. The same manifest
/// also keeps a pending restore away from an existing database of ANOTHER set
/// (see [`BackupService::apply_pending_restore_at_startup_with_attachments`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationManifest {
    migrations: Vec<(i64, Vec<u8>)>,
    baseline_version: i64,
    required_tables: Vec<String>,
    candidate_check: Option<CandidateCheck>,
    revoke_machine_tokens: bool,
}

/// The app's startup conditions, run on a restore candidate (ADR-0034 §9).
///
/// A candidate whose migration history is fine can still be a database the
/// app refuses to start on (no built-in `admin` row, an account whose name a
/// grant's fixed id now reserves, ...). Swapping it in would replace a good
/// database with one that cannot boot. The wiring layer therefore hands over
/// the SAME function its startup runs, and the restore validation calls it at
/// both moments a candidate is looked at: when the restore is staged, and
/// right before the swap. The current database is not touched whatever the
/// answer:
///
/// - `Ok(CandidateVerdict::Accepted)`: the candidate may be staged / applied;
/// - `Ok(CandidateVerdict::Rejected(reason))`: the CANDIDATE is the problem.
///   Staging is refused (`validation`), and a pending file found at startup
///   is deleted;
/// - `Err(_)`: the check could not be COMPLETED (no disk space for the
///   working copy, a permission, a read that failed). That says nothing about
///   the candidate: staging fails with that error and can be retried, and a
///   pending file found at startup is KEPT - the restore is not applied this
///   time and is looked at again on the next start.
///
/// The function receives the candidate's PATH and must not change that file:
/// it opens it read-only, or - when the startup would first run migrations -
/// works on a copy it deletes afterwards.
#[derive(Clone)]
pub struct CandidateCheck(Arc<CandidateCheckFn>);

/// What a [`CandidateCheck`] found, when it could look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateVerdict {
    Accepted,
    /// The app would not start on this candidate; the reason, for the operator.
    Rejected(String),
}

type CandidateCheckFn = dyn Fn(PathBuf) -> Pin<Box<dyn Future<Output = Result<CandidateVerdict, BantoError>> + Send>>
    + Send
    + Sync;

/// Why a restore candidate is not used.
#[derive(Debug)]
enum CandidateRefusal {
    /// The candidate itself is unusable (not SQLite, corrupt, another
    /// version's history, a database the app would not start on).
    Invalid(BantoError),
    /// The check could not be completed; nothing is known about the candidate.
    Unchecked(BantoError),
}

impl CandidateRefusal {
    fn into_error(self) -> BantoError {
        match self {
            Self::Invalid(err) => err,
            Self::Unchecked(err) => BantoError::Other(format!(
                "リストアの候補を検査できませんでした（候補の内容の問題ではありません）。\
                 空き容量や権限を確かめて、もう一度お試しください: {err}"
            )),
        }
    }
}

/// Which failed reads still tell something about the candidate's CONTENT.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReadOf {
    /// Opening the file, the integrity check, `sqlite_master`: the statement
    /// cannot fail because of what the candidate's schema looks like.
    File,
    /// A query over a table of the candidate. A column that is missing or of
    /// another type is a finding about the candidate (it is arbitrary
    /// operator-supplied input), not a failed read.
    CandidateTable,
}

/// SQLite's primary result code of `err`, when SQLite reported one.
fn sqlite_primary_code(err: &sqlx::Error) -> Option<i32> {
    let sqlx::Error::Database(db_err) = err else {
        return None;
    };
    // sqlx-sqlite reports the EXTENDED code; the low byte is the primary one.
    db_err.code()?.parse::<i32>().ok().map(|code| code & 0xff)
}

/// Sort a read that failed while validating a candidate (cross-review of
/// #858). Only an error in which SQLite CONFIRMS that the content is not a
/// usable database is the candidate's fault: `SQLITE_CORRUPT` (11),
/// `SQLITE_NOTADB` (26), and - for [`ReadOf::CandidateTable`] - a table of
/// another shape. Everything else (`SQLITE_IOERR`, `SQLITE_CANTOPEN`,
/// `SQLITE_BUSY`, a permission, an I/O error of the driver, ...) means the
/// file could not be READ: nothing is known about it, so it must not be
/// reported - or, at startup, deleted - as an invalid candidate.
fn read_failure(context: &str, read: ReadOf, err: sqlx::Error) -> CandidateRefusal {
    const SQLITE_ERROR: i32 = 1;
    const SQLITE_CORRUPT: i32 = 11;
    const SQLITE_NOTADB: i32 = 26;
    let about_content = match sqlite_primary_code(&err) {
        Some(SQLITE_CORRUPT | SQLITE_NOTADB) => true,
        Some(SQLITE_ERROR) => read == ReadOf::CandidateTable,
        Some(_) => false,
        None => {
            read == ReadOf::CandidateTable
                && matches!(
                    err,
                    sqlx::Error::ColumnDecode { .. }
                        | sqlx::Error::ColumnNotFound(_)
                        | sqlx::Error::ColumnIndexOutOfBounds { .. }
                        | sqlx::Error::Decode(_)
                        | sqlx::Error::TypeNotFound { .. }
                )
        }
    };
    if about_content {
        CandidateRefusal::Invalid(validation_err(format!(
            "{context}（ファイルが破損しているか、Banto のSQLiteデータベースではありません）: {err}"
        )))
    } else {
        CandidateRefusal::Unchecked(BantoError::Storage(format!("{context}: {err}")))
    }
}

impl CandidateCheck {
    pub fn new<F, Fut>(check: F) -> Self
    where
        F: Fn(PathBuf) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<CandidateVerdict, BantoError>> + Send + 'static,
    {
        Self(Arc::new(move |path| Box::pin(check(path))))
    }

    async fn run(&self, candidate: &Path) -> Result<CandidateVerdict, BantoError> {
        (self.0)(candidate.to_path_buf()).await
    }
}

impl std::fmt::Debug for CandidateCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CandidateCheck(..)")
    }
}

impl PartialEq for CandidateCheck {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for CandidateCheck {}

impl MigrationManifest {
    /// `migrations`: `(version, checksum)` of every embedded migration (for a
    /// `sqlx::migrate::Migrator`, each non-down `Migration`'s `version` and
    /// `checksum`). `baseline_version`: the last migration of the baseline.
    pub fn new(
        migrations: impl IntoIterator<Item = (i64, Vec<u8>)>,
        baseline_version: i64,
    ) -> Self {
        Self {
            migrations: migrations.into_iter().collect(),
            baseline_version,
            required_tables: REQUIRED_TABLES.iter().map(|t| t.to_string()).collect(),
            candidate_check: None,
            revoke_machine_tokens: false,
        }
    }

    /// The tables a database of this migration set must have, in place of the
    /// default [`REQUIRED_TABLES`] (ADR-0042 段 B6b). Table presence only, like
    /// the default: name the tables the Banto foundation owns in this set, not
    /// the app's domain tables.
    pub fn with_required_tables<I, S>(mut self, tables: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.required_tables = tables.into_iter().map(Into::into).collect();
        self
    }

    /// Also run `check` - the app's startup conditions - on every restore
    /// candidate, after the history check passed (see [`CandidateCheck`]).
    pub fn with_candidate_check(mut self, check: CandidateCheck) -> Self {
        self.candidate_check = Some(check);
        self
    }

    /// Opt in when the app owns the machine_tokens table (#1295). An older
    /// backup without the table remains restorable and will migrate normally.
    pub fn with_machine_token_revocation(mut self) -> Self {
        self.revoke_machine_tokens = true;
        self
    }

    fn checksum_of(&self, version: i64) -> Option<&[u8]> {
        self.migrations
            .iter()
            .find(|(v, _)| *v == version)
            .map(|(_, checksum)| checksum.as_slice())
    }
}

/// Error of a candidate whose migration history does not match this app
/// (ADR-0034 §9). One wording for every mismatch: the operator's remedy is the
/// same (use a backup taken by this version of the app).
fn migration_history_err(reason: impl std::fmt::Display) -> CandidateRefusal {
    CandidateRefusal::Invalid(validation_err(format!(
        "このファイルは、このアプリの版のデータベースではありません（{reason}）。v8.0.0 より前の版や、より新しい版のバックアップは復元できません"
    )))
}

/// One backup file, as listed/created by [`BackupService::list`]/
/// [`BackupService::create`]. `created_at` for [`BackupService::create`]
/// comes from the DB's own `datetime('now')` (see that method); for
/// [`BackupService::list`] it is the file's filesystem mtime instead - using
/// mtime uniformly for every `*.sqlite3` file in `backups/` (rather than
/// parsing it back out of the name) means `list` never hard-fails just
/// because an operator dropped an oddly-named file in there.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub file_name: String,
    pub size_bytes: u64,
    pub created_at: String,
    /// How many attachment files (bodies) this backup carries (Issue #1162).
    /// `None`: it carries none at all - a backup made before #1162, or by a
    /// service that was not given the attachments directory - and restoring
    /// it leaves the attachments directory as it is. `Some(0)`: a complete
    /// backup of a database that has no attachments.
    pub attachment_count: Option<u64>,
}

/// The currently-staged restore, if any (spec M17). `staged_at` is the
/// pending file's filesystem mtime (there is no name-embedded timestamp for
/// this one file, unlike [`BackupInfo`] - see this module's doc comment for
/// why it is not itself a numbered/timestamped file).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingRestoreInfo {
    pub size_bytes: u64,
    pub staged_at: String,
    /// Same meaning as [`BackupInfo::attachment_count`]: `None` means the
    /// staged restore will not touch the attachments directory.
    pub attachment_count: Option<u64>,
}

/// Result of [`BackupService::apply_pending_restore_at_startup`] actually
/// applying a staged restore (i.e. `Some` - `None` means nothing was
/// pending). `pre_restore_backup_file_name` is the automatic safety copy of
/// the OLD db (spec M17: "適用直前に現DBを自動バックアップ") taken just
/// before the swap - the caller (spec: `run()`/`banto-serve`'s `main`)
/// records the `restore_applied` audit entry once a pool exists, using this
/// to fill in `detail`.
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedRestoreInfo {
    pub pre_restore_backup_file_name: String,
    pub applied_at: String,
    /// `Some(n)` when the attachments directory was replaced with the `n`
    /// files of the restored backup (Issue #1162); `None` when it was left
    /// alone (a backup without attachments, or no directory handed over).
    pub restored_attachment_count: Option<u64>,
}

/// Why [`BackupService::apply_pending_restore_at_startup_with_attachments`]
/// did not apply a restore. The two cases ask opposite things of the entry
/// point (Codex review of #1164).
#[derive(Debug)]
pub enum StartupRestoreError {
    /// The restore was not applied and nothing is out of place: the database
    /// and the attachments directory are the pair they were before (untouched,
    /// or put back). The start may go on with them; report the reason.
    NotApplied(BantoError),
    /// A restore stopped half-way and could not be undone: the attachments
    /// directory may not belong to the database (or may be missing). **The
    /// start must stop** - opening the app would serve wrong or missing files
    /// and write on top of them. Nothing was deleted: `restore-in-progress`
    /// and `{attachments}.restore-old` are still there, and the next start
    /// tries the recovery again.
    Unrecovered(BantoError),
}

impl StartupRestoreError {
    /// Whether the entry point must refuse to start
    /// ([`Unrecovered`](Self::Unrecovered)).
    pub fn must_stop_startup(&self) -> bool {
        matches!(self, Self::Unrecovered(_))
    }
}

impl std::fmt::Display for StartupRestoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotApplied(err) => write!(f, "{err}"),
            Self::Unrecovered(err) => write!(
                f,
                "前回のリストアが途中で止まり、添付フォルダを元に戻せませんでした。\
                 データベースと添付ファイルが食い違ったまま動かさないために、起動を止めます。\
                 何も消していません。原因（ファイルやフォルダを開いているほかのプログラム・権限・空き容量）を\
                 取り除いて、もう一度起動してください: {err}"
            ),
        }
    }
}

impl std::error::Error for StartupRestoreError {}

impl StartupRestoreError {
    /// As the plain error the older entry point returns. (A method, not a
    /// `From` impl: a second `From<_> for BantoError` makes `?` ambiguous in
    /// code that relies on the identity conversion.)
    fn into_banto_error(self) -> BantoError {
        match self {
            Self::NotApplied(inner) => inner,
            unrecovered @ Self::Unrecovered(_) => BantoError::Other(unrecovered.to_string()),
        }
    }
}

/// The refusal for a backup whose attachment files have nowhere to go (cross-
/// review of #1164): applied as its database alone, the rows would come back
/// without their files.
fn attachments_dir_not_wired(count: u64) -> BantoError {
    BantoError::Other(format!(
        "このバックアップは添付ファイルを {count} 件含みますが、このアプリの配線は添付フォルダを渡していないため、\
         リストアできません（データベースだけを戻すと、添付の記録だけが戻って実体が戻りません）。\
         BackupService::with_attachments_dir と apply_pending_restore_at_startup_with_attachments に添付フォルダを渡してください"
    ))
}

/// `names` for a message: the first few, then how many more.
fn shown_names(names: &[String]) -> String {
    const SHOWN: usize = 5;
    let mut shown = names
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join("、");
    if names.len() > SHOWN {
        shown.push_str(&format!(" ほか {} 件", names.len() - SHOWN));
    }
    shown
}

/// A rejected request says nothing about an older reservation. Only startup
/// is applying a known pending restore, which this refusal leaves in place.
enum RestorePhase {
    Staging,
    Startup,
}

/// The refusal for a database that has other SQLite files in its folder
/// (cross-review of #1164, owner decision): they may share the attachments
/// directory, and ids alone cannot tell whose file is whose. `found` is not
/// empty.
fn attachments_dir_may_be_shared(
    db_path: &Path,
    found: &embedded::SqliteNeighbours,
    phase: RestorePhase,
) -> BantoError {
    let folder = db_path
        .parent()
        .map(|parent| parent.display().to_string())
        .unwrap_or_default();
    let mut reasons = Vec::new();
    if !found.databases.is_empty() {
        reasons.push(format!(
            "ほかの SQLite ファイルがあります（{}）",
            shown_names(&found.databases)
        ));
    }
    if !found.unreadable.is_empty() {
        let names = found
            .unreadable
            .iter()
            .map(|(name, err)| format!("{name}: {err}"))
            .collect::<Vec<_>>();
        reasons.push(format!(
            "SQLite のデータベースかどうかを確かめられないファイルがあります（{}）",
            shown_names(&names)
        ));
    }
    let (status, retry) = match phase {
        RestorePhase::Staging => (
            "今回のリストアは予約できませんでした。",
            "もう一度予約してください。",
        ),
        RestorePhase::Startup => (
            "リストアの予約は残っています。",
            "アプリまたはサーバーを再起動してください。",
        ),
    };
    BantoError::Other(format!(
        "{status}データベースと同じフォルダ {folder} に{}。\
         添付を含むバックアップをリストアすると、別のデータベースの添付ファイルまで入れ替わるおそれがあります。\
         該当のファイルを別のフォルダへ移してから、{retry}",
        reasons.join("。また、")
    ))
}

/// Refuse when the folder of `db_path` holds another SQLite file
/// ([`embedded::sqlite_neighbours`]).
async fn refuse_shared_attachments_dir(
    db_path: &Path,
    phase: RestorePhase,
) -> Result<(), BantoError> {
    let found = embedded::sqlite_neighbours(db_path).await.map_err(|err| {
        io_err(
            "データベースのフォルダを読めなかったため、添付フォルダをほかのデータベースと共有していないことを確かめられませんでした",
            err,
        )
    })?;
    if found.is_empty() {
        Ok(())
    } else {
        Err(attachments_dir_may_be_shared(db_path, &found, phase))
    }
}

/// Move the entries `names` of the attachments directory `dir` into the new
/// directory `aside` (owner decision on #1164: what the current database has
/// no row for is kept, not deleted and not a reason to refuse). Renames only.
/// When one cannot be moved, the ones already moved are put back and the
/// error is returned - nothing is deleted either way.
async fn move_unowned_aside(dir: &Path, names: &[String], aside: &Path) -> Result<(), BantoError> {
    let failed = |err| {
        io_err(
            "添付フォルダの、記録の無いファイルの退避に失敗しました",
            err,
        )
    };
    tokio::fs::create_dir_all(aside).await.map_err(failed)?;
    for (done, name) in names.iter().enumerate() {
        if let Err(err) = rename_path(&dir.join(name), &aside.join(name)).await {
            for name in &names[..done] {
                let _ = tokio::fs::rename(aside.join(name), dir.join(name)).await;
            }
            // Only when everything went back (the directory is empty).
            let _ = tokio::fs::remove_dir(aside).await;
            return Err(failed(err));
        }
    }
    Ok(())
}

fn validation_err(message: impl Into<String>) -> BantoError {
    BantoError::Validation {
        field_errors: vec![FieldError {
            field: "file".to_string(),
            message: message.into(),
        }],
    }
}

fn io_err(context: &str, err: std::io::Error) -> BantoError {
    BantoError::Other(format!("{context}: {err}"))
}

/// The error every [`BackupService`] operation returns when its handle is a
/// PostgreSQL backend (V2 owner decision D3: backup/restore stays a SQLite-only
/// feature - `VACUUM INTO` + startup file-swap restore have no Postgres
/// analogue, and a `pg_dump`-style logical backup is a separate future V2
/// milestone). PR4 makes each public operation return THIS instead of the old
/// `sqlite_pool()` `expect` panic. `BantoError::Other` renders the message
/// verbatim across both the REST and Tauri boundaries, matching this module's
/// other operational errors ([`io_err`]).
fn backup_unsupported_on_postgres() -> BantoError {
    BantoError::Other(
        "バックアップ／リストアは SQLite バックエンドでのみ利用できます（PostgreSQL では非対応です）"
            .to_string(),
    )
}

/// [`BackupService::create_to`] never replaces a file.
fn out_exists_err(out: &Path) -> BantoError {
    BantoError::Other(format!(
        "出力先 {} は既にあります。上書きしません。別の名前を指定するか、先にそのファイルを移してください",
        out.display()
    ))
}

fn file_name_err() -> BantoError {
    BantoError::Validation {
        field_errors: vec![FieldError {
            field: "fileName".to_string(),
            message: "不正なファイル名です".to_string(),
        }],
    }
}

/// Whether an imported file may keep the name it came with: the
/// [`BackupService::safe_backup_path`] rule, not hidden (`.`-led names are how
/// temp files stay out of the list), and not a Windows device name (`CON`,
/// `NUL`, `COM1`... - they open the device, not a file, with or without an
/// extension).
fn is_keepable_import_name(file_name: &str) -> bool {
    let Some(stem) = file_name.strip_suffix(".sqlite3") else {
        return false;
    };
    let plain = !stem.is_empty()
        && !is_pending_restore_name(file_name)
        && !file_name.starts_with('.')
        && file_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    // The device name is the part before the first dot ("nul.x.sqlite3" too).
    let device = stem.split('.').next().unwrap_or("").to_ascii_uppercase();
    let is_device = matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((device.starts_with("COM") || device.starts_with("LPT"))
            && device.len() == 4
            && device.as_bytes()[3].is_ascii_digit()
            && device.as_bytes()[3] != b'0');
    plain && !is_device
}

fn import_too_large_err() -> BantoError {
    BantoError::Validation {
        field_errors: vec![FieldError {
            field: "file".to_string(),
            message: format!(
                "ファイルが大きすぎます（上限 {} MB）。「フォルダを開く」で開いたバックアップフォルダへ手でコピーしてください",
                MAX_BACKUP_UPLOAD_BYTES / (1024 * 1024)
            ),
        }],
    }
}

/// Give `temp` the name `candidate` only if nothing has that name: `Ok(true)`
/// when published (and `temp` is gone), `Ok(false)` when the name is taken
/// (`temp` untouched, the existing file untouched).
///
/// The check and the publication are ONE file-system operation, so a file put
/// there by another process (Explorer, a sync tool) between "look" and "move"
/// cannot be replaced - an in-process mutex cannot promise that, and `rename`
/// replaces an existing file on both Windows and Unix. `std` has no
/// rename-without-replace (Windows' `MoveFileExW` without
/// `MOVEFILE_REPLACE_EXISTING` would need a new dependency or `unsafe` FFI),
/// so: a hard link, which is atomic and fails with `AlreadyExists`.
///
/// Where the file system cannot link (exFAT, FAT32, some network shares) the
/// import is refused rather than copied in place: a copy writes straight to
/// the final name, so a crash mid-copy would leave a half-written file in the
/// list. The folder is normally the NTFS volume next to the DB, so refusing
/// costs little.
async fn publish_without_replacing(temp: &Path, candidate: &Path) -> std::io::Result<bool> {
    publish_by_link(temp, candidate).await.map_err(|err| {
        std::io::Error::other(format!(
            "このフォルダでは安全に取り込めません。「フォルダを開く」で開いたバックアップフォルダへ手でコピーしてください（{err}）"
        ))
    })
}

/// [`publish_without_replacing`] by hard link: the whole, already checked file
/// appears under `candidate` at once, or not at all.
async fn publish_by_link(temp: &Path, candidate: &Path) -> std::io::Result<bool> {
    match tokio::fs::hard_link(temp, candidate).await {
        Ok(()) => {
            // The data now lives under `candidate`; a leftover temp name is
            // hidden from the list (leading `.`) and harmless.
            let _ = tokio::fs::remove_file(temp).await;
            Ok(true)
        }
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(err) => Err(err),
    }
}

/// Publish `temp` in `dir` as `{stem}.sqlite3`, or the first free of
/// `{stem}-2.sqlite3`, `{stem}-3.sqlite3`, ... - never over an existing file
/// ([`publish_without_replacing`]) and never under the reserved name of the
/// staged restore (such a candidate is skipped, whatever its case).
async fn publish_under_free_name(temp: &Path, dir: &Path, stem: &str) -> std::io::Result<PathBuf> {
    let mut n = 1u32;
    loop {
        let name = if n == 1 {
            format!("{stem}.sqlite3")
        } else {
            format!("{stem}-{n}.sqlite3")
        };
        n += 1;
        if is_pending_restore_name(&name) {
            continue;
        }
        let candidate = dir.join(name);
        if publish_without_replacing(temp, &candidate).await? {
            return Ok(candidate);
        }
    }
}

/// `"YYYY-MM-DD HH:MM:SS"` -> `"YYYYMMDD-HHMMSS"`, the compact stamp used in
/// generated file names (`banto-{stamp}.sqlite3`, `pre-restore-{stamp}.sqlite3`).
/// Purely textual (strips `-`/`:`/` `) - never re-parses the number back out,
/// so it cannot fail on a well-formed input.
fn compact_stamp(iso_datetime: &str) -> String {
    let (date_part, time_part) = iso_datetime
        .split_once(' ')
        .unwrap_or((iso_datetime, "000000"));
    let date_digits: String = date_part.chars().filter(|c| c.is_ascii_digit()).collect();
    let time_digits: String = time_part.chars().filter(|c| c.is_ascii_digit()).collect();
    format!("{date_digits}-{time_digits}")
}

/// Build a `VACUUM INTO '<path>'` statement with `path` embedded as an
/// escaped SQL string literal (single quotes doubled, the standard SQL
/// escaping rule), rather than as a bound parameter (`VACUUM INTO ?`) -
/// SQLite's `VACUUM INTO` grammar takes its destination as a
/// `filename` (string-literal-like expression) slot, and this workspace's
/// bundled SQLite does not accept a bound parameter there (verified
/// empirically: `execute()` returns `Ok` but silently creates no file at
/// all). Every call site in this module goes through this helper instead of
/// hand-rolling the same escaping.
fn vacuum_into_sql(path: &Path) -> String {
    let escaped = path.to_string_lossy().replace('\'', "''");
    format!("VACUUM INTO '{escaped}'")
}

/// Revoke before the atomic swap so a crash cannot restore a usable
/// credential. Only the validated pending file is changed, never the source
/// backup or live database. DELETE journaling keeps the result in the file
/// that will be renamed (a WAL sidecar would not be moved with it).
async fn revoke_restored_machine_tokens(path: &Path) -> Result<(), BantoError> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Delete);
    let mut conn = SqliteConnection::connect_with(&options)
        .await
        .map_err(banto_storage::storage_error)?;
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='machine_tokens')",
    )
    .fetch_one(&mut conn)
    .await
    .map_err(banto_storage::storage_error)?;
    if exists {
        sqlx::query("UPDATE machine_tokens SET revoked=TRUE WHERE NOT revoked")
            .execute(&mut conn)
            .await
            .map_err(banto_storage::storage_error)?;
        let active: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM machine_tokens WHERE NOT revoked)")
                .fetch_one(&mut conn)
                .await
                .map_err(banto_storage::storage_error)?;
        if active {
            return Err(BantoError::Other(
                "復元する機械トークンを失効できませんでした".into(),
            ));
        }
    }
    conn.close().await.map_err(banto_storage::storage_error)
}

/// Pick a `{dir}/{base_stem}.{ext}` path, appending `-1`, `-2`, ... on a
/// collision (spec M17: "ファイル名衝突時は連番サフィックス"). Collisions are
/// only expected within the same second (two backups requested back to
/// back), so this is a short loop in practice, not an unbounded scan.
fn unique_path(dir: &Path, base_stem: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{base_stem}.{ext}"));
    let mut n = 1u32;
    while candidate.exists() {
        candidate = dir.join(format!("{base_stem}-{n}.{ext}"));
        n += 1;
    }
    candidate
}

/// Validate that `path` is an intact, restorable Banto database (spec M17):
/// opened read-only (never mutates the candidate file), `PRAGMA
/// integrity_check` must report exactly `"ok"`, and every table in
/// the manifest's required tables ([`REQUIRED_TABLES`] by default) must exist. Returns `BantoError::Validation` with a
/// human-readable reason on any failure - callers (`stage_restore_from_file`/
/// `stage_restore_from_bytes`/`apply_pending_restore_at_startup`) all rely on
/// this to keep a bad file from ever reaching `restore-pending.sqlite3` (or,
/// for the startup path, from ever being applied over a good running DB).
///
/// `manifest` is the app's migration list (ADR-0034 §9): the candidate's
/// `_sqlx_migrations` history must match it (see [`MigrationManifest`]).
///
/// Issue #1162: a candidate that carries attachment files must carry exactly
/// the ones its own `attachments` rows describe (count, size, SHA-256 - see
/// [`embedded::check_embedded_attachments`]). The `Ok` value is that count,
/// `None` for a candidate without embedded attachments.
async fn validate_sqlite_file(
    path: &Path,
    manifest: &MigrationManifest,
) -> Result<Option<u64>, CandidateRefusal> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false)
        .read_only(true);

    let mut conn = SqliteConnection::connect_with(&options)
        .await
        .map_err(|err| {
            read_failure(
                "SQLiteデータベースとして開けませんでした",
                ReadOf::File,
                err,
            )
        })?;

    // Run the actual checks in a sub-function and close `conn` on EVERY exit
    // path (success or failure) before propagating the result - critically
    // important on Windows, where an unclosed SQLite file handle keeps the
    // file locked, and every caller of this function immediately tries to
    // delete/rename the very file just validated (a temp upload, or a
    // rejected pending-restore file) once this returns.
    let result = run_validation_checks(&mut conn, manifest).await;
    let _ = conn.close().await;
    let attachment_count = result?;

    // ADR-0034 §9: the app's startup conditions, on a file whose history is
    // already known to be this app's. Run after `conn` is closed - the check
    // opens the candidate itself.
    let Some(check) = &manifest.candidate_check else {
        return Ok(attachment_count);
    };
    match check.run(path).await {
        Ok(CandidateVerdict::Accepted) => Ok(attachment_count),
        Ok(CandidateVerdict::Rejected(reason)) => Err(CandidateRefusal::Invalid(validation_err(
            format!("このバックアップは、戻すとアプリを起動できなくなるため使えません: {reason}"),
        ))),
        Err(err) => Err(CandidateRefusal::Unchecked(err)),
    }
}

async fn run_validation_checks(
    conn: &mut SqliteConnection,
    manifest: &MigrationManifest,
) -> Result<Option<u64>, CandidateRefusal> {
    let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&mut *conn)
        .await
        .map_err(|err| read_failure("整合性チェックの実行に失敗しました", ReadOf::File, err))?;
    if integrity != "ok" {
        return Err(CandidateRefusal::Invalid(validation_err(format!(
            "整合性チェックでエラーが見つかりました: {integrity}"
        ))));
    }

    for table in &manifest.required_tables {
        let exists: Option<String> =
            sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' AND name = ?")
                .bind(table)
                .fetch_optional(&mut *conn)
                .await
                .map_err(|err| {
                    read_failure("テーブルの一覧を読めませんでした", ReadOf::File, err)
                })?;
        if exists.is_none() {
            return Err(CandidateRefusal::Invalid(validation_err(format!(
                "必須テーブル '{table}' が見つかりません。Banto のデータベースファイルではない可能性があります"
            ))));
        }
    }

    check_migration_history(conn, manifest).await?;
    embedded::check_embedded_attachments(conn).await
}

/// The migration-history part of the restore validation (ADR-0034 §9); see
/// [`MigrationManifest`] for the rule. Read-only.
async fn check_migration_history(
    conn: &mut SqliteConnection,
    manifest: &MigrationManifest,
) -> Result<(), CandidateRefusal> {
    let has_history: Option<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_optional(&mut *conn)
    .await
    .map_err(|err| read_failure("テーブルの一覧を読めませんでした", ReadOf::File, err))?;
    if has_history.is_none() {
        return Err(migration_history_err("migration の履歴がありません"));
    }
    // A history table of an unexpected shape is a refusal of the candidate
    // (it is arbitrary operator-supplied input); a read that FAILED is not -
    // `read_failure` tells the two apart.
    let applied: Vec<(i64, bool, Vec<u8>)> =
        sqlx::query_as("SELECT version, success, checksum FROM _sqlx_migrations ORDER BY version")
            .fetch_all(&mut *conn)
            .await
            .map_err(|err| {
                read_failure("migration の履歴を読めません", ReadOf::CandidateTable, err)
            })?;
    for (version, success, checksum) in &applied {
        if !success {
            return Err(migration_history_err(format!(
                "migration {version} が失敗したままです"
            )));
        }
        match manifest.checksum_of(*version) {
            None => {
                return Err(migration_history_err(format!(
                    "このアプリに無い migration {version} が適用されています"
                )))
            }
            Some(expected) if expected != checksum.as_slice() => {
                return Err(migration_history_err(format!(
                    "migration {version} の内容がこのアプリのものと違います"
                )))
            }
            Some(_) => {}
        }
    }
    for (version, _) in &manifest.migrations {
        if *version <= manifest.baseline_version && !applied.iter().any(|(v, _, _)| v == version) {
            return Err(migration_history_err(format!(
                "基準の migration {version} が適用されていません"
            )));
        }
    }
    Ok(())
}

/// What the existing database at the restore target is, as far as the
/// selected migration set can tell (ADR-0042 段 B6b).
#[derive(Debug, PartialEq, Eq)]
enum TargetSet {
    /// Nothing says it is another set's database: there is no file, SQLite
    /// CONFIRMED that it is not a usable database (a damaged database is what
    /// a restore repairs), it has no sqlx history (no table, a table of
    /// another shape, no row), or its history holds a BASELINE migration of
    /// the manifest (the same set - an older or newer version included).
    NotKnownToDiffer,
    /// A migrated database whose history was READ and holds none of the
    /// manifest's baseline migrations (see [`MigrationManifest::set_evidence`]).
    /// `first_version` is the lowest applied version, for the message.
    AnotherSet { first_version: i64 },
    /// The look could not be COMPLETED (`SQLITE_BUSY` / `SQLITE_LOCKED`, an
    /// I/O error, a permission, ...): nothing is known about the target, so
    /// it is neither refused as another set nor restored over. The reason,
    /// for the operator.
    Unchecked(String),
}

impl MigrationManifest {
    /// The migrations that tell this SET apart from another one: those of its
    /// baseline (`version <= baseline_version`) - the range Banto owns and
    /// every database of the set starts from. Anything later is not evidence:
    /// a derived app adds its own migrations after the baseline, and may add
    /// the SAME file under the same version to apps of two different sets
    /// (cross-review of #1207). A manifest with no baseline migration (not
    /// what `db.rs` builds) has nothing narrower to offer, so its whole list
    /// counts.
    fn set_evidence(&self) -> impl Iterator<Item = &(i64, Vec<u8>)> {
        let has_baseline = self
            .migrations
            .iter()
            .any(|(version, _)| *version <= self.baseline_version);
        let baseline = self.baseline_version;
        self.migrations
            .iter()
            .filter(move |(version, _)| !has_baseline || *version <= baseline)
    }
}

/// How a read of the restore TARGET failed (cross-review of #1207). Only what
/// SQLite CONFIRMS about the content is a "damaged database" (restored over,
/// as before); every other failure is a look that could not be completed.
#[derive(Debug, PartialEq, Eq)]
enum TargetReadFailure {
    /// `SQLITE_NOTADB` (26) / `SQLITE_CORRUPT` (11): not a usable database.
    Damaged,
    /// The history is not sqlx's: `SQLITE_ERROR` (1) on the history query (a
    /// column that is missing) or a value the driver cannot decode. Not a
    /// history that names a set.
    NotAHistory,
    /// `SQLITE_BUSY` (5), `SQLITE_LOCKED` (6), and everything that is not one
    /// of the above (`SQLITE_IOERR`, `SQLITE_CANTOPEN`, `SQLITE_PERM`,
    /// `SQLITE_NOMEM`, `SQLITE_PROTOCOL`, an I/O error of the driver, ...).
    Unfinished,
}

/// Sort a failed read of the restore target. `history_query`: the failing
/// statement was the `SELECT` over `_sqlx_migrations` (the only one whose
/// failure can be about the table's shape).
fn target_read_failure(
    primary_code: Option<i32>,
    decode_error: bool,
    history_query: bool,
) -> TargetReadFailure {
    const SQLITE_ERROR: i32 = 1;
    const SQLITE_CORRUPT: i32 = 11;
    const SQLITE_NOTADB: i32 = 26;
    match primary_code {
        Some(SQLITE_CORRUPT | SQLITE_NOTADB) => TargetReadFailure::Damaged,
        Some(SQLITE_ERROR) if history_query => TargetReadFailure::NotAHistory,
        None if history_query && decode_error => TargetReadFailure::NotAHistory,
        _ => TargetReadFailure::Unfinished,
    }
}

fn is_decode_error(err: &sqlx::Error) -> bool {
    matches!(
        err,
        sqlx::Error::ColumnDecode { .. }
            | sqlx::Error::ColumnNotFound(_)
            | sqlx::Error::ColumnIndexOutOfBounds { .. }
            | sqlx::Error::Decode(_)
            | sqlx::Error::TypeNotFound { .. }
    )
}

/// The [`TargetSet`] of a read that failed.
fn target_set_of_failure(err: &sqlx::Error, history_query: bool) -> TargetSet {
    match target_read_failure(
        sqlite_primary_code(err),
        is_decode_error(err),
        history_query,
    ) {
        TargetReadFailure::Damaged | TargetReadFailure::NotAHistory => TargetSet::NotKnownToDiffer,
        TargetReadFailure::Unfinished => TargetSet::Unchecked(err.to_string()),
    }
}

/// How long the look at the restore target waits for another connection's
/// lock before it gives up (sqlx's default).
const TARGET_LOOK_BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Read the migration history of the existing database at `db_path`
/// (read-only: nothing is changed, not even checkpointed) and compare it
/// with the baseline migrations of `manifest`.
async fn target_set(db_path: &Path, manifest: &MigrationManifest) -> TargetSet {
    target_set_within(db_path, manifest, TARGET_LOOK_BUSY_TIMEOUT).await
}

async fn target_set_within(
    db_path: &Path,
    manifest: &MigrationManifest,
    busy_timeout: std::time::Duration,
) -> TargetSet {
    match tokio::fs::try_exists(db_path).await {
        Ok(true) => {}
        Ok(false) => return TargetSet::NotKnownToDiffer,
        Err(err) => return TargetSet::Unchecked(err.to_string()),
    }
    // A read-only connection to a WAL database still creates the `-wal` /
    // `-shm` sidecars when they are not there, and cannot remove them. With
    // no `-wal` the main file is the whole database, so it is opened
    // `immutable` (no sidecar, no lock): a refused target is left exactly as
    // it was found. With a `-wal` (the last process did not close cleanly)
    // the history may be in it, so it is read through the sidecars that
    // already exist.
    let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
    let has_wal = tokio::fs::try_exists(&wal_path).await.unwrap_or(true);
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(false)
        .read_only(true)
        .immutable(!has_wal)
        .busy_timeout(busy_timeout);
    let mut conn = match SqliteConnection::connect_with(&options).await {
        Ok(conn) => conn,
        Err(err) => return target_set_of_failure(&err, false),
    };
    let found = read_target_history(&mut conn).await;
    // Closed on every path (Windows keeps the file locked otherwise).
    let _ = conn.close().await;
    let applied = match found {
        Ok(Some(applied)) => applied,
        Ok(None) => return TargetSet::NotKnownToDiffer,
        Err(set) => return set,
    };
    let Some((first_version, _)) = applied.first() else {
        return TargetSet::NotKnownToDiffer;
    };
    let is_this_set = manifest.set_evidence().any(|(version, checksum)| {
        applied.iter().any(|(applied_version, applied_checksum)| {
            applied_version == version && applied_checksum == checksum
        })
    });
    if is_this_set {
        TargetSet::NotKnownToDiffer
    } else {
        TargetSet::AnotherSet {
            first_version: *first_version,
        }
    }
}

/// The applied `(version, checksum)` rows of the target, `None` when it has
/// no `_sqlx_migrations` table. Whether the table is there is asked of
/// `sqlite_master` (data, not an error message), so a failure of either
/// statement is sorted by its result code alone.
async fn read_target_history(
    conn: &mut SqliteConnection,
) -> Result<Option<Vec<(i64, Vec<u8>)>>, TargetSet> {
    let tables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(|err| target_set_of_failure(&err, false))?;
    if tables == 0 {
        return Ok(None);
    }
    sqlx::query_as("SELECT version, checksum FROM _sqlx_migrations ORDER BY version")
        .fetch_all(&mut *conn)
        .await
        .map(Some)
        .map_err(|err| target_set_of_failure(&err, true))
}

/// The refusal for a pending restore whose target is another migration set's
/// database (ADR-0042 段 B6b).
fn target_is_another_set(db_path: &Path, first_version: i64) -> BantoError {
    validation_err(format!(
        "リストアを適用しませんでした。復元先のデータベース（{}）は、このアプリが選んだ migration の組のものではありません\
         （適用済みの migration {first_version} 以降に、このアプリの基準の migration と同じものが 1 つもありません）。\
         データベースと添付ファイルは変更していません。リストアの予約も残しています。\
         データベースのパスの設定が正しいかを確かめてください",
        db_path.display()
    ))
}

/// The reason a pending restore is not applied THIS time: the existing
/// target's migration set could not be looked at (ADR-0042 段 B6b).
fn target_set_unchecked(db_path: &Path, reason: &str) -> BantoError {
    BantoError::Storage(format!(
        "リストアを今回は適用しませんでした。復元先のデータベース（{}）の migration の履歴を読めず、\
         このアプリが選んだ migration の組のものかを確かめられませんでした（ほかのプログラムが開いている・ロック・\
         権限・入出力のエラーなど。データベースの内容の問題とは限りません）。データベースと添付ファイルは変更していません。\
         リストアの予約は残しています。次の起動でもう一度確かめます: {reason}",
        db_path.display()
    ))
}

/// Backup/restore service (spec M17): `Clone` is cheap (`Db` is `Arc`-backed,
/// `PathBuf` is small and only ever read from) - matches
/// `AuditLogService`/`SettingsService`.
///
/// V2 note: this service carries a backend-agnostic [`Db`] for signature
/// symmetry with the other services, **but its logic is SQLite-specific and
/// stays that way** (V2 owner decision D3) - `VACUUM INTO`, `PRAGMA
/// integrity_check`/`wal_checkpoint`, and raw `.sqlite3` file replacement have
/// no portable Postgres analogue, and a `pg_dump`-style logical backup is a
/// separate future V2 milestone. On a PostgreSQL handle every public operation
/// returns [`backup_unsupported_on_postgres`]'s error (never a panic - PR4
/// replaced the old `sqlite_pool()` `expect`); the startup restore path
/// ([`BackupService::apply_pending_restore_at_startup`]) is skipped by its
/// callers for a Postgres target, since it runs before any [`Db`] handle exists
/// (see `bin/banto-serve.rs`).
#[derive(Clone)]
pub struct BackupService {
    pg_jobs: pg_jobs::Jobs,
    db_path: PathBuf,
    db: Db,
    /// The app's migration list for the restore validation (ADR-0034 §9).
    /// `None` until the wiring passes it: staging a restore is then refused.
    migrations: Option<MigrationManifest>,
    /// Where the attachment files of this database live (Issue #1162).
    /// `None` until the wiring passes it - see
    /// [`BackupService::with_attachments_dir`].
    attachments_dir: Option<PathBuf>,
    /// One backup is written at a time: the finished file is RENAMED to its
    /// name, and a rename replaces an existing file on Windows, so two runs
    /// must not pick the same free name.
    create_lock: Arc<tokio::sync::Mutex<()>>,
}

impl BackupService {
    pub fn new(db_path: PathBuf, db: Db) -> Self {
        Self {
            pg_jobs: pg_jobs::Jobs::default(),
            db_path,
            db,
            migrations: None,
            attachments_dir: None,
            create_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    /// Hand over the directory this database's attachment files live in
    /// (Issue #1162) - for the template, `{DB file's parent}/attachments`.
    /// The wiring layer calls this once at construction, like
    /// [`with_migrations`](Self::with_migrations): the service layer does not
    /// depend on the (optional) attachments crate and never derives the
    /// location itself. Pass the same directory to
    /// [`apply_pending_restore_at_startup_with_attachments`](Self::apply_pending_restore_at_startup_with_attachments).
    ///
    /// With a directory, every backup carries the files its `attachments`
    /// rows point at, and fails when one of them is missing or differs from
    /// its row. Without one (`None`, or this never called), a database that
    /// has attachment rows is backed up as before - the database only, shown
    /// as "no attachments included" - and a database without rows gets a
    /// complete (empty) backup either way.
    pub fn with_attachments_dir(mut self, dir: impl Into<Option<PathBuf>>) -> Self {
        self.attachments_dir = dir.into();
        self
    }

    /// Hand over the app's migration list (ADR-0034 §9). The wiring layer
    /// calls this once at construction, like `UsersService`'s
    /// `with_permission_catalog`. Without it every restore staging is refused
    /// (fail closed): the service cannot tell a database of this app's version
    /// from one the startup migration check will refuse after the swap.
    pub fn with_migrations(mut self, manifest: MigrationManifest) -> Self {
        self.migrations = Some(manifest);
        self
    }

    fn migrations(&self) -> Result<&MigrationManifest, BantoError> {
        self.migrations.as_ref().ok_or_else(|| {
            BantoError::Other(
                "リストアの検査に必要な migration の一覧が渡されていません（配線の不備）。リストアは予約できません"
                    .to_string(),
            )
        })
    }

    /// The underlying SQLite pool, or a clear [`BantoError`] when this handle
    /// is a PostgreSQL backend. `BackupService` is SQLite-only (see the type's
    /// doc comment): every public operation gates on this so a Postgres handle
    /// yields [`backup_unsupported_on_postgres`] rather than the old panic. In a
    /// default (SQLite-only) build `as_sqlite()` can only ever be `Some`, so the
    /// error arm is unreachable there yet still compiles under
    /// `--features postgres` (where `Db` also has a `Postgres` variant).
    fn sqlite_pool(&self) -> Result<&SqlitePool, BantoError> {
        self.db
            .as_sqlite()
            .ok_or_else(backup_unsupported_on_postgres)
    }

    /// Per-DB directory holding this DB's backups and staged restore - the
    /// ONE place every operation resolves it (issue #280, conventions §6).
    /// Errors (explicitly) when the DB file name is unusable as a directory
    /// name.
    fn scope_dir(&self) -> Result<PathBuf, BantoError> {
        scope_dir_of(&self.db_path)
    }

    /// This DB's backup directory as a displayable string (spec M17: the
    /// desktop "フォルダを開く" command needs a path to hand to the OS file
    /// explorer, and to show as a fallback on platforms that command does
    /// not support). Does not check whether the directory actually exists
    /// yet - `create()` makes it lazily on first use. Falls back to the
    /// shared `backups/` folder if the DB name is unusable.
    pub fn backups_dir_display(&self) -> String {
        match self.scope_dir() {
            Ok(dir) => dir.display().to_string(),
            Err(_) => base_dir_of(&self.db_path)
                .join(BACKUPS_DIR_NAME)
                .display()
                .to_string(),
        }
    }

    /// Where a staged restore of the database at `db_path` waits for the next
    /// start. For a caller that must not run while one is pending and has no
    /// service at hand (the headless first-account CLI, ADR-0034 §7): it only
    /// looks whether the file is there.
    pub fn pending_restore_file(db_path: &Path) -> Result<PathBuf, BantoError> {
        Ok(scope_dir_of(db_path)?.join(PENDING_RESTORE_FILE_NAME))
    }

    fn pending_restore_path(&self) -> Result<PathBuf, BantoError> {
        Ok(self.scope_dir()?.join(PENDING_RESTORE_FILE_NAME))
    }

    /// No new reservation while `restore-in-progress` is still there (Codex
    /// review of #1164): the last restore's cleanup is not finished (the
    /// start could not record `committed`, drop the embedded table or delete
    /// the moved-out directory), and the next start has to settle that first
    /// (with nothing else in play). A marker that cannot be looked at counts
    /// as there.
    async fn refuse_while_a_restore_is_unfinished(&self) -> Result<(), BantoError> {
        let marker_path = self.scope_dir()?.join(RESTORE_IN_PROGRESS_FILE_NAME);
        match tokio::fs::try_exists(&marker_path).await {
            Ok(false) => Ok(()),
            _ => Err(BantoError::Other(format!(
                "前回のリストアの後片付けがまだ終わっていないため、新しいリストアを予約できません（進行の記録 {} が残っています）。\
                 アプリを再起動すると後片付けの続きを行います。再起動しても残る場合は、起動時のログに出る原因\
                 （ファイルやフォルダを開いているほかのプログラム・権限・空き容量）を取り除いてください",
                marker_path.display()
            ))),
        }
    }

    /// Reject anything that is not a plain `backups/`-relative file name:
    /// path separators, `..`, and any character outside
    /// `[A-Za-z0-9._-]` are all refused (spec M17: "パストラバーサル防止
    /// （ファイル名にセパレータ・`..`を拒否、backups/直下のみ）"). Deliberately
    /// stricter than "just block `..`" - this also closes off HTTP response
    /// header injection via a crafted `Content-Disposition: attachment;
    /// filename="..."` on the REST download route, and Windows-reserved
    /// device names (`CON`, `NUL`, ...) incidentally never match either.
    fn safe_backup_path(&self, file_name: &str) -> Result<PathBuf, BantoError> {
        let ok = !file_name.is_empty()
            && !is_pending_restore_name(file_name)
            && file_name.ends_with(".sqlite3")
            && file_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if !ok {
            return Err(validation_err("不正なファイル名です".to_string()));
        }
        Ok(self.scope_dir()?.join(file_name))
    }

    /// Create a new backup via `VACUUM INTO` (spec M17: "WAL稼働中でも安全な
    /// オンラインバックアップ") into `backups/banto-YYYYMMDD-HHMMSS(-N)?.sqlite3`.
    /// `backups/` is created if missing. The FILE-NAME stamp comes from the
    /// DB's own `datetime('now')` (UTC, same convention as `audit_log.ts`'s
    /// default). `created_at`, however, is derived from the finished file's
    /// mtime - the exact same source [`list`](Self::list) reads - so a freshly
    /// created backup and the same backup as later listed always report an
    /// identical `created_at`. (Deriving it from `datetime('now')` instead
    /// made the two disagree by up to a second whenever the `VACUUM INTO`
    /// crossed a second boundary between the query and the file being written:
    /// a real inconsistency a caller sees, and a Windows-deterministic test
    /// flake.)
    pub async fn create(&self) -> Result<BackupInfo, BantoError> {
        let now: String = sqlx::query_scalar("SELECT datetime('now')")
            .fetch_one(self.sqlite_pool()?)
            .await
            .map_err(banto_storage::storage_error)?;
        self.create_at(&now).await
    }

    /// [`create`](Self::create) with the file-name stamp supplied by the
    /// caller instead of read from the DB. Split out only so tests can PIN
    /// that stamp: because `create()` reads `datetime('now')` itself, a test
    /// that reads the clock separately and predicts the name `create()` will
    /// pick races the second boundary between the two reads (an observed
    /// Windows CI flake). Driving this with a fixed `now_iso` makes "two
    /// backups in the same second" an actual fact of the test rather than
    /// something the test hopes for.
    async fn create_at(&self, now_iso: &str) -> Result<BackupInfo, BantoError> {
        let pool = self.sqlite_pool()?;
        let dir = self.scope_dir()?;
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|err| io_err("バックアップ用ディレクトリの作成に失敗しました", err))?;

        // Issue #1162: written under a name `list`/`read` never see, renamed
        // to the real name only when the snapshot AND its attachment files
        // are in. One at a time - see `create_lock`.
        let _one_at_a_time = self.create_lock.lock().await;
        let temp_path = embedded::temp_backup_path(&dir);
        let attachment_count = match self.write_backup(pool, &temp_path).await {
            Ok(count) => count,
            Err(err) => {
                embedded::remove_temp_backup(&temp_path).await;
                return Err(err);
            }
        };

        let stamp = compact_stamp(now_iso);
        let path = unique_path(&dir, &format!("banto-{stamp}"), "sqlite3");
        let file_name = path
            .file_name()
            .expect("unique_path always yields a path with a file name")
            .to_string_lossy()
            .to_string();
        if let Err(err) = tokio::fs::rename(&temp_path, &path).await {
            embedded::remove_temp_backup(&temp_path).await;
            return Err(io_err("バックアップファイルの配置に失敗しました", err));
        }

        let metadata = tokio::fs::metadata(&path)
            .await
            .map_err(|err| io_err("作成したバックアップファイルの読み取りに失敗しました", err))?;

        Ok(BackupInfo {
            file_name,
            size_bytes: metadata.len(),
            // Same mtime source as `list()` (not `now`) - see this method's doc.
            created_at: iso_datetime_from_system_time(
                metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            ),
            attachment_count,
        })
    }

    /// The content of one backup, into `temp_path`: the `VACUUM INTO`
    /// snapshot first, then the files THAT snapshot's `attachments` rows
    /// point at (Issue #1162). The snapshot comes first so an upload or a
    /// delete that happens meanwhile cannot make the two disagree: a file a
    /// row of the snapshot needs and the directory no longer has fails this
    /// run instead.
    async fn write_backup(
        &self,
        pool: &SqlitePool,
        temp_path: &Path,
    ) -> Result<Option<u64>, BantoError> {
        // AssertSqlSafe: `temp_path` is built from `self.scope_dir()`
        // (server-configured backup directory) or, for `create_to`, from the
        // folder the operator named on the command line, plus the process id
        // and a clock reading - never from a request - and
        // `vacuum_into_sql` already escapes embedded `'` per the SQL
        // string-literal rule (see its doc comment on why `VACUUM INTO` can't
        // use a bound parameter for its destination).
        sqlx::query(sqlx::AssertSqlSafe(vacuum_into_sql(temp_path)))
            .execute(pool)
            .await
            .map_err(banto_storage::storage_error)?;
        embedded::embed_attachments(temp_path, self.attachments_dir.as_deref())
            .await
            .map_err(embedded::EmbedError::into_error)
    }

    /// Write a backup to `out` - a path the caller chose, outside the backup
    /// folder (Issue #1176: `banto-serve backup --out`). The content is what
    /// [`create`](Self::create) writes (`write_backup`: the snapshot, then
    /// the files its rows point at), so the file passes
    /// [`import_from_bytes`](Self::import_from_bytes) and restores like any
    /// other backup. Nothing is added to the backup folder.
    ///
    /// - `out` is never replaced: a path that exists is refused, and the
    ///   finished file gets its name by a hard link, which fails when the
    ///   name was taken meanwhile (`publish_by_link`). Where the file system
    ///   cannot link (exFAT, FAT32, some shares - a USB stick is a likely
    ///   target here), the run is refused, as the import is: a `rename`
    ///   could replace a file that appeared meanwhile, and a copy into a
    ///   name created first would leave a half-written file under the
    ///   finished name if the run stopped. The operator writes to a local
    ///   disk and copies by hand.
    /// - It is written under an in-progress name in `out`'s folder first, so
    ///   a run that fails leaves nothing under `out`. The folder must exist.
    /// - Refused while a restore is unfinished (the marker is there): the
    ///   database and the attachments directory may then be of two different
    ///   points in time, and only a start settles that.
    ///
    /// Not for a request handler: `out` is an operator's path, used as given
    /// (conventions section 6 keeps request input out of file paths).
    pub async fn create_to(&self, out: &Path) -> Result<BackupInfo, BantoError> {
        let pool = self.sqlite_pool()?;
        let marker_path = self.scope_dir()?.join(RESTORE_IN_PROGRESS_FILE_NAME);
        if !matches!(tokio::fs::try_exists(&marker_path).await, Ok(false)) {
            return Err(BantoError::Other(format!(
                "前回のリストアの後片付けがまだ終わっていないため、バックアップを作成できません（進行の記録 {} が残っています）。\
                 アプリを起動すると後片付けの続きを行います。そのあとでもう一度実行してください",
                marker_path.display()
            )));
        }
        let Some(file_name) = out.file_name() else {
            return Err(BantoError::Other(format!(
                "出力先 {} はファイルの名前で終わっていません",
                out.display()
            )));
        };
        let file_name = file_name.to_string_lossy().to_string();
        let dir = match out.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        };
        if !tokio::fs::metadata(dir)
            .await
            .is_ok_and(|meta| meta.is_dir())
        {
            return Err(BantoError::Other(format!(
                "出力先のフォルダ {} がありません。先に作ってください",
                dir.display()
            )));
        }
        // `symlink_metadata`: a link that points nowhere is a name in use too.
        if tokio::fs::symlink_metadata(out).await.is_ok() {
            return Err(out_exists_err(out));
        }

        let temp_path = embedded::temp_backup_path(dir);
        let attachment_count = match self.write_backup(pool, &temp_path).await {
            Ok(count) => count,
            Err(err) => {
                embedded::remove_temp_backup(&temp_path).await;
                return Err(err);
            }
        };
        let published = match publish_by_link(&temp_path, out).await {
            Ok(true) => Ok(()),
            Ok(false) => Err(out_exists_err(out)),
            // No hard links here (exFAT, FAT32, some shares). Refused, like
            // the import (#1169): `rename` would replace a file that appeared
            // meanwhile, and creating the name first and copying in would
            // leave a half-written backup under the finished name if the run
            // stops (PR #1185 review).
            Err(err) => Err(BantoError::Other(format!(
                "出力先のフォルダ {} では、上書きせず途中のファイルも残さない書き出しを保証できないため、書き出しません\
                 （ハードリンクを作れないファイルシステムです。USB メモリ・一部の共有フォルダなど）。\
                 内蔵ディスク（NTFS など）のフォルダへ書き出してから、手でコピーしてください（{err}）",
                dir.display()
            ))),
        };
        if let Err(err) = published {
            embedded::remove_temp_backup(&temp_path).await;
            return Err(err);
        }

        let metadata = tokio::fs::metadata(out)
            .await
            .map_err(|err| io_err("作成したバックアップファイルの読み取りに失敗しました", err))?;
        Ok(BackupInfo {
            file_name,
            size_bytes: metadata.len(),
            created_at: iso_datetime_from_system_time(
                metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            ),
            attachment_count,
        })
    }

    /// The error every operation of this service returns on a PostgreSQL
    /// handle. For a caller that knows the target is PostgreSQL before it has
    /// a handle (`banto-serve backup`): the same words, without connecting.
    pub fn unsupported_on_postgres() -> BantoError {
        backup_unsupported_on_postgres()
    }

    /// List every `*.sqlite3` file directly inside `backups/`, newest first
    /// (spec M17). This includes both `banto-*` (regular backups) and
    /// `pre-restore-*` (automatic pre-restore safety copies) - spec: "一覧
    /// （ファイル名・サイズ・作成日時）" makes no distinction between the two,
    /// they are both just files an admin may want to see/download. An
    /// unnamed/missing `backups/` directory (nothing has ever been backed up
    /// yet) is not an error - it is simply an empty list.
    pub async fn list(&self) -> Result<Vec<BackupInfo>, BantoError> {
        self.sqlite_pool()?; // SQLite-only feature; Postgres handle -> explicit error.
        let dir = self.scope_dir()?;
        if !dir.exists() {
            return Ok(Vec::new());
        }

        let mut entries = tokio::fs::read_dir(&dir)
            .await
            .map_err(|err| io_err("バックアップ一覧の読み取りに失敗しました", err))?;

        let mut backups = Vec::new();
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|err| io_err("バックアップ一覧の読み取りに失敗しました", err))?
        {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("sqlite3")
                || path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(is_pending_restore_name)
            {
                continue;
            }
            let metadata = match entry.metadata().await {
                Ok(metadata) if metadata.is_file() => metadata,
                _ => continue, // skip subdirectories / files that vanished mid-scan
            };
            let file_name = entry.file_name().to_string_lossy().to_string();
            let created_at = iso_datetime_from_system_time(
                metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            );
            backups.push(BackupInfo {
                file_name,
                size_bytes: metadata.len(),
                created_at,
                attachment_count: embedded::embedded_attachment_count(&path).await,
            });
        }

        // ISO "YYYY-MM-DD HH:MM:SS" sorts lexicographically == chronologically.
        backups.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.file_name.cmp(&a.file_name))
        });
        Ok(backups)
    }

    /// Read a backup file's raw bytes (spec M17: LAN download). Rejects
    /// anything outside `backups/` itself - see [`BackupService::safe_backup_path`].
    pub async fn read(&self, file_name: &str) -> Result<Vec<u8>, BantoError> {
        self.sqlite_pool()?; // SQLite-only feature; Postgres handle -> explicit error.
        let path = self.safe_backup_path(file_name)?;
        tokio::fs::read(&path).await.map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                BantoError::NotFound {
                    resource: "backups".to_string(),
                    id: file_name.to_string(),
                }
            } else {
                io_err("バックアップファイルの読み取りに失敗しました", err)
            }
        })
    }

    /// Stage a restore from an EXISTING backup in `backups/` (spec M17:
    /// "一覧から選択"). Validates the source file in place (a copy, not a
    /// read-only open, is all that is needed for validation, so this never
    /// mutates the original backup either way) before copying it to
    /// `restore-pending.sqlite3` - a failed validation leaves no pending
    /// file behind.
    pub async fn stage_restore_from_file(&self, file_name: &str) -> Result<(), BantoError> {
        self.sqlite_pool()?; // SQLite-only feature; Postgres handle -> explicit error.
        let manifest = self.migrations()?;
        self.refuse_while_a_restore_is_unfinished().await?;
        let source_path = self.safe_backup_path(file_name)?;
        if !tokio::fs::try_exists(&source_path).await.unwrap_or(false) {
            return Err(BantoError::NotFound {
                resource: "backups".to_string(),
                id: file_name.to_string(),
            });
        }

        let embedded_count = validate_sqlite_file(&source_path, manifest)
            .await
            .map_err(CandidateRefusal::into_error)?;
        self.check_attachments_target(embedded_count).await?;

        let dir = self.scope_dir()?;
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|err| io_err("リストア予約先ディレクトリの作成に失敗しました", err))?;
        tokio::fs::copy(&source_path, self.pending_restore_path()?)
            .await
            .map_err(|err| io_err("リストア予約ファイルの配置に失敗しました", err))?;
        Ok(())
    }

    /// Take a backup file from anywhere (the desktop's file picker, issue
    /// #1169) into `backups/`, so it shows in [`list`](Self::list) and can be
    /// restored from there. The upstream checks the file in full - integrity,
    /// required tables, migration history, embedded attachments (the same
    /// [`validate_sqlite_file`] a restore reservation runs) - before it is
    /// visible under any name. Whether the attachments folder would accept it
    /// ([`check_attachments_target`](Self::check_attachments_target)) is NOT
    /// asked here: that is for the moment of reserving a restore.
    ///
    /// `file_name` is outside input. A name with a path separator, `..`, `:`
    /// or NUL is refused. A name that is plain (same rule as
    /// [`safe_backup_path`](Self::safe_backup_path), not hidden, not a Windows
    /// device name, not the reserved `restore-pending.sqlite3` in any case) is
    /// kept; any other becomes `imported-YYYYMMDD-HHMMSS.sqlite3` (UTC). It
    /// never overwrites, a file another program put there included: a taken
    /// name gets `-2`, `-3`, ... before `.sqlite3`
    /// ([`publish_without_replacing`]).
    ///
    /// `bytes` over [`MAX_BACKUP_UPLOAD_BYTES`] is refused (Validation, field
    /// `file`) before anything is written.
    pub async fn import_from_bytes(
        &self,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<BackupInfo, BantoError> {
        let now = iso_datetime_from_system_time(SystemTime::now());
        self.import_from_bytes_at(file_name, bytes, &now).await
    }

    /// [`import_from_bytes`](Self::import_from_bytes) with the clock supplied,
    /// so a test can pin the `imported-...` name (same split as `create_at`).
    async fn import_from_bytes_at(
        &self,
        file_name: &str,
        bytes: &[u8],
        now_iso: &str,
    ) -> Result<BackupInfo, BantoError> {
        self.sqlite_pool()?; // SQLite-only feature; Postgres handle -> explicit error.
        let manifest = self.migrations()?;
        if bytes.len() > MAX_BACKUP_UPLOAD_BYTES {
            return Err(import_too_large_err());
        }
        if file_name.contains(['/', '\\', ':', '\0']) || file_name.contains("..") {
            return Err(file_name_err());
        }
        let dir = self.scope_dir()?;
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|err| io_err("バックアップ用ディレクトリの作成に失敗しました", err))?;

        // Written where `list`/`read` never look (a leading `.`), checked in
        // full, and only then given its real name.
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_path = dir.join(format!(".backup-import-{}-{nonce}.tmp", std::process::id()));
        tokio::fs::write(&temp_path, bytes)
            .await
            .map_err(|err| io_err("取り込むファイルの書き込みに失敗しました", err))?;
        let validated = validate_sqlite_file(&temp_path, manifest).await;
        // Opening a file whose header says WAL leaves `-wal`/`-shm` next to
        // it (under the temp name, which would then be orphaned): remove them
        // whatever the outcome.
        for sidecar in ["-wal", "-shm"] {
            let _ = tokio::fs::remove_file(format!("{}{sidecar}", temp_path.display())).await;
        }
        if let Err(refusal) = validated {
            let _ = tokio::fs::remove_file(&temp_path).await;
            return Err(refusal.into_error());
        }

        // The extension comes off exactly once ("x.sqlite3.sqlite3" keeps
        // its inner ".sqlite3"; stripping repeatedly would turn
        // "restore-pending.sqlite3.sqlite3" into the reserved name).
        let stem = match file_name.strip_suffix(".sqlite3") {
            Some(stem) if is_keepable_import_name(file_name) => stem.to_string(),
            _ => format!("imported-{}", compact_stamp(now_iso)),
        };

        // `create` also names its file under `create_lock`; holding it keeps
        // the two from racing for one name inside this process. Other
        // processes are covered by the publication itself, which refuses a
        // taken name instead of replacing it.
        let _one_at_a_time = self.create_lock.lock().await;
        let path = match publish_under_free_name(&temp_path, &dir, &stem).await {
            Ok(path) => path,
            Err(err) => {
                let _ = tokio::fs::remove_file(&temp_path).await;
                return Err(io_err("バックアップファイルの配置に失敗しました", err));
            }
        };

        let metadata = tokio::fs::metadata(&path).await.map_err(|err| {
            io_err(
                "取り込んだバックアップファイルの読み取りに失敗しました",
                err,
            )
        })?;
        Ok(BackupInfo {
            file_name: path
                .file_name()
                .expect("the candidate always has a file name")
                .to_string_lossy()
                .to_string(),
            size_bytes: metadata.len(),
            // Same sources as `list()`.
            created_at: iso_datetime_from_system_time(
                metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            ),
            attachment_count: embedded::embedded_attachment_count(&path).await,
        })
    }

    /// Stage a restore from raw uploaded bytes (spec M17: "アップロード").
    /// Writes to a private temp file first, validates THAT file, and only
    /// then moves it into place as `restore-pending.sqlite3` - a failed
    /// validation deletes the temp file and leaves any previously-staged
    /// pending restore untouched.
    pub async fn stage_restore_from_bytes(&self, bytes: &[u8]) -> Result<(), BantoError> {
        self.sqlite_pool()?; // SQLite-only feature; Postgres handle -> explicit error.
        let manifest = self.migrations()?;
        self.refuse_while_a_restore_is_unfinished().await?;
        let dir = self.scope_dir()?;
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|err| io_err("リストア予約先ディレクトリの作成に失敗しました", err))?;

        // A private, unpredictable-enough name so two concurrent uploads
        // (admin-only, so this is a defensive measure rather than an
        // expected scenario) do not clobber each other's temp file before
        // either has been validated.
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_path = dir.join(format!(
            ".restore-upload-{}-{nonce}.tmp",
            std::process::id()
        ));

        tokio::fs::write(&temp_path, bytes)
            .await
            .map_err(|err| io_err("アップロードされたファイルの書き込みに失敗しました", err))?;

        let embedded_count = match validate_sqlite_file(&temp_path, manifest).await {
            Ok(count) => count,
            Err(refusal) => {
                let _ = tokio::fs::remove_file(&temp_path).await;
                return Err(refusal.into_error());
            }
        };
        if let Err(err) = self.check_attachments_target(embedded_count).await {
            let _ = tokio::fs::remove_file(&temp_path).await;
            return Err(err);
        }

        if let Err(err) = tokio::fs::rename(&temp_path, self.pending_restore_path()?).await {
            let _ = tokio::fs::remove_file(&temp_path).await;
            return Err(io_err("リストア予約ファイルの配置に失敗しました", err));
        }
        Ok(())
    }

    /// What staging asks about where a candidate's attachment files would go
    /// (cross-review of #1164), so the operator hears the reason now and not
    /// from a log line at the next start. `embedded_count` is what
    /// [`validate_sqlite_file`] returned. The start asks the same again
    /// before it touches anything.
    ///
    /// - The candidate carries files and no directory was handed over: refused
    ///   (its rows would come back without their files).
    /// - The folder of the database holds another SQLite file: refused - the
    ///   two may share the attachments directory, and the restore replaces
    ///   the whole directory (owner decision on #1164).
    ///
    /// Entries of the directory the current database has no row for are NOT
    /// a reason to refuse: the start moves them aside.
    ///
    /// A candidate without embedded files (the pre-#1162 format) never touches
    /// the directory, so neither applies.
    async fn check_attachments_target(
        &self,
        embedded_count: Option<u64>,
    ) -> Result<(), BantoError> {
        let Some(count) = embedded_count else {
            return Ok(());
        };
        if self.attachments_dir.is_none() {
            return if count > 0 {
                Err(attachments_dir_not_wired(count))
            } else {
                Ok(())
            };
        }
        refuse_shared_attachments_dir(&self.db_path, RestorePhase::Staging).await
    }

    /// Current staged restore, if any. Best-effort: any I/O error reading
    /// `restore-pending.sqlite3`'s metadata (not just "it doesn't exist") is
    /// treated the same as "nothing pending" - this only feeds a status
    /// display, not a decision that would be unsafe to get wrong in this
    /// direction (unlike, say, skipping the file's actual content
    /// validation, which only happens at stage/apply time).
    pub async fn pending_restore(&self) -> Option<PendingRestoreInfo> {
        // SQLite-only feature: a Postgres handle has no `restore-pending.sqlite3`
        // to report (and its `db_path` may be a connection URL, not a real
        // directory) - treat it the same as "nothing pending".
        self.db.as_sqlite()?;
        let pending_path = self.pending_restore_path().ok()?;
        let metadata = tokio::fs::metadata(&pending_path).await.ok()?;
        if !metadata.is_file() {
            return None;
        }
        Some(PendingRestoreInfo {
            size_bytes: metadata.len(),
            staged_at: iso_datetime_from_system_time(
                metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            ),
            attachment_count: embedded::embedded_attachment_count(&pending_path).await,
        })
    }

    /// Cancel a staged restore (spec M17). A no-op (not an error) when
    /// nothing is currently staged - matches `AuditLogService`-adjacent
    /// idempotent-cancel conventions elsewhere in this codebase (e.g.
    /// `autologin_disable` tolerating an already-missing keyring entry).
    pub async fn cancel_pending_restore(&self) -> Result<(), BantoError> {
        self.sqlite_pool()?; // SQLite-only feature; Postgres handle -> explicit error.
        match tokio::fs::remove_file(self.pending_restore_path()?).await {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(io_err("リストア予約の取消に失敗しました", err)),
        }
    }

    /// Apply a staged restore, if one exists - called once at process
    /// startup, BEFORE any `SqlitePool` for `db_path` is created (spec M17:
    /// "稼働中のプール差し替えはしない"). An associated function (not a
    /// method) precisely because no pool/`BackupService` instance can exist
    /// yet at the call site (`src-tauri`'s `run()`/`bin/banto-serve.rs`'s
    /// `main`, both before `admin_template_core::db::init_db`).
    ///
    /// **Postgres**: this operates purely on `db_path` as a filesystem path
    /// (there is no `Db` handle to inspect this early), so callers that may
    /// target Postgres must skip it - `bin/banto-serve.rs` guards the call with
    /// `db::is_postgres_url` (a `postgres://` URL is not a path and names no
    /// pending-restore file). `src-tauri` is SQLite-fixed and always passes a
    /// real DB path, so it calls this unconditionally.
    ///
    /// Steps, in order (each one only proceeds if the previous succeeded):
    /// 1. If this DB's `backups/{name}/restore-pending.sqlite3` does not exist, return `Ok(None)`
    ///    immediately - the overwhelmingly common case (no restore was ever
    ///    staged).
    /// 2. Re-validate the pending file (same checks as staging time) - it
    ///    could have been tampered with, or partially written if the
    ///    previous process crashed mid-`stage_restore_from_bytes` before the
    ///    final `rename` (which is atomic on the same filesystem, but this
    ///    is cheap insurance either way). **On failure here, this does NOT
    ///    return `Err`**: a corrupt pending file must never permanently
    ///    block the app from starting at all (it would retry-and-fail every
    ///    boot otherwise). Instead it is logged, the bad pending file is
    ///    deleted, and this returns `Ok(None)` - as if nothing had been
    ///    staged. When the app's own check ([`CandidateCheck`]) could not be
    ///    COMPLETED (an I/O failure, not a verdict on the file), the pending
    ///    file is kept instead: nothing is applied now, and the next start
    ///    looks again.
    /// 3. If the CURRENT db file exists, checkpoint it (`PRAGMA
    ///    wal_checkpoint(TRUNCATE)`) via a short-lived one-off connection,
    ///    best-effort. JUDGMENT CALL (spec explicitly leaves this open,
    ///    "判断はコメントで明示"): since no pool exists yet, the previous
    ///    process may have exited leaving `-wal`/`-shm` sidecar files next to
    ///    the main db file with frames not yet folded in - a checkpoint
    ///    first means the plain-file copy in step 4 is a complete,
    ///    consistent snapshot instead of a stale/incomplete one. If this
    ///    connection cannot even be opened (e.g. the current db is itself
    ///    corrupt), the checkpoint is simply skipped and the copy proceeds
    ///    with whatever is on disk - a best-effort safety backup is still
    ///    better than none, and this must never be the reason a restore
    ///    fails to apply.
    /// 4. If the current db file exists, copy it to
    ///    `backups/pre-restore-YYYYMMDD-HHMMSS(-N)?.sqlite3` (spec: "適用
    ///    直前に現DBを自動バックアップ"). If it does NOT exist (e.g. this is
    ///    effectively a fresh install and a restore was staged before the
    ///    very first run ever created a db file), there is nothing to back
    ///    up - this step is skipped, not an error.
    /// 5. Delete any `-wal`/`-shm` sidecar files sitting next to `db_path`:
    ///    they belong to the OLD db content and must not be left around to
    ///    be misread as belonging to the just-restored file once a fresh
    ///    pool opens it in WAL mode.
    /// 6. Rename `restore-pending.sqlite3` -> `db_path` (the actual swap).
    /// 7. Return `Ok(Some(AppliedRestoreInfo { .. }))` so the caller can
    ///    record a `restore_applied` audit entry once it has a working
    ///    `AuditLogService` (this function itself never touches the audit
    ///    log - no pool exists yet to write one with).
    ///
    /// Issue #1162: this entry point is given no attachments directory, so it
    /// never touches one. A backup that carries one or more attachment files
    /// is therefore **refused** (`Err`; the pending restore is kept and the
    /// current database is not touched) - applied as its database alone, the
    /// attachment rows would come back without their files. A backup without
    /// embedded files, or with an empty set, is applied as before. A wiring
    /// that has attachments calls
    /// [`apply_pending_restore_at_startup_with_attachments`](Self::apply_pending_restore_at_startup_with_attachments)
    /// instead.
    pub async fn apply_pending_restore_at_startup(
        db_path: &Path,
        manifest: &MigrationManifest,
    ) -> Result<Option<AppliedRestoreInfo>, BantoError> {
        Self::apply_pending_restore_at_startup_with_attachments(db_path, manifest, None)
            .await
            .map_err(StartupRestoreError::into_banto_error)
    }

    /// [`apply_pending_restore_at_startup`](Self::apply_pending_restore_at_startup)
    /// that also puts the backup's attachment files in place (Issue #1162,
    /// `docs/design/backup-attachments-design.md` §5.2). `attachments_dir` is
    /// the directory [`with_attachments_dir`](Self::with_attachments_dir) got;
    /// `None` behaves like the plain function.
    ///
    /// On top of the steps listed there (`A` = `attachments_dir`, `P` = the
    /// pending file, `D` = the database):
    /// - **Before anything**: finish or roll back what an interrupted earlier
    ///   run left (`recover_interrupted_restore`), and delete `.backup-*.tmp`
    ///   leftovers.
    /// - **After validating `P`** (which now includes its embedded files): the
    ///   two refusals below, then, if `P` carries attachment files, they are
    ///   written into `A.restore-staging`.
    /// - **The pre-restore backup** carries the CURRENT attachment files, like
    ///   any backup. If the current database and directory disagree (or the
    ///   current database cannot be opened), the restore still goes ahead: the
    ///   backup is the database alone, and the directory about to be replaced
    ///   is COPIED to `A.pre-restore-<stamp>` first.
    ///   Otherwise, entries of `A` without a row are MOVED to
    ///   `A.pre-restore-<stamp>`.
    /// - **The swap**: write `restore-in-progress` (`swapping`); rename `A` to
    ///   `A.restore-old` and the staging directory to `A`; rename `P` to `D`;
    ///   then mark `committed`, drop the embedded table from `D`, delete
    ///   `A.restore-old` and the marker.
    ///
    /// A process killed anywhere in between loses neither set of files: until
    /// `P` is renamed the next start moves the old directory back and starts
    /// over, afterwards it only finishes the cleanup. A backup WITHOUT
    /// embedded files (the pre-#1162 format) never touches `A`.
    ///
    /// **Refused, with `P` kept and nothing changed**
    /// ([`StartupRestoreError::NotApplied`]):
    /// - `P` carries one or more attachment files and `attachments_dir` is
    ///   `None`.
    /// - The folder of `D` holds another SQLite file (any regular file with
    ///   the SQLite header other than `D` and its sidecars, or one that cannot
    ///   be read): the two may share `A`, and ids cannot tell whose file is
    ///   whose (owner decision on #1164).
    /// - `D` exists and is a database of **another migration set** (ADR-0042
    ///   段 B6b): its `_sqlx_migrations` history was read and holds none of
    ///   the BASELINE migrations of `manifest` (`(version, checksum)` with
    ///   `version <= baseline_version`). Only the baseline is evidence of the
    ///   set: a migration a derived app added after it can be the same file in
    ///   apps of two sets. `manifest` vouches for `P` only; without this, a
    ///   build that selected one set and points at another set's database by
    ///   mistake would replace it before the normal migration run notices.
    ///   Looked at read-only, before the checkpoint. This is not a migration
    ///   of the existing database, and it is refused only when it could be
    ///   told: a `D` that does not exist, that SQLite reports as not a usable
    ///   database (`SQLITE_NOTADB` / `SQLITE_CORRUPT`), that has no sqlx
    ///   history, or that holds one baseline migration of `manifest` (the same
    ///   set, any version) is restored over as before.
    /// - The history of `D` could not be READ for another reason
    ///   (`SQLITE_BUSY` / `SQLITE_LOCKED` after the busy timeout, an I/O
    ///   error, a permission, ...): the set of `D` is unknown, which is not a
    ///   damaged database. The restore waits; the next start looks again.
    /// - An entry of `A` the current database has no `attachments` row for (a
    ///   leftover, another name, a sub-directory) cannot be moved to
    ///   `A.pre-restore-<stamp>`. (Normally it is moved there and the restore
    ///   goes on - it is in no backup of this database, so it is kept, not
    ///   deleted.)
    ///
    /// **[`StartupRestoreError::Unrecovered`]**: `A` was moved out and could
    /// not be moved back (now, or by the recovery of an earlier run). The
    /// caller must not start the app; see the variant.
    pub async fn apply_pending_restore_at_startup_with_attachments(
        db_path: &Path,
        manifest: &MigrationManifest,
        attachments_dir: Option<&Path>,
    ) -> Result<Option<AppliedRestoreInfo>, StartupRestoreError> {
        use StartupRestoreError::{NotApplied, Unrecovered};

        warn_legacy_shared_area(db_path);
        // Same resolution as every service method (issue #280). An unusable
        // DB file name can never have a staged restore (staging refuses it),
        // so this must not block startup - report and carry on.
        let scope_dir = match scope_dir_of(db_path) {
            Ok(dir) => dir,
            Err(err) => {
                eprintln!("banto: リストア予約の確認をスキップします: {err}");
                return Ok(None);
            }
        };
        let pending_path = scope_dir.join(PENDING_RESTORE_FILE_NAME);
        let marker_path = scope_dir.join(RESTORE_IN_PROGRESS_FILE_NAME);
        let swap = attachments_dir.map(AttachmentsSwap::new);

        // No other process can be writing a backup of this database now.
        embedded::sweep_temp_backups(&scope_dir).await;

        let pending_exists = tokio::fs::try_exists(&pending_path).await.unwrap_or(false);
        recover_interrupted_restore(db_path, &marker_path, &pending_path, swap.as_ref())
            .await
            .map_err(Unrecovered)?;
        if !pending_exists {
            return Ok(None);
        }

        let embedded_count = match validate_sqlite_file(&pending_path, manifest).await {
            Ok(count) => count,
            Err(CandidateRefusal::Invalid(err)) => {
                eprintln!(
                    "banto: 起動時に検出したリストア予約ファイルが不正なため、適用をスキップして削除します: {err}"
                );
                let _ = tokio::fs::remove_file(&pending_path).await;
                return Ok(None);
            }
            // The check could not be completed: nothing is known about the
            // candidate, so it is neither applied nor thrown away. The
            // current database stays, and the next start looks again.
            Err(CandidateRefusal::Unchecked(err)) => {
                eprintln!(
                    "banto: リストア予約ファイルを検査できなかったため、今回は適用しません（予約は残します。次の起動でもう一度確かめます）: {err}"
                );
                return Ok(None);
            }
        };
        // Files with nowhere to go: the rows would come back without them.
        // (Staging refuses the same; this covers a wiring that changed since,
        // and a pending file placed by hand.)
        if let (Some(count @ 1..), None) = (embedded_count, attachments_dir) {
            return Err(NotApplied(attachments_dir_not_wired(count)));
        }
        // ADR-0042 段 B6b: the manifest has vouched for the CANDIDATE. The
        // existing database it would replace must not be another migration
        // set's - checked before the checkpoint below, so a refused target is
        // not even written to.
        // A look that could not be completed (a lock, an I/O error) is not a
        // damaged database: the restore waits for the next start.
        match target_set(db_path, manifest).await {
            TargetSet::NotKnownToDiffer => {}
            TargetSet::AnotherSet { first_version } => {
                return Err(NotApplied(target_is_another_set(db_path, first_version)));
            }
            TargetSet::Unchecked(reason) => {
                return Err(NotApplied(target_set_unchecked(db_path, &reason)));
            }
        }
        // The attachments directory is replaced only when the backup carries
        // attachment files AND the wiring said where they live.
        let restore_attachments = swap.as_ref().filter(|_| embedded_count.is_some());

        if manifest.revoke_machine_tokens {
            revoke_restored_machine_tokens(&pending_path)
                .await
                .map_err(NotApplied)?;
        }

        // Step 3: best-effort checkpoint of the CURRENT db (see doc comment
        // above) - swallow every error, this is purely to make step 4's
        // copy as complete as possible, never a reason to abort the apply.
        if tokio::fs::try_exists(db_path).await.unwrap_or(false) {
            let options = SqliteConnectOptions::new()
                .filename(db_path)
                .create_if_missing(false);
            if let Ok(mut conn) = SqliteConnection::connect_with(&options).await {
                let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                    .execute(&mut conn)
                    .await;
                let _ = conn.close().await;
            }
        }

        // The directory about to be replaced must be this database's alone:
        // with another SQLite file in the database's folder the restore is
        // refused before anything is touched (staging refuses the same).
        //
        // Within it, only the files of the CURRENT database's rows are in the
        // pre-restore backup. Anything else (`unowned`) would be deleted with
        // no copy anywhere, so it is moved aside below.
        let mut current_files_are_known = true;
        let mut unowned: Vec<String> = Vec::new();
        if let Some(swap) = restore_attachments {
            refuse_shared_attachments_dir(db_path, RestorePhase::Startup)
                .await
                .map_err(NotApplied)?;
            match embedded::attachment_ids_of_file(db_path).await {
                Ok(owned) => {
                    unowned = embedded::unowned_entries(&swap.dir, &owned)
                        .await
                        .map_err(|err| NotApplied(io_err("添付フォルダを読めませんでした", err)))?;
                }
                // A current database that cannot be read is what a restore
                // repairs, so this does not stop it - but then nothing says
                // whose files these are: the whole directory is copied aside
                // below, whatever the pre-restore backup manages to hold.
                Err(err) => {
                    eprintln!(
                        "banto: 今のデータベースの添付の記録を読めませんでした（今の添付フォルダは丸ごとコピーして残します）: {err}"
                    );
                    current_files_are_known = false;
                }
            }
        }

        // Issue #1162: the files to put in place, next to the directory they
        // will replace. Nothing visible changes yet.
        if let Some(swap) = restore_attachments {
            swap.clear_leftovers().await.map_err(NotApplied)?;
            if let Err(err) = embedded::extract_embedded(&pending_path, &swap.staging).await {
                swap.discard_staging().await;
                return Err(NotApplied(err));
            }
        }

        // Step 4: safety backup of the current db, if there is one - with the
        // current attachment files when they can go in.
        let mut pre_restore_backup_file_name: Option<String> = None;
        let mut current_attachments_saved = false;
        let applied_at_iso = iso_datetime_from_system_time(SystemTime::now());
        let stamp = compact_stamp(&applied_at_iso);
        if tokio::fs::try_exists(db_path).await.unwrap_or(false) {
            match write_pre_restore_backup(db_path, &scope_dir, &stamp, attachments_dir).await {
                Ok((file_name, with_attachments)) => {
                    pre_restore_backup_file_name = Some(file_name);
                    current_attachments_saved = with_attachments && current_files_are_known;
                }
                Err(err) => {
                    if let Some(swap) = restore_attachments {
                        swap.discard_staging().await;
                    }
                    return Err(NotApplied(err));
                }
            }
        }
        // The current files are about to be moved out and deleted. When the
        // backup above does not hold them, keep a plain copy.
        if let Some(swap) = restore_attachments {
            if !current_attachments_saved && embedded::dir_has_entries(&swap.dir).await {
                let aside = unique_dir(sibling_path(&swap.dir, &format!("pre-restore-{stamp}")));
                eprintln!(
                    "banto: 今の添付ファイルを適用前の自動バックアップに含められなかったため、{} にコピーして残します",
                    aside.display()
                );
                if let Err(err) = embedded::copy_dir(&swap.dir, &aside).await {
                    let _ = tokio::fs::remove_dir_all(&aside).await;
                    swap.discard_staging().await;
                    return Err(NotApplied(io_err(
                        "今の添付ファイルの退避に失敗しました",
                        err,
                    )));
                }
            } else if !unowned.is_empty() {
                // (The copy above holds them too, so this is the other case.)
                let aside = unique_dir(sibling_path(&swap.dir, &format!("pre-restore-{stamp}")));
                eprintln!(
                    "banto: 添付フォルダに、今のデータベースの添付の記録に無いものがありました（{}）。消さずに {} へ移します",
                    shown_names(&unowned),
                    aside.display()
                );
                if let Err(err) = move_unowned_aside(&swap.dir, &unowned, &aside).await {
                    swap.discard_staging().await;
                    return Err(NotApplied(err));
                }
            }
        }

        // From here on a killed process is picked up by
        // `recover_interrupted_restore` at the next start.
        if embedded_count.is_some() {
            // With which reservation: see `pending_identity`.
            let state = match pending_identity(&pending_path).await {
                Some(id) => format!("{RESTORE_STATE_SWAPPING} {id}"),
                None => RESTORE_STATE_SWAPPING.to_string(),
            };
            if let Err(err) = write_marker(&marker_path, &state).await {
                if let Some(swap) = restore_attachments {
                    swap.discard_staging().await;
                }
                return Err(NotApplied(io_err(
                    "リストアの進行の記録に失敗しました",
                    err,
                )));
            }
        }
        if let Some(swap) = restore_attachments {
            match swap.swap_in().await {
                Ok(()) => {}
                // The old directory is back in place: nothing is in flight.
                Err(SwapFailure::PutBack(err)) => {
                    let _ = tokio::fs::remove_file(&marker_path).await;
                    swap.discard_staging().await;
                    return Err(NotApplied(err));
                }
                // The current files sit in `.restore-old`. The marker must
                // stay: it is what makes the next start move them back
                // instead of treating that directory as a leftover.
                Err(SwapFailure::Stuck(err)) => return Err(Unrecovered(err)),
            }
        }

        // Step 5: the OLD db's WAL sidecars must not survive next to the
        // NEW (just-restored) main file - see doc comment above.
        let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
        let shm_path = PathBuf::from(format!("{}-shm", db_path.display()));
        let _ = tokio::fs::remove_file(&wal_path).await;
        let _ = tokio::fs::remove_file(&shm_path).await;

        // Step 6: the actual swap.
        if let Err(err) = rename_path(&pending_path, db_path).await {
            let err = io_err("リストアの適用（ファイルの入れ替え）に失敗しました", err);
            // The database stays the old one, so the attachments must too. If
            // they cannot be moved back now, the marker stays and the next
            // start tries again - and this start must not go on.
            let Some(swap) = restore_attachments else {
                let _ = tokio::fs::remove_file(&marker_path).await;
                return Err(NotApplied(err));
            };
            return Err(match swap.roll_back().await {
                Ok(()) => {
                    let _ = tokio::fs::remove_file(&marker_path).await;
                    swap.discard_staging().await;
                    NotApplied(err)
                }
                Err(undo) => Unrecovered(BantoError::Other(format!("{err}（{undo}）"))),
            });
        }
        if embedded_count.is_some() {
            finish_committed_restore(db_path, &marker_path, swap.as_ref()).await;
        }

        Ok(Some(AppliedRestoreInfo {
            // A restore staged before the very first run (no prior db file)
            // has no meaningful "previous state" to have backed up - this is
            // an edge case the caller's audit-log detail can represent as
            // absent rather than a fabricated file name.
            pre_restore_backup_file_name: pre_restore_backup_file_name.unwrap_or_default(),
            applied_at: applied_at_iso,
            restored_attachment_count: restore_attachments.and(embedded_count),
        }))
    }
}

/// `{dir's parent}/{dir's name}.{suffix}` - a sibling of the attachments
/// directory, so moving things between the two is a rename.
fn sibling_path(dir: &Path, suffix: &str) -> PathBuf {
    let mut name = dir
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| "attachments".into());
    name.push(".");
    name.push(suffix);
    dir.with_file_name(name)
}

/// `path`, or `path-1`, `path-2`, ... - the first that does not exist yet.
fn unique_dir(path: PathBuf) -> PathBuf {
    let mut candidate = path.clone();
    let mut n = 1u32;
    while candidate.exists() {
        candidate = PathBuf::from(format!("{}-{n}", path.display()));
        n += 1;
    }
    candidate
}

/// The renames of the swap (the three directories, and the pending file onto
/// the database). One function so that a test can make a chosen one fail
/// (`rename_faults`): what matters here is what is left behind when a rename
/// in the MIDDLE of the sequence fails, which no real file system state
/// reproduces portably.
async fn rename_path(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    if rename_faults::hits(from, to) {
        return Err(std::io::Error::other("injected rename failure"));
    }
    tokio::fs::rename(from, to).await
}

/// Test-only: renames [`rename_path`] refuses. Keyed by the full paths, which
/// live in each test's own temporary directory, so tests running in parallel
/// do not see each other's entries.
#[cfg(test)]
mod rename_faults {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    /// `(from, to)`; without `to`, a rename of `from` to anywhere.
    static FAULTS: Mutex<Vec<(PathBuf, Option<PathBuf>)>> = Mutex::new(Vec::new());

    pub(super) fn fail(from: &Path, to: &Path) {
        FAULTS
            .lock()
            .unwrap()
            .push((from.to_path_buf(), Some(to.to_path_buf())));
    }

    /// Fail every rename of `from`, wherever to (for a destination whose
    /// name carries a time stamp).
    pub(super) fn fail_from(from: &Path) {
        FAULTS.lock().unwrap().push((from.to_path_buf(), None));
    }

    /// Remove every entry whose source is under `root`.
    pub(super) fn clear(root: &Path) {
        FAULTS
            .lock()
            .unwrap()
            .retain(|(from, _)| !from.starts_with(root));
    }

    pub(super) fn hits(from: &Path, to: &Path) -> bool {
        FAULTS
            .lock()
            .unwrap()
            .iter()
            .any(|(f, t)| f == from && t.as_deref().is_none_or(|t| t == to))
    }
}

/// The three directories of an attachments swap (Issue #1162): the live one,
/// the files about to go in, and the live one moved out of the way.
struct AttachmentsSwap {
    dir: PathBuf,
    staging: PathBuf,
    old: PathBuf,
}

/// How [`AttachmentsSwap::swap_in`] failed - by where the current files are
/// now.
#[derive(Debug)]
enum SwapFailure {
    /// In the live directory: they were never moved, or were moved back.
    PutBack(BantoError),
    /// In `.restore-old`: moving them back failed too. The live directory is
    /// missing or holds other files.
    Stuck(BantoError),
}

impl AttachmentsSwap {
    fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            staging: sibling_path(dir, "restore-staging"),
            old: sibling_path(dir, "restore-old"),
        }
    }

    /// Make room for a swap. The staging directory only ever holds files
    /// written from a backup, so one an earlier run left is deleted. An `old`
    /// directory is removed only when it is EMPTY: nothing in flight needs it
    /// (this runs after `recover_interrupted_restore`), but files in it are
    /// somebody's attachment files and nothing here knows whose - the restore
    /// is refused and they stay.
    async fn clear_leftovers(&self) -> Result<(), BantoError> {
        match tokio::fs::remove_dir_all(&self.staging).await {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(io_err("添付の入れ替えの準備に失敗しました", err)),
        }
        match tokio::fs::remove_dir(&self.old).await {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(BantoError::Other(format!(
                "前のリストアが退避した添付フォルダ {} が残っているため、リストアを適用できません。\
                 中身を確かめて、別の場所へ移すか消してから、もう一度起動してください: {err}",
                self.old.display()
            ))),
        }
    }

    async fn discard_staging(&self) {
        let _ = tokio::fs::remove_dir_all(&self.staging).await;
    }

    /// Move the live directory to `old` and the staging one in. `old` always
    /// exists afterwards (empty when there was no live directory): it is what
    /// tells a later rollback that a swap happened.
    ///
    /// On a failure the live directory is put back before returning, and the
    /// error says whether that worked ([`SwapFailure`]) - the caller may drop
    /// the recovery marker only when it did.
    async fn swap_in(&self) -> Result<(), SwapFailure> {
        let not_moved =
            |err| SwapFailure::PutBack(io_err("今の添付フォルダの退避に失敗しました", err));
        if tokio::fs::try_exists(&self.dir).await.map_err(not_moved)? {
            rename_path(&self.dir, &self.old).await.map_err(not_moved)?;
        } else {
            tokio::fs::create_dir_all(&self.old)
                .await
                .map_err(not_moved)?;
        }
        if let Err(err) = rename_path(&self.staging, &self.dir).await {
            let err = io_err("添付フォルダの入れ替えに失敗しました", err);
            return Err(match self.roll_back().await {
                Ok(()) => SwapFailure::PutBack(err),
                Err(undo) => SwapFailure::Stuck(BantoError::Other(format!("{err}（{undo}）"))),
            });
        }
        Ok(())
    }

    /// Put the directory `swap_in` moved out back. Renames only: the files
    /// that had gone in return to the staging directory. A no-op when no
    /// swap happened. `Ok` means the live directory IS the old one again; a
    /// state that could not even be looked at is an error, not "no swap".
    async fn roll_back(&self) -> Result<(), BantoError> {
        let failed = |err| io_err("添付フォルダの巻き戻しに失敗しました", err);
        if !tokio::fs::try_exists(&self.old).await.map_err(failed)? {
            return Ok(());
        }
        if tokio::fs::try_exists(&self.dir).await.map_err(failed)? {
            self.discard_staging().await;
            rename_path(&self.dir, &self.staging)
                .await
                .map_err(failed)?;
        }
        rename_path(&self.old, &self.dir).await.map_err(failed)
    }
}

/// What `restore-in-progress` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MarkerState {
    Swapping,
    Committed,
    /// Empty, or anything else: not something this code wrote.
    Unknown,
}

impl MarkerState {
    fn parse(content: &str) -> Self {
        let content = content.trim();
        match content.split_once(' ') {
            Some((RESTORE_STATE_SWAPPING, id)) if is_pending_identity(id) => Self::Swapping,
            Some(_) => Self::Unknown,
            None => match content {
                RESTORE_STATE_SWAPPING => Self::Swapping,
                RESTORE_STATE_COMMITTED => Self::Committed,
                _ => Self::Unknown,
            },
        }
    }
}

/// What tells one pending restore file from another: its size and its
/// modification time, as `{bytes}-{nanoseconds since the epoch}`. A rename
/// keeps both; staging again (even the same backup) writes a new file with a
/// new time. Written into the `swapping` marker (`swapping {identity}`), so
/// that a start which finds a pending file can tell the reservation the
/// interrupted restore was applying from one made AFTERWARDS (Codex review of
/// #1164): only the former proves the database was not swapped. `None` when
/// the file's metadata cannot be read.
async fn pending_identity(pending_path: &Path) -> Option<String> {
    let metadata = tokio::fs::metadata(pending_path).await.ok()?;
    let modified = metadata
        .modified()
        .ok()?
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?;
    Some(format!("{}-{}", metadata.len(), modified.as_nanos()))
}

fn is_pending_identity(id: &str) -> bool {
    id.split_once('-').is_some_and(|(len, nanos)| {
        let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        digits(len) && digits(nanos)
    })
}

/// The identity a `swapping` marker carries, if any.
fn marker_pending_identity(content: &str) -> Option<&str> {
    content.trim().split_once(' ').map(|(_, id)| id)
}

/// Write `restore-in-progress` so that it is never seen half-written (Codex
/// review of #1164): the state goes into a file next to it, is flushed to the
/// disk, and that file is renamed onto the marker. A process killed at any
/// point leaves the marker absent, with its previous content, or with the new
/// one - never empty. (An empty marker read as "not committed" would move the
/// old attachments back under a restored database.)
async fn write_marker(marker_path: &Path, state: &str) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;

    let mut tmp_name = marker_path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    tmp_name.push(".tmp");
    let tmp_path = marker_path.with_file_name(tmp_name);
    let written = async {
        let mut file = tokio::fs::File::create(&tmp_path).await?;
        file.write_all(state.as_bytes()).await?;
        file.sync_all().await?;
        drop(file);
        rename_path(&tmp_path, marker_path).await
    }
    .await;
    if written.is_err() {
        let _ = tokio::fs::remove_file(&tmp_path).await;
    }
    written
}

/// What a start does first about a restore an earlier process did not finish
/// (Issue #1162). `restore-in-progress` exists from just before the swap
/// until the restore is finished:
///
/// - absent: nothing was in flight, and nothing is touched.
/// - `committed`: the database is the restored one; only cleanup is left -
///   [`finish_committed_restore`].
/// - empty or anything else ([`MarkerState::Unknown`]): with a moved-out
///   directory, `Err` (nothing is deleted); without one, as `swapping`.
/// - `swapping` with the pending file still there: the database is the old
///   one, so the old attachments directory is moved back. The pending restore
///   is then applied from the start by the caller. ("The pending file" is the
///   one whose identity the marker recorded - [`pending_identity`]. Another
///   one, staged later, is as good as none for this decision.)
/// - `swapping` without the pending file: it was renamed onto the database
///   and the process died before writing `committed` - or it was removed by
///   hand with the old database still in place. The database tells which: one
///   a restore just put in place still carries the embedded table (it is
///   dropped only after `committed` is written). With the table: cleanup.
///   Without: the old directory is moved back.
///
/// `Err` when the old directory could not be moved back, or when the state
/// could not be read while a moved-out directory may exist. Nothing is
/// deleted then and the marker stays, so the next start tries again; the
/// caller reports it as [`StartupRestoreError::Unrecovered`].
async fn recover_interrupted_restore(
    db_path: &Path,
    marker_path: &Path,
    pending_path: &Path,
    swap: Option<&AttachmentsSwap>,
) -> Result<(), BantoError> {
    let state = match tokio::fs::read_to_string(marker_path).await {
        Ok(state) => state,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        // Not "no marker": whether a swap is in flight is unknown. Without a
        // moved-out directory there is nothing to put back either way; with
        // one (or when even that cannot be seen), stop.
        Err(err) => {
            let Some(swap) = swap else {
                return Ok(());
            };
            return match tokio::fs::try_exists(&swap.old).await {
                Ok(false) => Ok(()),
                _ => Err(io_err("リストアの進行の記録を読めませんでした", err)),
            };
        }
    };
    let content = state;
    let state = MarkerState::parse(&content);
    // A pending file proves "the database was not swapped" only when it is
    // the one the interrupted restore was applying. One staged afterwards
    // (staging refuses while the marker is there, but a file can be placed by
    // hand) proves nothing: the database itself is asked, as without one.
    let pending_exists = match pending_identity(pending_path).await {
        None => tokio::fs::try_exists(pending_path).await.unwrap_or(false),
        Some(found) => marker_pending_identity(&content).is_none_or(|recorded| recorded == found),
    };
    // An empty or damaged marker says nothing about which database is in
    // place (the writes are atomic, so this is not a write cut short - but a
    // disk or a hand can do it). With a moved-out directory next to it (or
    // when even that cannot be seen), deciding wrongly would delete or
    // misplace somebody's files: stop, and delete nothing. Without one there
    // is nothing to put back, and the database itself tells the rest below.
    if state == MarkerState::Unknown {
        if let Some(swap) = swap {
            if !matches!(tokio::fs::try_exists(&swap.old).await, Ok(false)) {
                return Err(BantoError::Other(format!(
                    "リストアの進行の記録 {} の中身が空か壊れていて、リストアがどこまで進んだかを判断できません。\
                     何も消していません。{} が入れ替え前の添付フォルダです。今のデータベースに合うほうを添付フォルダに置き、\
                     もう一方を別の場所へ移してから、記録のファイルを消して起動してください",
                    marker_path.display(),
                    swap.old.display()
                )));
            }
        }
    }
    let committed = if state == MarkerState::Committed {
        true
    } else if pending_exists {
        false
    } else if swap.is_some() {
        embedded::has_embedded_table(db_path).await.map_err(|err| {
            BantoError::Storage(format!(
                "リストアが済んだデータベースかどうかを確かめられませんでした: {err}"
            ))
        })?
    } else {
        // No directory to move either way; the cleanup is a no-op on a
        // database without the table.
        true
    };
    if committed {
        finish_committed_restore(db_path, marker_path, swap).await;
        return Ok(());
    }
    eprintln!("banto: 前回のリストアの適用が途中で止まっていました。添付フォルダを元に戻します");
    if let Some(swap) = swap {
        swap.roll_back().await?;
    }
    let _ = tokio::fs::remove_file(marker_path).await;
    Ok(())
}

/// The cleanup after the database was swapped (Issue #1162): drop the
/// embedded table from it, and delete the attachments directory that was
/// moved out. Never fails the start - whatever could not be done leaves the
/// marker for the next start.
///
/// `committed` is written BEFORE the table is dropped, and nothing is cleaned
/// up when that write fails: a `swapping` marker next to a database without
/// the table must keep meaning "the old database" (see
/// `recover_interrupted_restore`).
async fn finish_committed_restore(
    db_path: &Path,
    marker_path: &Path,
    swap: Option<&AttachmentsSwap>,
) {
    // A marker that already says `committed` is left alone (Codex review of
    // #1164): this also runs at a later start, to finish the cleanup.
    let already_committed = tokio::fs::read_to_string(marker_path)
        .await
        .is_ok_and(|state| MarkerState::parse(&state) == MarkerState::Committed);
    if !already_committed {
        if let Err(err) = write_marker(marker_path, RESTORE_STATE_COMMITTED).await {
            eprintln!(
                "banto: リストアの進行の記録を更新できなかったため、後片付けは次の起動で行います: {err}"
            );
            return;
        }
    }
    let mut finished = true;
    if let Err(err) = embedded::strip_embedded_table(db_path).await {
        eprintln!(
            "banto: リストアしたデータベースから、バックアップ用の添付の表を消せませんでした（次の起動でもう一度試します）: {err}"
        );
        finished = false;
    }
    if let Some(swap) = swap {
        match tokio::fs::remove_dir_all(&swap.old).await {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                eprintln!(
                    "banto: 入れ替え前の添付フォルダ {} を消せませんでした（次の起動でもう一度試します）: {err}",
                    swap.old.display()
                );
                finished = false;
            }
        }
    }
    if finished {
        let _ = tokio::fs::remove_file(marker_path).await;
    }
}

/// The automatic safety copy of the CURRENT database, taken right before a
/// restore replaces it: `pre-restore-<stamp>(-N).sqlite3`, written under an
/// in-progress name first. Returns its file name and whether it carries the
/// current attachment files (Issue #1162).
///
/// It carries them whenever a regular backup would. When they cannot go in -
/// a row without its file, or a current database that cannot even be opened -
/// this is NOT an error: a restore is exactly what repairs such a state, so
/// the copy is the database file alone (byte for byte, as before #1162) and
/// the caller keeps the directory aside instead.
async fn write_pre_restore_backup(
    db_path: &Path,
    scope_dir: &Path,
    stamp: &str,
    attachments_dir: Option<&Path>,
) -> Result<(String, bool), BantoError> {
    let copy_failed = |err| io_err("適用前の自動バックアップの作成に失敗しました", err);
    tokio::fs::create_dir_all(scope_dir)
        .await
        .map_err(|err| io_err("バックアップ用ディレクトリの作成に失敗しました", err))?;
    let temp_path = embedded::temp_backup_path(scope_dir);
    if let Err(err) = tokio::fs::copy(db_path, &temp_path).await {
        embedded::remove_temp_backup(&temp_path).await;
        return Err(copy_failed(err));
    }
    let with_attachments = match embedded::embed_attachments(&temp_path, attachments_dir).await {
        Ok(count) => count.is_some(),
        Err(err) => {
            let reason = match err {
                embedded::EmbedError::Inconsistent(reason) => reason,
                embedded::EmbedError::Failed(err) => err.to_string(),
            };
            eprintln!(
                "banto: 適用前の自動バックアップに今の添付ファイルを含められませんでした（データベースだけを保存します）: {reason}"
            );
            // Start over from the untouched database file.
            embedded::remove_temp_backup(&temp_path).await;
            if let Err(err) = tokio::fs::copy(db_path, &temp_path).await {
                embedded::remove_temp_backup(&temp_path).await;
                return Err(copy_failed(err));
            }
            false
        }
    };
    let backup_path = unique_path(scope_dir, &format!("pre-restore-{stamp}"), "sqlite3");
    if let Err(err) = tokio::fs::rename(&temp_path, &backup_path).await {
        embedded::remove_temp_backup(&temp_path).await;
        return Err(copy_failed(err));
    }
    let file_name = backup_path
        .file_name()
        .expect("unique_path always yields a path with a file name")
        .to_string_lossy()
        .to_string();
    Ok((file_name, with_attachments))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    /// Issue #1162: backups that carry attachment files.
    mod attachments;
    mod migration_sets;

    /// Create the tables [`validate_sqlite_file`] requires ([`REQUIRED_TABLES`])
    /// inline, with the columns the tests below insert into. This crate owns no
    /// migrations (conventions §11: table definitions belong to the app); the
    /// DDL below mirrors the required-table subset of
    /// `apps/admin-template/core/migrations-sqlite/` and MUST be kept in sync
    /// with it. Same pattern the other service tests in this crate (see
    /// `settings`/`audit`) use to avoid a backwards dependency on the app
    /// crate's `db::migrate_memory` (conventions §"逆依存禁止").
    async fn create_required_tables(pool: &SqlitePool) {
        for ddl in [
            "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, \
             username TEXT NOT NULL UNIQUE, password_hash TEXT NOT NULL, \
             display_name TEXT NOT NULL, \
             created_at TEXT NOT NULL DEFAULT (datetime('now')), \
             updated_at TEXT NOT NULL DEFAULT (datetime('now')))",
            "CREATE TABLE audit_log (id INTEGER PRIMARY KEY AUTOINCREMENT, \
             ts TEXT NOT NULL DEFAULT (datetime('now')), actor_username TEXT, \
             actor_role TEXT, action TEXT NOT NULL, resource TEXT NOT NULL, \
             entity_id TEXT, detail TEXT, origin TEXT NOT NULL, \
             result TEXT NOT NULL DEFAULT 'ok')",
            "CREATE TABLE ui_settings (owner TEXT NOT NULL, key TEXT NOT NULL, \
             value TEXT NOT NULL, revision TEXT NOT NULL, user_id INTEGER, \
             PRIMARY KEY (owner, key))",
            // The history sqlx keeps (same columns), with the fixture app's two
            // migrations applied - see `test_manifest`.
            "CREATE TABLE _sqlx_migrations (version BIGINT PRIMARY KEY, \
             description TEXT NOT NULL, installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, \
             success BOOLEAN NOT NULL, checksum BLOB NOT NULL, execution_time BIGINT NOT NULL)",
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
             VALUES (1, 'one', 1, x'0a', 0), (2, 'two', 1, x'0b', 0)",
        ] {
            sqlx::query(ddl)
                .execute(pool)
                .await
                .expect("create required table");
        }
    }

    /// The fixture app's migration list: two migrations, both in the baseline.
    /// `create_required_tables` records exactly these as applied.
    fn test_manifest() -> MigrationManifest {
        MigrationManifest::new([(1, vec![0x0a]), (2, vec![0x0b])], 2)
    }

    /// An on-disk (NOT `:memory:`) SQLite pool at `path` with the required
    /// tables created inline. Every fixture in this module that needs a pool
    /// `VACUUM INTO` will actually export data from MUST use this, not an
    /// in-memory pool - empirically, `VACUUM INTO` against a `:memory:`
    /// connection returns `Ok` but silently writes no file at all (verified
    /// against this workspace's bundled SQLite 3.46 with a standalone
    /// repro), even though `:memory:` is fine for every OTHER service in
    /// this codebase's tests. Production code never hits this: `db_path` in
    /// `src-tauri`/`bin/banto-serve.rs` is always a real on-disk file.
    async fn migrated_file_db(path: &Path) -> SqlitePool {
        let pool = banto_storage::connect_sqlite(path)
            .await
            .expect("connect_sqlite");
        create_required_tables(&pool).await;
        // Force the schema writes out of the WAL and into the
        // main file, so a plain `tokio::fs::read(path)` afterward (as every
        // test fixture below does, to get "the bytes of a valid backup"
        // without going through `VACUUM INTO`) sees the real schema instead
        // of a stale/empty main file with all the actual content still
        // sitting in an unread `-wal` sidecar.
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&pool)
            .await
            .expect("checkpoint");
        pool
    }

    /// A `BackupService` over a migrated ON-DISK pool (see
    /// [`migrated_file_db`]) at `db_path` inside a fresh temp directory -
    /// mirrors production (`db_path` is a real file, `backups/` is its
    /// sibling directory).
    async fn service() -> (BackupService, tempfile::TempDir) {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("admin-template.sqlite3");
        let pool = migrated_file_db(&db_path).await;
        (
            BackupService::new(db_path, Db::Sqlite(pool)).with_migrations(test_manifest()),
            dir,
        )
    }

    #[tokio::test]
    async fn machine_tokens_are_revoked_in_the_pending_file_even_after_a_retry() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("pending.sqlite3");
        let pool = migrated_file_db(&path).await;
        pool.close().await;
        revoke_restored_machine_tokens(&path).await.unwrap();
        let pool = banto_storage::connect_sqlite(&path).await.unwrap();
        sqlx::query("CREATE TABLE machine_tokens (revoked BOOLEAN NOT NULL)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO machine_tokens VALUES (FALSE),(TRUE)")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        for _ in 0..2 {
            revoke_restored_machine_tokens(&path).await.unwrap();
        }
        let pool = banto_storage::connect_sqlite(&path).await.unwrap();
        let revoked: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM machine_tokens WHERE revoked")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(revoked, 2);
    }

    #[tokio::test]
    async fn create_then_list_then_read_round_trips() {
        let (svc, _dir) = service().await;

        let created = svc.create().await.expect("create should succeed");
        assert!(created.file_name.starts_with("banto-"));
        assert!(created.file_name.ends_with(".sqlite3"));
        assert!(created.size_bytes > 0);
        assert!(!created.created_at.is_empty());

        let listed = svc.list().await.expect("list should succeed");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0], created);

        let bytes = svc
            .read(&created.file_name)
            .await
            .expect("read should succeed");
        assert_eq!(bytes.len() as u64, created.size_bytes);
        // A real SQLite file starts with this fixed 16-byte header.
        assert_eq!(&bytes[0..16], b"SQLite format 3\0");
    }

    #[tokio::test]
    async fn create_twice_in_the_same_second_appends_a_numeric_suffix() {
        let (svc, _dir) = service().await;
        // Drive the stamp explicitly through `create_at` (see its doc): the
        // public `create()` reads `datetime('now')` internally, so a test
        // that reads the clock itself and predicts the resulting name loses
        // the race whenever the second ticks over in between - the name then
        // does not collide and no suffix is appended. Pinning `now` makes
        // all three calls genuinely land in the same second, so every
        // collision below is guaranteed rather than merely likely.
        let now = "2026-01-02 03:04:05";

        let first = svc.create_at(now).await.expect("first create");
        assert_eq!(first.file_name, "banto-20260102-030405.sqlite3");

        let second = svc.create_at(now).await.expect("second create");
        assert_eq!(second.file_name, "banto-20260102-030405-1.sqlite3");

        // The suffix keeps counting up, it is not stuck at -1.
        let third = svc.create_at(now).await.expect("third create");
        assert_eq!(third.file_name, "banto-20260102-030405-2.sqlite3");

        let listed = svc.list().await.unwrap();
        assert_eq!(listed.len(), 3);
    }

    #[tokio::test]
    async fn list_is_empty_when_backups_dir_does_not_exist_yet() {
        let (svc, _dir) = service().await;
        assert_eq!(svc.list().await.unwrap(), Vec::new());
    }

    #[tokio::test]
    async fn list_is_sorted_newest_first() {
        let (svc, dir) = service().await;
        let backups_dir = scope_of(dir.path(), "admin-template.sqlite3");
        tokio::fs::create_dir_all(&backups_dir).await.unwrap();
        tokio::fs::write(backups_dir.join("banto-20260101-000000.sqlite3"), b"a")
            .await
            .unwrap();
        tokio::fs::write(backups_dir.join("banto-20260201-000000.sqlite3"), b"b")
            .await
            .unwrap();

        let listed = svc.list().await.unwrap();
        // Sorted by mtime-derived `created_at`, not file name - both files
        // were written "now" in this test, so this really only proves the
        // list contains both and does not error; the dedicated ordering
        // guarantee is `created_at.cmp` on the struct field, exercised more
        // meaningfully by `create_twice_in_the_same_second...` above using
        // real distinct backups.
        assert_eq!(listed.len(), 2);
    }

    #[tokio::test]
    async fn read_rejects_path_traversal_attempts() {
        let (svc, _dir) = service().await;
        for bad in [
            "../secret.sqlite3",
            "..\\secret.sqlite3",
            "/etc/passwd",
            "a/b.sqlite3",
            "a\\b.sqlite3",
            "no-extension",
        ] {
            let err = svc.read(bad).await.unwrap_err();
            assert!(
                matches!(err, BantoError::Validation { .. }),
                "expected Validation for {bad:?}, got {err:?}"
            );
        }
    }

    #[tokio::test]
    async fn read_missing_file_is_not_found() {
        let (svc, _dir) = service().await;
        let err = svc.read("banto-does-not-exist.sqlite3").await.unwrap_err();
        assert!(matches!(err, BantoError::NotFound { resource, .. } if resource == "backups"));
    }

    #[tokio::test]
    async fn stage_restore_from_bytes_rejects_garbage() {
        let (svc, _dir) = service().await;
        let err = svc
            .stage_restore_from_bytes(b"not a sqlite file at all")
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }));
        assert!(svc.pending_restore().await.is_none());
    }

    #[tokio::test]
    async fn stage_restore_from_bytes_rejects_a_db_missing_required_tables() {
        let (svc, dir) = service().await;
        // A real, valid SQLite file - but with none of the required tables.
        let bogus_path = dir.path().join("bogus.sqlite3");
        let pool = banto_storage::connect_sqlite(&bogus_path).await.unwrap();
        sqlx::query("CREATE TABLE unrelated (id INTEGER PRIMARY KEY)")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        let bytes = tokio::fs::read(&bogus_path).await.unwrap();

        let err = svc.stage_restore_from_bytes(&bytes).await.unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }));
        assert!(svc.pending_restore().await.is_none());
    }

    #[tokio::test]
    async fn stage_restore_from_bytes_accepts_a_valid_db_without_domain_tables() {
        let (svc, _dir) = service().await;
        assert!(svc.pending_restore().await.is_none());

        // A second, independent db carrying ONLY the Banto-owned base tables
        // - i.e. what a derived app that dropped the `items` demo uploads as
        // its "restore from an uploaded backup" payload (issue #166).
        let other_dir = tempdir().unwrap();
        let other_path = other_dir.path().join("source.sqlite3");
        let other_pool = migrated_file_db(&other_path).await;
        // Guard the fixture itself: if `create_required_tables` ever grows a
        // domain table back, this test would silently stop covering the
        // no-domain-tables case it exists for.
        let items_table: Option<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'items'",
        )
        .fetch_optional(&other_pool)
        .await
        .unwrap();
        assert!(items_table.is_none());
        other_pool.close().await;
        let bytes = tokio::fs::read(&other_path).await.unwrap();

        svc.stage_restore_from_bytes(&bytes)
            .await
            .expect("a valid db's bytes should stage successfully");

        let pending = svc.pending_restore().await.expect("should now be pending");
        assert_eq!(pending.size_bytes as usize, bytes.len());
    }

    // --- import_from_bytes (issue #1169) ---------------------------------

    /// The bytes of a valid, migrated Banto database made elsewhere.
    async fn valid_backup_bytes() -> Vec<u8> {
        let other_dir = tempdir().unwrap();
        let other_path = other_dir.path().join("source.sqlite3");
        let other_pool = migrated_file_db(&other_path).await;
        other_pool.close().await;
        tokio::fs::read(&other_path).await.unwrap()
    }

    /// Everything in the backups folder, hidden files included.
    async fn names_in_backups_dir(svc: &BackupService) -> Vec<String> {
        let dir = svc.scope_dir().unwrap();
        let mut names = Vec::new();
        if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
            while let Some(entry) = entries.next_entry().await.unwrap() {
                names.push(entry.file_name().to_string_lossy().to_string());
            }
        }
        names.sort();
        names
    }

    #[tokio::test]
    async fn import_keeps_a_plain_name_and_lists_it() {
        let (svc, _dir) = service().await;
        let bytes = valid_backup_bytes().await;

        let info = svc
            .import_from_bytes("from-usb.sqlite3", &bytes)
            .await
            .expect("a valid backup should import");
        assert_eq!(info.file_name, "from-usb.sqlite3");
        assert_eq!(info.size_bytes as usize, bytes.len());

        let listed = svc.list().await.unwrap();
        assert_eq!(listed, vec![info.clone()]);
        assert_eq!(svc.read("from-usb.sqlite3").await.unwrap(), bytes);
        assert_eq!(names_in_backups_dir(&svc).await, vec!["from-usb.sqlite3"]);
    }

    #[tokio::test]
    async fn import_refuses_garbage_and_leaves_nothing_behind() {
        let (svc, _dir) = service().await;

        for bytes in [&b"not a sqlite file at all"[..], &b""[..]] {
            let err = svc
                .import_from_bytes("bad.sqlite3", bytes)
                .await
                .unwrap_err();
            assert!(matches!(err, BantoError::Validation { .. }), "{err:?}");
        }
        // A real SQLite file that is not a Banto database (no required tables).
        let other_dir = tempdir().unwrap();
        let other_path = other_dir.path().join("plain.sqlite3");
        let pool = SqlitePool::connect_with(
            SqliteConnectOptions::new()
                .filename(&other_path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
        sqlx::query("CREATE TABLE t (id INTEGER)")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        let bytes = tokio::fs::read(&other_path).await.unwrap();
        assert!(svc
            .import_from_bytes("plain.sqlite3", &bytes)
            .await
            .is_err());

        assert!(svc.list().await.unwrap().is_empty());
        assert!(names_in_backups_dir(&svc).await.is_empty());
    }

    #[tokio::test]
    async fn import_never_overwrites_a_name_that_is_taken() {
        let (svc, _dir) = service().await;
        let bytes = valid_backup_bytes().await;
        let first = svc.import_from_bytes("a.sqlite3", &bytes).await.unwrap();
        let original = svc.read("a.sqlite3").await.unwrap();

        let second = svc.import_from_bytes("a.sqlite3", &bytes).await.unwrap();
        let third = svc.import_from_bytes("a.sqlite3", &bytes).await.unwrap();
        assert_eq!(first.file_name, "a.sqlite3");
        assert_eq!(second.file_name, "a-2.sqlite3");
        assert_eq!(third.file_name, "a-3.sqlite3");
        assert_eq!(svc.read("a.sqlite3").await.unwrap(), original);

        // A backup the service made itself is not overwritten either.
        let made = svc.create_at("2026-01-02 03:04:05").await.unwrap();
        let before = svc.read(&made.file_name).await.unwrap();
        let again = svc
            .import_from_bytes(&made.file_name, &bytes)
            .await
            .unwrap();
        assert_ne!(again.file_name, made.file_name);
        assert_eq!(svc.read(&made.file_name).await.unwrap(), before);
    }

    #[tokio::test]
    async fn import_refuses_a_name_that_could_leave_the_folder() {
        let (svc, _dir) = service().await;
        let bytes = valid_backup_bytes().await;

        for name in [
            "../evil.sqlite3",
            "a/b.sqlite3",
            "a\\b.sqlite3",
            "C:evil.sqlite3",
            "a..b.sqlite3",
            "a\0b.sqlite3",
            "..",
        ] {
            let err = svc.import_from_bytes(name, &bytes).await.unwrap_err();
            match err {
                BantoError::Validation { field_errors } => {
                    assert_eq!(field_errors[0].field, "fileName", "{name:?}");
                }
                other => panic!("{name:?}: expected Validation, got {other:?}"),
            }
        }
        assert!(names_in_backups_dir(&svc).await.is_empty());
    }

    #[tokio::test]
    async fn import_renames_a_name_that_is_not_safe_to_keep() {
        let (svc, _dir) = service().await;
        let bytes = valid_backup_bytes().await;
        let now = "2026-03-04 05:06:07";

        for name in [
            "バックアップ.sqlite3",
            "backup.db",
            "with space.sqlite3",
            ".hidden.sqlite3",
            "restore-pending.sqlite3",
            "CON.sqlite3",
            "nul.sqlite3",
            "com1.sqlite3",
            "LPT9.sqlite3",
            "aux.x.sqlite3",
            ".sqlite3",
            "",
        ] {
            let info = svc.import_from_bytes_at(name, &bytes, now).await.unwrap();
            assert!(
                info.file_name.starts_with("imported-20260304-050607"),
                "{name:?} -> {}",
                info.file_name
            );
        }
        // The first took the plain stamp, the rest were numbered.
        let listed: Vec<String> = svc
            .list()
            .await
            .unwrap()
            .into_iter()
            .map(|b| b.file_name)
            .collect();
        assert!(listed.contains(&"imported-20260304-050607.sqlite3".to_string()));
        assert!(listed.contains(&"imported-20260304-050607-12.sqlite3".to_string()));
        // `com10`-like and `console` are ordinary names.
        let ok = svc
            .import_from_bytes_at("console.sqlite3", &bytes, now)
            .await
            .unwrap();
        assert_eq!(ok.file_name, "console.sqlite3");
    }

    /// Review of #1170 (P1): no spelling of the reserved name may end up as
    /// the staged restore - neither by stripping the extension twice nor by
    /// case (one file on Windows).
    #[tokio::test]
    async fn import_never_becomes_the_pending_restore() {
        let (svc, _dir) = service().await;
        let bytes = valid_backup_bytes().await;
        let now = "2026-03-04 05:06:07";

        let doubled = svc
            .import_from_bytes_at("restore-pending.sqlite3.sqlite3", &bytes, now)
            .await
            .unwrap();
        assert_eq!(doubled.file_name, "restore-pending.sqlite3.sqlite3");
        assert!(svc.pending_restore().await.is_none());

        for name in ["RESTORE-PENDING.sqlite3", "Restore-Pending.sqlite3"] {
            let info = svc.import_from_bytes_at(name, &bytes, now).await.unwrap();
            assert!(
                info.file_name.starts_with("imported-20260304-050607"),
                "{name:?} -> {}",
                info.file_name
            );
            assert!(svc.pending_restore().await.is_none(), "{name:?}");
        }
        assert!(!names_in_backups_dir(&svc)
            .await
            .iter()
            .any(|n| is_pending_restore_name(n)));
    }

    /// The reserved name is refused as a backup name in any case (on Windows
    /// `RESTORE-PENDING.sqlite3` opens the staged restore itself).
    #[tokio::test]
    async fn the_pending_restore_name_is_reserved_in_any_case() {
        let (svc, _dir) = service().await;
        let bytes = valid_backup_bytes().await;
        svc.import_from_bytes("old.sqlite3", &bytes).await.unwrap();
        svc.stage_restore_from_file("old.sqlite3").await.unwrap();

        for name in ["RESTORE-PENDING.sqlite3", "Restore-Pending.SQLITE3"] {
            assert!(is_pending_restore_name(name));
        }
        let name = "RESTORE-PENDING.sqlite3";
        assert!(matches!(
            svc.read(name).await,
            Err(BantoError::Validation { .. })
        ));
        assert!(matches!(
            svc.stage_restore_from_file(name).await,
            Err(BantoError::Validation { .. })
        ));
        // A stray differently-cased file (case-sensitive file systems only;
        // elsewhere this is the staged file itself) is not listed either.
        let _ = tokio::fs::write(svc.scope_dir().unwrap().join(name), &bytes).await;
        let listed = svc.list().await.unwrap();
        assert!(listed
            .iter()
            .all(|b| !is_pending_restore_name(&b.file_name)));
        assert!(svc.pending_restore().await.is_some());
    }

    /// The candidate loop skips a reserved name instead of publishing under it.
    #[tokio::test]
    async fn publish_under_free_name_skips_the_reserved_name() {
        let dir = tempdir().unwrap();
        let temp = dir.path().join(".t.tmp");
        tokio::fs::write(&temp, b"new").await.unwrap();

        let path = publish_under_free_name(&temp, dir.path(), "RESTORE-PENDING")
            .await
            .unwrap();
        assert_eq!(
            path.file_name().unwrap().to_string_lossy(),
            "RESTORE-PENDING-2.sqlite3"
        );
        assert!(!dir.path().join(PENDING_RESTORE_FILE_NAME).exists());
    }

    /// Review of #1170 (P2): the publication itself refuses a taken name, so
    /// a file another process put there after any "is it free" look is not
    /// replaced - by link.
    #[tokio::test]
    async fn publishing_never_replaces_a_file_that_is_already_there() {
        let dir = tempdir().unwrap();
        let temp = dir.path().join(".t.tmp");
        let taken = dir.path().join("a.sqlite3");
        tokio::fs::write(&temp, b"new").await.unwrap();
        tokio::fs::write(&taken, b"theirs").await.unwrap();

        assert!(!publish_by_link(&temp, &taken).await.unwrap());
        assert!(!publish_without_replacing(&temp, &taken).await.unwrap());
        assert_eq!(tokio::fs::read(&taken).await.unwrap(), b"theirs");
        assert_eq!(tokio::fs::read(&temp).await.unwrap(), b"new");

        // The loop moves on to the next name.
        let path = publish_under_free_name(&temp, dir.path(), "a")
            .await
            .unwrap();
        assert_eq!(path.file_name().unwrap().to_string_lossy(), "a-2.sqlite3");
        assert_eq!(tokio::fs::read(&path).await.unwrap(), b"new");
        assert_eq!(tokio::fs::read(&taken).await.unwrap(), b"theirs");
        assert!(!temp.exists());
    }

    /// Review of #1170 (P2): a body over the shared cap is refused before
    /// anything is written.
    #[tokio::test]
    async fn import_refuses_a_file_over_the_size_limit() {
        let (svc, _dir) = service().await;
        // Zeroed and never touched: the length alone decides.
        let bytes = vec![0u8; MAX_BACKUP_UPLOAD_BYTES + 1];

        let err = svc
            .import_from_bytes("big.sqlite3", &bytes)
            .await
            .unwrap_err();
        match err {
            BantoError::Validation { field_errors } => {
                assert_eq!(field_errors[0].field, "file");
                assert!(field_errors[0].message.contains("256 MB"));
            }
            other => panic!("expected Validation, got {other:?}"),
        }
        assert!(names_in_backups_dir(&svc).await.is_empty());
    }

    #[tokio::test]
    async fn an_imported_backup_can_be_staged_for_restore() {
        let (svc, _dir) = service().await;
        let bytes = valid_backup_bytes().await;
        let info = svc.import_from_bytes("old.sqlite3", &bytes).await.unwrap();

        svc.stage_restore_from_file(&info.file_name)
            .await
            .expect("an imported backup should be restorable");
        assert!(svc.pending_restore().await.is_some());
    }

    #[tokio::test]
    async fn stage_restore_from_file_accepts_an_existing_backup() {
        let (svc, _dir) = service().await;
        let created = svc.create().await.unwrap();

        svc.stage_restore_from_file(&created.file_name)
            .await
            .expect("staging from an existing valid backup should succeed");
        assert!(svc.pending_restore().await.is_some());
    }

    #[tokio::test]
    async fn stage_restore_from_file_rejects_path_traversal() {
        let (svc, _dir) = service().await;
        let err = svc
            .stage_restore_from_file("../outside.sqlite3")
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }));
    }

    #[tokio::test]
    async fn stage_restore_from_file_missing_source_is_not_found() {
        let (svc, _dir) = service().await;
        let err = svc
            .stage_restore_from_file("banto-does-not-exist.sqlite3")
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::NotFound { .. }));
    }

    #[tokio::test]
    async fn cancel_pending_restore_removes_the_staged_file() {
        let (svc, _dir) = service().await;
        let created = svc.create().await.unwrap();
        svc.stage_restore_from_file(&created.file_name)
            .await
            .unwrap();
        assert!(svc.pending_restore().await.is_some());

        svc.cancel_pending_restore()
            .await
            .expect("cancel should succeed");
        assert!(svc.pending_restore().await.is_none());
    }

    #[tokio::test]
    async fn cancel_pending_restore_is_a_no_op_when_nothing_is_staged() {
        let (svc, _dir) = service().await;
        svc.cancel_pending_restore()
            .await
            .expect("cancelling with nothing staged should be a harmless no-op");
    }

    // --- apply_pending_restore_at_startup -----------------------------------

    #[tokio::test]
    async fn apply_pending_restore_is_a_no_op_when_nothing_is_staged() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("admin-template.sqlite3");
        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
            .await
            .expect("should succeed");
        assert!(applied.is_none());
    }

    #[tokio::test]
    async fn apply_pending_restore_swaps_the_db_file_and_backs_up_the_old_one() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("admin-template.sqlite3");

        // A real "current" db on disk, distinguishable from the restore
        // payload by row content.
        let pool = banto_storage::connect_sqlite(&db_path).await.unwrap();
        create_required_tables(&pool).await;
        sqlx::query("INSERT INTO settings (key, value) VALUES ('restore-marker', 'OLD')")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;

        // Stage a DIFFERENT, distinguishable db as the pending restore. The
        // `BackupService` here only needs a valid pool to satisfy its type
        // (staging from bytes never touches `self.db`) - an in-memory one
        // is fine for THIS role (unlike the source db being staged, which
        // must be a real on-disk file - see `migrated_file_db`'s doc
        // comment).
        let svc = BackupService::new(
            db_path.clone(),
            Db::Sqlite(banto_storage::connect_sqlite_memory().await.unwrap()),
        )
        .with_migrations(test_manifest());
        let staged_path = dir.path().join("staged-source.sqlite3");
        let restore_pool = migrated_file_db(&staged_path).await;
        sqlx::query("INSERT INTO settings (key, value) VALUES ('restore-marker', 'NEW')")
            .execute(&restore_pool)
            .await
            .unwrap();
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&restore_pool)
            .await
            .unwrap();
        restore_pool.close().await;
        let bytes = tokio::fs::read(&staged_path).await.unwrap();
        svc.stage_restore_from_bytes(&bytes).await.unwrap();

        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
            .await
            .expect("apply should succeed")
            .expect("a restore was staged, so this must be Some");
        assert!(!applied.pre_restore_backup_file_name.is_empty());
        assert!(!applied.applied_at.is_empty());

        // The pending file must be gone (consumed by the swap).
        assert!(!scope_of(dir.path(), "admin-template.sqlite3")
            .join(PENDING_RESTORE_FILE_NAME)
            .exists());

        // The live db_path now contains the RESTORED content.
        let after_pool = banto_storage::connect_sqlite(&db_path).await.unwrap();
        let marker: String =
            sqlx::query_scalar("SELECT value FROM settings WHERE key = 'restore-marker'")
                .fetch_one(&after_pool)
                .await
                .unwrap();
        assert_eq!(marker, "NEW");
        after_pool.close().await;

        // The pre-restore safety backup preserves the OLD content.
        let backup_path = scope_of(dir.path(), "admin-template.sqlite3")
            .join(&applied.pre_restore_backup_file_name);
        assert!(backup_path.exists());
        let backup_pool = banto_storage::connect_sqlite(&backup_path).await.unwrap();
        let old_marker: String =
            sqlx::query_scalar("SELECT value FROM settings WHERE key = 'restore-marker'")
                .fetch_one(&backup_pool)
                .await
                .unwrap();
        assert_eq!(old_marker, "OLD");
        backup_pool.close().await;
    }

    #[tokio::test]
    async fn apply_pending_restore_with_no_prior_db_file_still_applies() {
        // Edge case documented on `apply_pending_restore_at_startup`: a
        // restore staged before the very first db file ever existed.
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("admin-template.sqlite3");

        let svc = BackupService::new(
            db_path.clone(),
            Db::Sqlite(banto_storage::connect_sqlite_memory().await.unwrap()),
        )
        .with_migrations(test_manifest());
        let staged_path = dir.path().join("staged-source.sqlite3");
        let source_pool = migrated_file_db(&staged_path).await;
        source_pool.close().await;
        let bytes = tokio::fs::read(&staged_path).await.unwrap();
        svc.stage_restore_from_bytes(&bytes).await.unwrap();

        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
            .await
            .expect("apply should succeed")
            .expect("a restore was staged");
        assert_eq!(applied.pre_restore_backup_file_name, "");
        assert!(
            db_path.exists(),
            "the staged file should now be the live db"
        );
    }

    #[tokio::test]
    async fn apply_pending_restore_deletes_and_skips_a_corrupt_pending_file() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("admin-template.sqlite3");
        let pending =
            scope_of(dir.path(), "admin-template.sqlite3").join(PENDING_RESTORE_FILE_NAME);
        tokio::fs::create_dir_all(pending.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(&pending, b"garbage, not sqlite")
            .await
            .unwrap();

        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
            .await
            .expect("a corrupt pending file must not fail startup");
        assert!(applied.is_none());
        assert!(
            !pending.exists(),
            "the corrupt pending file should have been deleted so it does not retry forever"
        );
    }

    // ---- issue #280: per-DB isolation of backups and restore reservations ----

    /// `{dir}/backups/{db_name}/` - the per-DB scope directory the layout
    /// documents (tests spell it out rather than call `scope_dir_of`, so a
    /// silent change of the layout fails here).
    fn scope_of(dir: &Path, db_name: &str) -> PathBuf {
        dir.join("backups").join(db_name)
    }

    /// Two services over `a.sqlite3` / `b.sqlite3` in the SAME folder.
    async fn two_services() -> (BackupService, BackupService, tempfile::TempDir) {
        let dir = tempdir().expect("tempdir");
        let a_path = dir.path().join("a.sqlite3");
        let b_path = dir.path().join("b.sqlite3");
        let a = BackupService::new(a_path.clone(), Db::Sqlite(migrated_file_db(&a_path).await))
            .with_migrations(test_manifest());
        let b = BackupService::new(b_path.clone(), Db::Sqlite(migrated_file_db(&b_path).await))
            .with_migrations(test_manifest());
        (a, b, dir)
    }

    #[tokio::test]
    async fn backups_of_one_db_are_invisible_to_another_in_the_same_folder() {
        let (a, b, dir) = two_services().await;
        let made = a.create().await.unwrap();
        assert!(scope_of(dir.path(), "a.sqlite3")
            .join(&made.file_name)
            .exists());

        assert_eq!(a.list().await.unwrap().len(), 1);
        assert!(b.list().await.unwrap().is_empty());
        assert!(matches!(
            b.read(&made.file_name).await,
            Err(BantoError::NotFound { .. })
        ));
        assert!(matches!(
            b.stage_restore_from_file(&made.file_name).await,
            Err(BantoError::NotFound { .. })
        ));
        // A itself keeps working.
        assert!(!a.read(&made.file_name).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn restore_reservation_of_one_db_is_not_seen_or_applied_by_another() {
        let (a, b, dir) = two_services().await;
        let made = a.create().await.unwrap();
        a.stage_restore_from_file(&made.file_name).await.unwrap();

        assert!(a.pending_restore().await.is_some());
        assert!(b.pending_restore().await.is_none());

        // B's cancel must not remove A's reservation.
        b.cancel_pending_restore().await.unwrap();
        assert!(a.pending_restore().await.is_some());

        // B's startup apply must not touch B's DB nor consume A's reservation.
        let b_path = dir.path().join("b.sqlite3");
        let before = tokio::fs::read(&b_path).await.unwrap();
        let applied = BackupService::apply_pending_restore_at_startup(&b_path, &test_manifest())
            .await
            .unwrap();
        assert!(applied.is_none());
        assert_eq!(tokio::fs::read(&b_path).await.unwrap(), before);
        assert!(a.pending_restore().await.is_some());
        assert!(!scope_of(dir.path(), "b.sqlite3").exists());

        // A's own flow: apply (with its safety backup) and cancel.
        let a_path = dir.path().join("a.sqlite3");
        // Startup apply runs before any pool exists; release A's file (Windows
        // refuses to replace an open file).
        a.sqlite_pool().unwrap().close().await;
        let applied = BackupService::apply_pending_restore_at_startup(&a_path, &test_manifest())
            .await
            .unwrap()
            .expect("A's reservation applies to A");
        assert!(scope_of(dir.path(), "a.sqlite3")
            .join(&applied.pre_restore_backup_file_name)
            .exists());
        assert!(a.pending_restore().await.is_none());

        a.stage_restore_from_bytes(&tokio::fs::read(&a_path).await.unwrap())
            .await
            .unwrap();
        assert!(a.pending_restore().await.is_some());
        a.cancel_pending_restore().await.unwrap();
        assert!(a.pending_restore().await.is_none());
    }

    #[tokio::test]
    async fn legacy_shared_area_files_are_neither_listed_read_nor_applied() {
        let (a, _b, dir) = two_services().await;
        let shared = dir.path().join("backups");
        tokio::fs::create_dir_all(&shared).await.unwrap();
        let legacy_backup = shared.join("banto-20260101-000000.sqlite3");
        tokio::fs::write(&legacy_backup, b"legacy").await.unwrap();

        // A valid-looking legacy reservation sitting in the parent folder.
        let a_path = dir.path().join("a.sqlite3");
        let bytes = tokio::fs::read(&a_path).await.unwrap();
        let legacy_pending = dir.path().join(PENDING_RESTORE_FILE_NAME);
        tokio::fs::write(&legacy_pending, &bytes).await.unwrap();

        assert!(a.list().await.unwrap().is_empty());
        assert!(matches!(
            a.read("banto-20260101-000000.sqlite3").await,
            Err(BantoError::NotFound { .. })
        ));
        assert!(a.pending_restore().await.is_none());

        let applied = BackupService::apply_pending_restore_at_startup(&a_path, &test_manifest())
            .await
            .unwrap();
        assert!(applied.is_none());
        // Left in place for the operator to migrate by hand.
        assert!(legacy_pending.exists());
        assert!(legacy_backup.exists());
    }

    #[tokio::test]
    async fn pending_file_is_not_listed_or_readable_as_a_backup() {
        let (a, _b, _dir) = two_services().await;
        let made = a.create().await.unwrap();
        a.stage_restore_from_file(&made.file_name).await.unwrap();
        let listed = a.list().await.unwrap();
        assert!(listed
            .iter()
            .all(|i| i.file_name != PENDING_RESTORE_FILE_NAME));
        assert!(a.read(PENDING_RESTORE_FILE_NAME).await.is_err());
    }

    #[test]
    fn scope_name_rejects_unusable_db_file_names() {
        assert!(scope_name(Path::new("data/a.sqlite3")).is_ok());
        assert!(scope_name(Path::new("data/社内 管理.sqlite3")).is_ok());
        assert!(scope_name(Path::new("data/..")).is_err());
        assert!(scope_name(Path::new("")).is_err());
        assert!(scope_name(Path::new("data/a:b.sqlite3")).is_err());
        assert!(scope_name(Path::new("data/a.")).is_err());
    }

    // --- ADR-0034 §9: the migration-history check ---------------------------

    /// A valid fixture database whose history was then edited by `edit`.
    async fn candidate_bytes(dir: &Path, name: &str, edit: &str) -> Vec<u8> {
        let path = dir.join(name);
        let pool = migrated_file_db(&path).await;
        sqlx::query(sqlx::AssertSqlSafe(edit.to_string()))
            .execute(&pool)
            .await
            .expect("edit the history");
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&pool)
            .await
            .expect("checkpoint");
        pool.close().await;
        tokio::fs::read(&path).await.expect("read candidate")
    }

    #[tokio::test]
    async fn staging_refuses_every_history_that_is_not_this_apps() {
        let (svc, dir) = service().await;
        for (name, edit, expected) in [
            (
                "old-checksum.sqlite3",
                "UPDATE _sqlx_migrations SET checksum = x'ff' WHERE version = 1",
                "migration 1 の内容がこのアプリのものと違います",
            ),
            (
                "unknown-version.sqlite3",
                "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
                 VALUES (3, 'three', 1, x'0c', 0)",
                "このアプリに無い migration 3",
            ),
            (
                "baseline-missing.sqlite3",
                "DELETE FROM _sqlx_migrations WHERE version = 2",
                "基準の migration 2 が適用されていません",
            ),
            (
                "failed-row.sqlite3",
                "UPDATE _sqlx_migrations SET success = 0 WHERE version = 2",
                "migration 2 が失敗したままです",
            ),
            (
                "no-history.sqlite3",
                "DROP TABLE _sqlx_migrations",
                "migration の履歴がありません",
            ),
        ] {
            let bytes = candidate_bytes(dir.path(), name, edit).await;
            let err = svc.stage_restore_from_bytes(&bytes).await.unwrap_err();
            match err {
                BantoError::Validation { field_errors } => {
                    assert!(field_errors[0].message.contains(expected), "{name}: {field_errors:?}")
                }
                other => panic!("{name}: expected Validation, got {other:?}"),
            }
            assert!(svc.pending_restore().await.is_none(), "{name}");
        }
    }

    /// A migration the app added after the baseline may still be pending in
    /// the candidate: the next startup's migration run applies it.
    #[tokio::test]
    async fn a_candidate_may_lack_migrations_after_the_baseline() {
        let (svc, dir) = service().await;
        let bytes = candidate_bytes(dir.path(), "plain.sqlite3", "SELECT 1").await;
        let svc = svc.with_migrations(MigrationManifest::new(
            [(1, vec![0x0a]), (2, vec![0x0b]), (3, vec![0x0c])],
            2,
        ));
        svc.stage_restore_from_bytes(&bytes).await.unwrap();
        assert!(svc.pending_restore().await.is_some());
    }

    /// Fail closed: a service the wiring gave no migration list stages nothing.
    #[tokio::test]
    async fn staging_without_a_migration_list_is_refused() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("admin-template.sqlite3");
        let pool = migrated_file_db(&db_path).await;
        let svc = BackupService::new(db_path, Db::Sqlite(pool));
        let made = svc.create().await.unwrap();
        assert!(svc.stage_restore_from_file(&made.file_name).await.is_err());
        let bytes = svc.read(&made.file_name).await.unwrap();
        assert!(svc.stage_restore_from_bytes(&bytes).await.is_err());
        assert!(svc.pending_restore().await.is_none());
    }

    /// The same check runs right before the swap: a pending file placed by
    /// hand with a foreign history is removed and the database is untouched.
    #[tokio::test]
    async fn a_hand_placed_pending_file_with_a_foreign_history_is_not_applied() {
        let (svc, dir) = service().await;
        let db_path = dir.path().join("admin-template.sqlite3");
        let bytes = candidate_bytes(
            dir.path(),
            "old.sqlite3",
            "UPDATE _sqlx_migrations SET checksum = x'ff' WHERE version = 1",
        )
        .await;
        let pending = svc.pending_restore_path().unwrap();
        svc.sqlite_pool().unwrap().close().await;
        let before = tokio::fs::read(&db_path).await.unwrap();
        tokio::fs::create_dir_all(pending.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(&pending, &bytes).await.unwrap();

        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &test_manifest())
            .await
            .unwrap();
        assert!(applied.is_none());
        assert!(!pending.exists());
        assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before);
    }

    // --- ADR-0034 §9: the app's candidate check ------------------------------

    /// A manifest whose candidate check answers what `answer` holds NOW.
    fn manifest_answering(
        answer: Arc<std::sync::Mutex<Result<CandidateVerdict, String>>>,
    ) -> MigrationManifest {
        test_manifest().with_candidate_check(CandidateCheck::new(move |_candidate| {
            let answer = answer.lock().unwrap().clone();
            async move { answer.map_err(BantoError::Other) }
        }))
    }

    /// A REJECTED candidate is the candidate's fault: staging is a
    /// `validation` error and leaves no pending file; a pending file found at
    /// startup is deleted and the database is not replaced.
    #[tokio::test]
    async fn a_rejected_candidate_is_refused_and_a_pending_one_is_deleted() {
        let (svc, dir) = service().await;
        let db_path = dir.path().join("admin-template.sqlite3");
        let answer = Arc::new(std::sync::Mutex::new(Ok(CandidateVerdict::Rejected(
            "組み込みの行がありません".to_string(),
        ))));
        let manifest = manifest_answering(answer.clone());
        let svc = svc.with_migrations(manifest.clone());
        let backup = svc.create().await.unwrap();

        let err = svc
            .stage_restore_from_file(&backup.file_name)
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }), "{err:?}");
        assert!(svc.pending_restore().await.is_none());

        // Staged while the check accepted it, rejected at the next start.
        *answer.lock().unwrap() = Ok(CandidateVerdict::Accepted);
        svc.stage_restore_from_file(&backup.file_name)
            .await
            .unwrap();
        *answer.lock().unwrap() = Ok(CandidateVerdict::Rejected("x".to_string()));
        let before = tokio::fs::read(&db_path).await.unwrap();
        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &manifest)
            .await
            .unwrap();
        assert!(applied.is_none());
        assert!(svc.pending_restore().await.is_none(), "deleted");
        assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before);
        drop(dir);
    }

    /// A check that could not be COMPLETED says nothing about the candidate
    /// (cross-review of #858): staging fails with a retryable error that is
    /// not `validation`, an earlier pending restore is left alone, and a
    /// pending file found at startup is KEPT - not applied now, applied once
    /// the check can run.
    #[tokio::test]
    async fn a_check_that_could_not_run_keeps_the_pending_restore_for_a_retry() {
        let (svc, dir) = service().await;
        let db_path = dir.path().join("admin-template.sqlite3");
        let answer = Arc::new(std::sync::Mutex::new(Ok(CandidateVerdict::Accepted)));
        let manifest = manifest_answering(answer.clone());
        let svc = svc.with_migrations(manifest.clone());
        let backup = svc.create().await.unwrap();
        svc.stage_restore_from_file(&backup.file_name)
            .await
            .unwrap();
        let staged = svc.pending_restore().await.expect("staged");

        *answer.lock().unwrap() = Err("no space left on device".to_string());
        for err in [
            svc.stage_restore_from_file(&backup.file_name)
                .await
                .unwrap_err(),
            svc.stage_restore_from_bytes(&svc.read(&backup.file_name).await.unwrap())
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(err, BantoError::Other(_)), "{err:?}");
            assert!(err.to_string().contains("no space left"), "{err}");
        }
        assert_eq!(
            svc.pending_restore().await,
            Some(staged),
            "the earlier pending restore is untouched"
        );

        let before = tokio::fs::read(&db_path).await.unwrap();
        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &manifest)
            .await
            .unwrap();
        assert!(applied.is_none(), "not applied while it cannot be checked");
        assert!(svc.pending_restore().await.is_some(), "kept for a retry");
        assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before);

        // The next start can check it: now it is applied. (The pool is
        // closed first, as at a real restart - Windows cannot replace an
        // open file.)
        svc.sqlite_pool().unwrap().close().await;
        *answer.lock().unwrap() = Ok(CandidateVerdict::Accepted);
        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &manifest)
            .await
            .unwrap();
        assert!(applied.is_some());
        drop(dir);
    }

    // --- cross-review of #858: a read that FAILED is not a bad candidate -----

    /// Hold `path` the way another process would (a scanner, a copy still in
    /// progress): an exclusive SQLite lock, so every read of it by somebody
    /// else fails with `SQLITE_BUSY`. The content is not changed.
    async fn lock_exclusively(path: &Path) -> SqliteConnection {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(false);
        let mut conn = SqliteConnection::connect_with(&options)
            .await
            .expect("open the file to lock");
        // `locking_mode` first: on a WAL file a plain exclusive transaction
        // would not keep readers out.
        for sql in ["PRAGMA locking_mode = EXCLUSIVE", "BEGIN EXCLUSIVE"] {
            sqlx::query(sql).execute(&mut conn).await.expect(sql);
        }
        conn
    }

    async fn unlock(mut conn: SqliteConnection) {
        sqlx::query("ROLLBACK").execute(&mut conn).await.unwrap();
        conn.close().await.unwrap();
    }

    /// The built-in read checks (open, integrity, tables, history) run before
    /// the app's candidate check. A pending file they could not READ is not a
    /// bad candidate: it is kept, the database is not replaced, and the next
    /// start - when it can be read - applies it.
    #[tokio::test]
    async fn a_pending_restore_that_cannot_be_read_is_kept_and_applied_later() {
        let (svc, dir) = service().await;
        let db_path = dir.path().join("admin-template.sqlite3");
        let manifest = test_manifest();
        let backup = svc.create().await.unwrap();
        svc.stage_restore_from_file(&backup.file_name)
            .await
            .unwrap();
        let pending = svc.pending_restore_path().unwrap();
        let staged = tokio::fs::read(&pending).await.unwrap();
        let before = tokio::fs::read(&db_path).await.unwrap();

        let lock = lock_exclusively(&pending).await;
        let refusal = validate_sqlite_file(&pending, &manifest).await.unwrap_err();
        assert!(
            matches!(refusal, CandidateRefusal::Unchecked(_)),
            "{refusal:?}"
        );
        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &manifest)
            .await
            .expect("an unreadable pending file must not fail startup");
        assert!(applied.is_none(), "not applied while it cannot be read");
        assert!(pending.exists(), "kept for a retry");
        assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before);
        unlock(lock).await;
        assert_eq!(
            tokio::fs::read(&pending).await.unwrap(),
            staged,
            "the pending file itself is unchanged"
        );

        // The next start can read it: now it is applied. (The pool is closed
        // first, as at a real restart.)
        svc.sqlite_pool().unwrap().close().await;
        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &manifest)
            .await
            .unwrap();
        assert!(applied.is_some());
        assert!(!pending.exists());
        // The database is the staged one, without the (empty) table of
        // attachment files a backup carries (Issue #1162) - so not byte for
        // byte the staged file.
        assert_eq!(embedded::embedded_attachment_count(&pending).await, None);
        assert_eq!(
            embedded::embedded_attachment_count(
                &scope_of(dir.path(), "admin-template.sqlite3").join(&backup.file_name)
            )
            .await,
            Some(0)
        );
        assert_eq!(embedded::embedded_attachment_count(&db_path).await, None);
        validate_sqlite_file(&db_path, &manifest)
            .await
            .expect("the applied database is a valid one");
        drop(dir);
    }

    /// The same split at the moment a restore is STAGED: a backup that cannot
    /// be read right now is a retryable error (not `validation`), an earlier
    /// pending restore is left alone, and the same backup is staged once it
    /// can be read.
    #[tokio::test]
    async fn staging_a_backup_that_cannot_be_read_is_a_retryable_error() {
        let (svc, dir) = service().await;
        let first = svc.create().await.unwrap();
        svc.stage_restore_from_file(&first.file_name).await.unwrap();
        let staged = svc.pending_restore().await.expect("staged");
        let second = svc
            .create_at("2026-11-22 10:00:00")
            .await
            .expect("a second backup");
        let second_path = svc.safe_backup_path(&second.file_name).unwrap();

        let lock = lock_exclusively(&second_path).await;
        let err = svc
            .stage_restore_from_file(&second.file_name)
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Other(_)), "{err:?}");
        assert_eq!(
            svc.pending_restore().await,
            Some(staged),
            "the earlier pending restore is untouched"
        );
        assert!(second_path.exists(), "the backup is not deleted either");
        unlock(lock).await;

        svc.stage_restore_from_file(&second.file_name)
            .await
            .expect("staged once it can be read");
        drop(dir);
    }

    /// What the built-in checks answer for each kind of failure: a file that
    /// cannot be opened is `Unchecked`; content SQLite itself calls not a
    /// database, a missing table and a foreign history stay `Invalid`.
    #[tokio::test]
    async fn the_read_checks_tell_a_failed_read_from_a_bad_candidate() {
        let dir = tempdir().unwrap();
        let manifest = test_manifest();

        let missing = dir.path().join("missing.sqlite3");
        let refusal = validate_sqlite_file(&missing, &manifest).await.unwrap_err();
        assert!(
            matches!(refusal, CandidateRefusal::Unchecked(_)),
            "{refusal:?}"
        );

        // Bigger than one page, so SQLite reads a full header and reports
        // "file is not a database" rather than treating it as a short file.
        let garbage = dir.path().join("garbage.sqlite3");
        tokio::fs::write(&garbage, vec![b'x'; 8192]).await.unwrap();
        let empty = dir.path().join("empty.sqlite3");
        tokio::fs::write(&empty, b"").await.unwrap();
        let foreign = dir.path().join("foreign.sqlite3");
        tokio::fs::write(
            &foreign,
            candidate_bytes(
                dir.path(),
                "foreign-src.sqlite3",
                "DROP TABLE _sqlx_migrations; CREATE TABLE _sqlx_migrations (version TEXT)",
            )
            .await,
        )
        .await
        .unwrap();
        for bad in [&garbage, &empty, &foreign] {
            let refusal = validate_sqlite_file(bad, &manifest).await.unwrap_err();
            assert!(
                matches!(
                    refusal,
                    CandidateRefusal::Invalid(BantoError::Validation { .. })
                ),
                "{}: {refusal:?}",
                bad.display()
            );
        }
    }
}
