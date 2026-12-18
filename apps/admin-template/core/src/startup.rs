//! The checks that stop a startup, and the same checks run on a restore
//! candidate before it is swapped in (ADR-0034 §2/§4/§5/§6/§9).
//!
//! Both entry points - `bin/banto-serve.rs` and `src-tauri`'s `run()` - call
//! [`check`] once the migrations and the first-boot seed have run. A database
//! that fails it is refused with a message that names the cause; nothing is
//! repaired silently.
//!
//! A restore replaces the database file across a restart, so a backup that
//! fails the same checks would leave an app that cannot boot - with the good
//! database already gone. [`sqlite_restore_manifest`] therefore hands the
//! restore validation this module's [`check`] too: it runs when a restore is
//! staged and again right before the swap, and a refused candidate leaves the
//! current database untouched.
//!
//! A PR that adds a startup-stopping condition adds it to [`check`] - one
//! function, so the two places cannot drift (ADR-0034 §9).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use banto_core::BantoError;
use banto_storage::Db;

use crate::backup::{CandidateCheck, CandidateVerdict, MigrationManifest};
use crate::db::{MigrationSet, MIGRATION_SET};
use crate::settings::{
    auth_server_combination_allowed, AuthSettings, ServerSettings, SettingsService,
};
use crate::users::{ReservedUsernames, StartupUsers, UsersService};

/// The account names this app reserves on top of the built-in `admin`
/// (ADR-0034 §4): the fixed identity id of every grant it registers
/// ([`crate::rest::grant_registry`] - the one list both servers issue from).
/// A derived app that adds a grant there reserves its id here without
/// touching this function.
pub fn reserved_usernames(settings: &SettingsService) -> ReservedUsernames {
    ReservedUsernames::new(crate::rest::grant_registry(settings.clone()).identity_ids())
}

/// Which entry point is starting (or would start) on the database. The two
/// stop on different conditions, so the restore check has to know which one
/// will open the candidate (ADR-0034 §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wiring {
    /// The desktop app. It enters no-login mode with the local session, and
    /// its LAN server is optional: a stored combination it may not serve only
    /// skips the server's autostart, it does not stop the app.
    Desktop,
    /// `banto-serve`: it always listens (`BANTO_BIND` / `PORT`, not the
    /// stored `server.enabled`), and has no local session. In no-login mode
    /// it is only useful with public viewing on, so without it the start is
    /// refused (ADR-0034 §6-3).
    ///
    /// `seed_viewer_public`: `BANTO_VIEWER_PUBLIC=1` - this start WRITES
    /// public viewing on ([`seed_viewer_public`]) before it checks. The check
    /// itself only ever reads the stored flag (the one the grant route reads),
    /// so a write that failed cannot make a no-login server listen. The
    /// restore check makes the same write on its working copy.
    Headless { seed_viewer_public: bool },
}

/// What [`check`] read on the way, for the wiring to use afterwards.
#[derive(Debug, Clone)]
pub struct Startup {
    /// The built-in row's id, for `AuthState::with_builtin_admin_id` and the
    /// desktop commands' audit actor.
    ///
    /// `None` when the app's migration set has no `users` table
    /// ([`MigrationSet::has_local_users`], ADR-0042 段 B6c - a joining app):
    /// nothing was read from local accounts, and there is no built-in row.
    /// The audit rows of its no-login session then carry no `actor_id`
    /// (`AuditActor::attribute` takes the id as an `Option`).
    pub users: Option<StartupUsers>,
    /// The stored auth mode. Read strictly: it is what the wiring builds its
    /// starting session and its server's auth mode from.
    pub auth: AuthSettings,
}

/// Where a refusal is shown decides what it can tell the reader to do.
#[derive(Clone, Copy)]
pub(crate) enum Remedy {
    /// A start of the app on its own database: `create-admin` works on it.
    Startup,
    /// A restore candidate (Issue #1177): the file is imported through the
    /// restore, which unpacks the embedded attachments - putting it in place
    /// as a database does not - so `create-admin` is no remedy here. The fix
    /// is on the side that made the backup.
    Restore,
}

impl Remedy {
    /// What a joining app's `banto-serve` says instead of
    /// [`Remedy::first_account`]: it has no accounts of its own to create
    /// (ADR-0042 段 B6c). How login through the issuer is turned on is the
    /// joining app's own procedure, so the message does not name a command.
    fn issuer_login(self) -> &'static str {
        match self {
            Remedy::Startup => {
                "発行元のログインに切り替える（ログイン必須にする）か、閲覧公開を有効にしてから\
                 起動してください"
            }
            Remedy::Restore => {
                "バックアップを作った側で、発行元のログインに切り替える（ログイン必須にする）か、\
                 閲覧公開を有効にして、「今すぐバックアップ」を作り直してから取り込んでください"
            }
        }
    }

    fn first_account(self) -> &'static str {
        match self {
            Remedy::Startup => {
                "banto-serve の create-admin で管理者のアカウントを作ると、\
                 同時にログイン必須になります（アプリとサーバーを止めてから実行してください）"
            }
            Remedy::Restore => {
                "バックアップを作った側（デスクトップ版など）で、先に管理者のアカウントを作って\
                 ログイン必須に切り替え、「今すぐバックアップ」を作り直してから取り込んでください"
            }
        }
    }

    /// Only a start can say "restore a backup" - a restore is already one.
    fn no_admin_tail(self) -> &'static str {
        match self {
            Remedy::Startup => "。バックアップから戻すこともできます",
            Remedy::Restore => "",
        }
    }
}

/// Everything that must hold for this app to start on `db` (read-only).
///
/// The first, second and fourth items read the app's own `users` table. An
/// app whose migration set has none ([`MigrationSet::has_local_users`] is
/// `false` for [`crate::db::MIGRATION_SET`] - a joining app, ADR-0042 段 B6c)
/// skips exactly those three, in BOTH auth modes: its people are the
/// issuer's, so "an administrator can log in" is not a fact of this database.
/// The auth mode's keys and the server's rule are checked for every set.
///
/// - exactly one built-in `admin` row (ADR-0034 §2);
/// - no account named like a reserved name - the built-in `admin` or a
///   grant's fixed id, ignoring case (ADR-0034 §4). Creating one is refused,
///   so this finds only an account that existed before a grant with the same
///   fixed id was added to the app;
/// - the auth mode can be read: `auth.disabled` is `true` / `false`, and in
///   no-login mode `auth.disabled_role` is a known role (ADR-0034 §5). A
///   missing or unreadable key is never replaced by a default;
/// - when login is required, an administrator account that can log in exists
///   (ADR-0034 §6). The app is never put back into no-login mode instead;
/// - for [`Wiring::Headless`]: the server may listen - not "no login, and no
///   public viewing either" (ADR-0034 §6-3). The same rule as the settings
///   save, with `server.enabled` taken as on. Public viewing is the STORED
///   `server.viewer_public`, the value the grant route judges by - never an
///   intention (an environment variable) that may not have been written.
///
/// The settings are read as they are stored, so the caller runs this after
/// the migrations and the first-boot seed (the effective settings).
pub async fn check(db: &Db, wiring: Wiring) -> Result<Startup, BantoError> {
    check_for(db, wiring, Remedy::Startup, MIGRATION_SET).await
}

/// [`check`] for a database of `set`. The app itself only ever passes
/// [`MIGRATION_SET`]; the set is a parameter so a test can check a database
/// of the other set in the same build.
pub(crate) async fn check_for(
    db: &Db,
    wiring: Wiring,
    remedy: Remedy,
    set: MigrationSet,
) -> Result<Startup, BantoError> {
    crate::rest::devices::configured()?;
    let settings = SettingsService::new(db.clone());
    // The local accounts, only for a set that has them: `users` is read
    // through this service and nowhere else in this function.
    let users_service = set.has_local_users().then(|| {
        UsersService::new(db.clone()).with_reserved_usernames(reserved_usernames(&settings))
    });
    let users = match &users_service {
        Some(users_service) => Some(users_service.check_startup().await?),
        None => None,
    };
    let auth = settings.auth_config().await?;
    if let Some(users_service) = &users_service {
        if !auth.disabled && !users_service.has_admin().await? {
            return Err(BantoError::Other(format!(
                "ログイン必須の設定なのに、ログインできる管理者のアカウントがありません。\
                 この DB は直接書き換えられた可能性があります。{}{}",
                remedy.first_account(),
                remedy.no_admin_tail()
            )));
        }
    }
    if let Wiring::Headless { .. } = wiring {
        let viewer_public = settings.server_config().await?.viewer_public;
        if !auth_server_combination_allowed(auth.disabled, true, viewer_public) {
            return Err(BantoError::Other(format!(
                "ログインなしの設定で、閲覧公開も無効です。この状態ではネットワークから誰も使えないので、\
                 待ち受けを始めません。{}",
                if set.has_local_users() {
                    remedy.first_account()
                } else {
                    remedy.issuer_login()
                }
            )));
        }
    }
    Ok(Startup { users, auth })
}

/// `BANTO_VIEWER_PUBLIC=1` (Issue #189): write public viewing on, keeping the
/// other server settings as they are stored (`enabled` / `bind` / `port` -
/// `banto-serve` listens from its environment, and flipping `enabled` here
/// would change what the desktop app does with the same database). One
/// function for the start and for the restore check's working copy, so both
/// judge the same stored value afterwards.
pub async fn seed_viewer_public(settings: &SettingsService) -> Result<(), BantoError> {
    let config = settings.server_config().await?;
    settings
        .set_server_config(&ServerSettings {
            viewer_public: true,
            ..config
        })
        .await
}

/// [`crate::db::sqlite_migration_manifest`] plus [`check`] as the candidate
/// check (ADR-0034 §9): what both entry points pass to
/// `BackupService::with_migrations` and `apply_pending_restore_at_startup`.
/// `wiring` is the entry point that builds the manifest - the one that would
/// start on the restored database - so the desktop app accepts a candidate
/// `banto-serve` refuses (no login, no public viewing).
pub fn sqlite_restore_manifest(wiring: Wiring) -> MigrationManifest {
    crate::db::sqlite_migration_manifest().with_candidate_check(CandidateCheck::new(
        move |candidate| check_restore_candidate(candidate, wiring),
    ))
}

/// Where this database's attachment files live, for backup/restore (Issue
/// #1162): what both entry points pass to `BackupService::with_attachments_dir`
/// and `apply_pending_restore_at_startup_with_attachments`, so a backup
/// carries the files its rows point at and a restore puts them back.
/// `{DB file's parent}/attachments` (attachments-plan §3.3) - the directory
/// `AttachmentsService` is built on. SQLite only: backup/restore refuses a
/// PostgreSQL target.
///
/// `pnpm scaffold` makes this return `None` when it removes the attachments
/// feature: a backup is then the database alone, as before #1162.
pub fn sqlite_attachments_dir(db_path: &Path) -> Option<PathBuf> {
    Some(banto_attachments::sqlite_base_dir(db_path))
}

/// Run [`check`] on a restore candidate the way the next startup would see
/// it: on a COPY, after everything a start does first ([`prepare_like_a_startup`]:
/// the migrations and the app's own seed, the first-boot settings seed, and
/// `banto-serve`'s `BANTO_VIEWER_PUBLIC` write). A candidate
/// may lack migrations a derived app added after the baseline (the restore
/// validation allows that), and it may never have been started (no seed
/// marker); the startup prepares the database before it checks,
/// so this does too - the settings [`check`] reads are the ones the startup
/// would read, and a candidate the start could not prepare is not accepted. The candidate itself is never opened for writing, and the copy
/// is deleted whatever the outcome.
///
/// The answer separates the two ways this can end without an acceptance
/// (see [`CandidateCheck`]):
///
/// - `Rejected` only for a CONFIRMED finding about the candidate's content:
///   what [`check`] refuses (the built-in row, a reserved-name collision, the
///   auth mode's keys, login required with no administrator, and - for
///   `banto-serve` - a mode it may not listen in).
///   (Another version's history - versions, checksums - was refused before
///   this runs, by the restore validation itself.)
/// - `Err` whenever the check could not be completed: the copy could not be
///   made or opened, a read failed, or **the preparation (migrations, seeds)
///   did not run on the copy**. Those can fail for reasons that have nothing to do
///   with the candidate (no disk space, a transient I/O error), and the error
///   cannot tell those apart from a real incompatibility - so it is never a
///   verdict. The pending restore is then kept, not applied, and the current
///   database stays (ADR-0034 §9: a candidate that is not accepted never
///   replaces it).
async fn check_restore_candidate(
    candidate: PathBuf,
    wiring: Wiring,
) -> Result<CandidateVerdict, BantoError> {
    check_restore_candidate_with(candidate, wiring, MIGRATION_SET, |db| {
        prepare_like_a_startup(db, wiring)
    })
    .await
}

/// What a startup of `wiring` does to a database before it checks it, in the
/// same order: [`crate::db::prepare`] (the migrations and the app's own seed -
/// the call `init_db*` make, whose failure stops a start), the first-boot
/// settings seed (which writes only when the marker is missing), and for
/// `banto-serve` with `BANTO_VIEWER_PUBLIC=1` the public-viewing write.
///
/// The failure policy is the start's own, step by step (cross-review of PR
/// #865), so a candidate is never held to more than a start is:
///
/// - `db::prepare` or the first-boot seed fails: both entry points stop
///   their start on that, so here it is `Err` - "could not check"; the
///   pending restore is kept and nothing is swapped.
/// - the `BANTO_VIEWER_PUBLIC` write fails: the start reports it and goes on
///   to [`check`], which judges by the stored flag. Same here - the error is
///   dropped and the check that follows decides.
async fn prepare_like_a_startup(db: Db, wiring: Wiring) -> Result<(), BantoError> {
    crate::db::prepare(&db).await?;
    let settings = SettingsService::new(db);
    crate::first_boot::seed_first_boot_settings(&settings).await?;
    if let Wiring::Headless {
        seed_viewer_public: true,
    } = wiring
    {
        let _ = seed_viewer_public(&settings).await;
    }
    Ok(())
}

/// [`check_restore_candidate`] with the preparation step passed in, so a test
/// can make it fail or seed something else - and with the migration set the
/// candidate is checked as ([`check_for`]), so a test can check a candidate of
/// the other set with that set's own preparation.
pub(crate) async fn check_restore_candidate_with<F, Fut>(
    candidate: PathBuf,
    wiring: Wiring,
    set: MigrationSet,
    prepare: F,
) -> Result<CandidateVerdict, BantoError>
where
    F: FnOnce(Db) -> Fut,
    Fut: std::future::Future<Output = Result<(), BantoError>>,
{
    let copy = working_copy_path(&candidate);
    let result = match tokio::fs::copy(&candidate, &copy).await {
        Ok(_) => check_working_copy(&copy, wiring, set, prepare).await,
        Err(err) => Err(BantoError::Other(format!(
            "リストア候補の検査用コピーを作れませんでした: {err}"
        ))),
    };
    // Whatever happened - a copy that stopped half-way included.
    for path in [copy.clone(), sidecar(&copy, "-wal"), sidecar(&copy, "-shm")] {
        let _ = tokio::fs::remove_file(path).await;
    }
    result
}

async fn check_working_copy<F, Fut>(
    copy: &Path,
    wiring: Wiring,
    set: MigrationSet,
    prepare: F,
) -> Result<CandidateVerdict, BantoError>
where
    F: FnOnce(Db) -> Fut,
    Fut: std::future::Future<Output = Result<(), BantoError>>,
{
    let db = Db::connect_sqlite(copy).await?;
    let result = match prepare(db.clone()).await {
        Ok(()) => verdict_of(
            check_for(&db, wiring, Remedy::Restore, set)
                .await
                .map(|_| ()),
        ),
        // Not a verdict: see `check_restore_candidate`.
        Err(err) => Err(BantoError::Other(format!(
            "リストア候補の検査用コピーで、起動の準備（migration・seed）を終えられませんでした: {err}"
        ))),
    };
    // Close before the caller deletes the file (Windows keeps an open SQLite
    // file locked).
    if let Some(pool) = db.as_sqlite() {
        pool.close().await;
    }
    result
}

/// [`check`]'s result as a verdict: a storage error means the database could
/// not be READ (the check is incomplete); every other refusal is a finding
/// about its content.
fn verdict_of(result: Result<(), BantoError>) -> Result<CandidateVerdict, BantoError> {
    match result {
        Ok(()) => Ok(CandidateVerdict::Accepted),
        Err(err @ BantoError::Storage(_)) => Err(err),
        Err(err) => Ok(CandidateVerdict::Rejected(err.to_string())),
    }
}

fn working_copy_path(candidate: &Path) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let name = format!(".restore-check-{}-{nonce}.tmp", std::process::id());
    match candidate.parent() {
        Some(dir) => dir.join(name),
        None => PathBuf::from(name),
    }
}

fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::BackupService;
    use crate::users::Role;

    async fn migrated(path: &Path) -> Db {
        let db = Db::connect_sqlite(path).await.unwrap();
        crate::db::migrate(&db).await.unwrap();
        db
    }

    async fn close(db: Db) {
        db.as_sqlite().unwrap().close().await;
    }

    async fn exec(db: &Db, sql: &'static str) {
        sqlx::query(sql)
            .execute(db.as_sqlite().unwrap())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_new_database_passes_and_reports_the_builtin_row() {
        let db = crate::db::migrate_memory().await.unwrap();
        let found = check(&db, Wiring::Desktop).await.unwrap();
        let id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE kind = 'builtin'")
            .fetch_one(db.as_sqlite().unwrap())
            .await
            .unwrap();
        assert_eq!(found.users.unwrap().builtin_admin_id, id);
        // ADR-0034 §5: a new database is in no-login mode, as `admin`.
        assert!(found.auth.disabled);
        assert_eq!(found.auth.disabled_role, Role::Admin);
    }

    #[tokio::test]
    async fn a_database_without_the_builtin_row_is_refused() {
        let db = crate::db::migrate_memory().await.unwrap();
        exec(&db, "DELETE FROM users WHERE kind = 'builtin'").await;
        let err = check(&db, Wiring::Desktop).await.unwrap_err();
        assert!(err.to_string().contains("組み込みのユーザー"), "{err}");
    }

    /// The template's one grant is viewer-public, fixed id `public`: an
    /// account of that name (any case) that predates the reservation stops
    /// the startup, and the message names it.
    #[tokio::test]
    async fn an_account_named_like_a_grant_id_is_refused() {
        let db = crate::db::migrate_memory().await.unwrap();
        // What `create_user` now refuses: written the way an older version
        // (or a derived app before it added the grant) would have left it.
        exec(
            &db,
            "INSERT INTO users (username, password_hash, display_name, role, account_uid) \
             VALUES ('Public', 'x', 'p', 'viewer', 'uid-1')",
        )
        .await;
        let err = check(&db, Wiring::Desktop).await.unwrap_err();
        assert!(err.to_string().contains("Public"), "{err}");

        let users = UsersService::new(db.clone())
            .with_reserved_usernames(reserved_usernames(&SettingsService::new(db.clone())));
        for name in ["public", "PUBLIC", "Admin"] {
            let err = users
                .create_user(name, "password123", "x", Role::Viewer)
                .await
                .unwrap_err();
            assert!(
                matches!(err, BantoError::Validation { .. }),
                "{name}: {err}"
            );
        }
    }

    /// ADR-0034 §9 regression: a v8 candidate whose history and
    /// `integrity_check` are fine but which would stop the startup is refused
    /// when staged AND right before the swap, the current database's bytes do
    /// not change, and the app still starts on it afterwards.
    #[tokio::test]
    async fn a_candidate_that_could_not_start_is_refused_before_the_swap() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("app.sqlite3");
        let db = migrated(&db_path).await;
        let backup = BackupService::new(db_path.clone(), db.clone())
            .with_migrations(sqlite_restore_manifest(Wiring::Desktop));

        for (label, breakage) in [
            ("no builtin row", "DELETE FROM users WHERE kind = 'builtin'"),
            (
                "a builtin row that is not admin",
                "UPDATE users SET username = 'root' WHERE kind = 'builtin'",
            ),
            (
                "a builtin row whose role is not admin",
                "UPDATE users SET role = 'viewer' WHERE kind = 'builtin'",
            ),
            (
                "an account named like a grant id",
                "INSERT INTO users (username, password_hash, display_name, role, account_uid) \
                 VALUES ('public', 'x', 'p', 'viewer', 'uid-1')",
            ),
            // ADR-0034 §5/§6 (C2b): the auth mode's keys, and login required
            // with nobody who can log in as an administrator.
            (
                "no auth.disabled",
                "DELETE FROM settings WHERE key = 'auth.disabled'",
            ),
            (
                "an auth.disabled that is not true / false",
                "UPDATE settings SET value = '1' WHERE key = 'auth.disabled'",
            ),
            (
                "no-login mode without its role",
                "DELETE FROM settings WHERE key = 'auth.disabled_role'",
            ),
            (
                "no-login mode with an unknown role",
                "UPDATE settings SET value = 'root' WHERE key = 'auth.disabled_role'",
            ),
            (
                "login required with no administrator account",
                "UPDATE settings SET value = 'false' WHERE key = 'auth.disabled'",
            ),
        ] {
            let candidate_path = dir.path().join("candidate.sqlite3");
            let candidate = migrated(&candidate_path).await;
            // A database that has started once (the seed marker is there):
            // the check on the working copy then seeds nothing, so what is
            // broken here stays broken whatever this app's seed list holds
            // (an unseeded candidate is judged AFTER the seed - see
            // `an_unseeded_candidate_is_judged_by_its_settings_after_the_seed`).
            SettingsService::new(candidate.clone())
                .seed_first_boot(&[])
                .await
                .unwrap();
            exec(&candidate, breakage).await;
            exec(&candidate, "PRAGMA wal_checkpoint(TRUNCATE)").await;
            close(candidate).await;
            let bytes = tokio::fs::read(&candidate_path).await.unwrap();
            tokio::fs::remove_file(&candidate_path).await.unwrap();

            // (1) Staging refuses it and leaves no pending file.
            let err = backup.stage_restore_from_bytes(&bytes).await.unwrap_err();
            assert!(
                matches!(err, BantoError::Validation { .. }),
                "{label}: {err}"
            );
            assert!(backup.pending_restore().await.is_none(), "{label}");

            // (2) Placed by hand as the pending file (the offline recovery
            // path): the startup does not apply it and the database is
            // byte-identical.
            let pending = dir
                .path()
                .join("backups")
                .join("app.sqlite3")
                .join("restore-pending.sqlite3");
            tokio::fs::create_dir_all(pending.parent().unwrap())
                .await
                .unwrap();
            tokio::fs::write(&pending, &bytes).await.unwrap();
            exec(&db, "PRAGMA wal_checkpoint(TRUNCATE)").await;
            let before = tokio::fs::read(&db_path).await.unwrap();
            let applied = BackupService::apply_pending_restore_at_startup(
                &db_path,
                &sqlite_restore_manifest(Wiring::Desktop),
            )
            .await
            .unwrap();
            assert!(applied.is_none(), "{label}");
            assert!(
                !pending.exists(),
                "{label}: the bad pending file is removed"
            );
            assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before, "{label}");

            // No working copy is left behind.
            let mut entries = tokio::fs::read_dir(pending.parent().unwrap())
                .await
                .unwrap();
            while let Some(entry) = entries.next_entry().await.unwrap() {
                let name = entry.file_name().to_string_lossy().to_string();
                assert!(!name.starts_with(".restore-check-"), "{label}: {name}");
            }
        }

        // (3) The current database still passes the startup check.
        check(&db, Wiring::Desktop).await.unwrap();
        close(db).await;
    }

    /// A storage error is "could not look", not a finding about the candidate.
    #[test]
    fn only_a_content_finding_rejects_the_candidate() {
        assert_eq!(verdict_of(Ok(())).unwrap(), CandidateVerdict::Accepted);
        assert_eq!(
            verdict_of(Err(BantoError::Other("組み込みの行がありません".into()))).unwrap(),
            CandidateVerdict::Rejected("組み込みの行がありません".into())
        );
        assert!(matches!(
            verdict_of(Err(BantoError::Storage("disk I/O error".into()))),
            Err(BantoError::Storage(_))
        ));
    }

    /// A candidate that cannot be copied is not judged: `Err`, not a
    /// rejection, and no working copy is left behind.
    #[tokio::test]
    async fn a_candidate_that_cannot_be_copied_is_not_judged() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("gone.sqlite3");
        assert!(check_restore_candidate(missing, Wiring::Desktop)
            .await
            .is_err());
        let mut entries = tokio::fs::read_dir(dir.path()).await.unwrap();
        assert!(entries.next_entry().await.unwrap().is_none());
    }

    /// Codex review of #858: the working copy was made, then the migration
    /// step failed on it (no disk space, say). That is not a finding about
    /// the candidate: a healthy pending restore is KEPT - not applied, not
    /// deleted - the current database is byte-identical, no working copy is
    /// left, and the restore goes through once the step works again.
    #[tokio::test]
    async fn a_migration_failure_on_the_copy_keeps_the_pending_restore() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("app.sqlite3");
        let db = migrated(&db_path).await;
        let backup = BackupService::new(db_path.clone(), db.clone())
            .with_migrations(sqlite_restore_manifest(Wiring::Desktop));
        let info = backup.create().await.unwrap();
        backup
            .stage_restore_from_file(&info.file_name)
            .await
            .unwrap();
        exec(&db, "PRAGMA wal_checkpoint(TRUNCATE)").await;
        close(db).await;
        let before = tokio::fs::read(&db_path).await.unwrap();

        let failing = crate::db::sqlite_migration_manifest().with_candidate_check(
            CandidateCheck::new(|candidate| {
                check_restore_candidate_with(
                    candidate,
                    Wiring::Desktop,
                    MIGRATION_SET,
                    |_db| async { Err(BantoError::Storage("database or disk is full".into())) },
                )
            }),
        );
        let applied = BackupService::apply_pending_restore_at_startup(&db_path, &failing)
            .await
            .unwrap();
        assert!(applied.is_none(), "not applied while it cannot be checked");
        let scope = dir.path().join("backups").join("app.sqlite3");
        assert!(scope.join("restore-pending.sqlite3").exists(), "kept");
        assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before);
        let mut entries = tokio::fs::read_dir(&scope).await.unwrap();
        while let Some(entry) = entries.next_entry().await.unwrap() {
            let name = entry.file_name().to_string_lossy().to_string();
            assert!(!name.starts_with(".restore-check-"), "{name}");
        }

        // The next start, with the step working: applied.
        let applied = BackupService::apply_pending_restore_at_startup(
            &db_path,
            &sqlite_restore_manifest(Wiring::Desktop),
        )
        .await
        .unwrap();
        assert!(applied.is_some());
    }

    /// The same check accepts a healthy candidate, and the swap goes through.
    #[tokio::test]
    async fn a_healthy_candidate_is_staged_and_applied() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("app.sqlite3");
        let db = migrated(&db_path).await;
        let backup = BackupService::new(db_path.clone(), db.clone())
            .with_migrations(sqlite_restore_manifest(Wiring::Desktop));
        let info = backup.create().await.unwrap();
        backup
            .stage_restore_from_file(&info.file_name)
            .await
            .unwrap();
        assert!(backup.pending_restore().await.is_some());
        close(db).await;

        let applied = BackupService::apply_pending_restore_at_startup(
            &db_path,
            &sqlite_restore_manifest(Wiring::Desktop),
        )
        .await
        .unwrap();
        assert!(applied.is_some());
        let db = migrated(&db_path).await;
        check(&db, Wiring::Desktop).await.unwrap();
        close(db).await;
    }

    /// ADR-0034 §5/§6/§10 "設定の異常": the settings a start refuses, for both
    /// entry points. Nothing is defaulted, and nothing is repaired.
    #[tokio::test]
    async fn a_database_with_broken_auth_settings_does_not_start() {
        for (breakage, expect) in [
            (
                "DELETE FROM settings WHERE key = 'auth.disabled'",
                "auth.disabled",
            ),
            (
                "UPDATE settings SET value = 'TRUE' WHERE key = 'auth.disabled'",
                "auth.disabled",
            ),
            (
                "DELETE FROM settings WHERE key = 'auth.disabled_role'",
                "auth.disabled_role",
            ),
            (
                "UPDATE settings SET value = 'owner' WHERE key = 'auth.disabled_role'",
                "auth.disabled_role",
            ),
            (
                "UPDATE settings SET value = 'false' WHERE key = 'auth.disabled'",
                "管理者のアカウントがありません",
            ),
        ] {
            let db = crate::db::migrate_memory().await.unwrap();
            exec(&db, breakage).await;
            for wiring in [
                Wiring::Desktop,
                Wiring::Headless {
                    seed_viewer_public: false,
                },
            ] {
                let err = check(&db, wiring).await.unwrap_err();
                assert!(
                    err.to_string().contains(expect),
                    "{breakage} / {wiring:?}: {err}"
                );
                assert!(err.to_string().contains("create-admin"), "{err}");
            }
        }

        // Login required with an editor only: still no administrator.
        let db = crate::db::migrate_memory().await.unwrap();
        UsersService::new(db.clone())
            .create_user("editor1", "password123", "編集者", Role::Editor)
            .await
            .unwrap();
        exec(
            &db,
            "UPDATE settings SET value = 'false' WHERE key = 'auth.disabled'",
        )
        .await;
        check(&db, Wiring::Desktop).await.unwrap_err();
    }

    /// ADR-0034 §6-3: `banto-serve` always listens, so in no-login mode it
    /// starts only with public viewing on. The desktop app starts either way.
    #[tokio::test]
    async fn the_headless_server_does_not_listen_in_no_login_mode_without_public_viewing() {
        let db = crate::db::migrate_memory().await.unwrap();
        let headless = Wiring::Headless {
            seed_viewer_public: false,
        };
        // A new database: no login, public viewing off.
        check(&db, Wiring::Desktop).await.unwrap();
        let err = check(&db, headless).await.unwrap_err();
        assert!(err.to_string().contains("待ち受けを始めません"), "{err}");

        // Cross-review of PR #865: `BANTO_VIEWER_PUBLIC=1` alone opens
        // nothing. Only the STORED flag counts (the one the grant route
        // reads), so a start whose write failed still does not listen.
        let asked_only = Wiring::Headless {
            seed_viewer_public: true,
        };
        let err = check(&db, asked_only).await.unwrap_err();
        assert!(err.to_string().contains("待ち受けを始めません"), "{err}");
        // Written (what the start does before it checks): it listens, read-only.
        seed_viewer_public(&SettingsService::new(db.clone()))
            .await
            .unwrap();
        assert!(check(&db, headless).await.unwrap().auth.disabled);
        assert!(check(&db, asked_only).await.unwrap().auth.disabled);

        // Login required (with an administrator): it listens without it too.
        exec(
            &db,
            "UPDATE settings SET value = 'false' WHERE key = 'server.viewer_public'",
        )
        .await;
        crate::first_account::create_admin_and_require_login_on(
            &db,
            &[],
            crate::first_account::NewAdmin {
                username: "owner",
                password: "password123",
                display_name: "Owner",
            },
        )
        .await
        .unwrap();
        assert!(!check(&db, headless).await.unwrap().auth.disabled);
    }

    /// ADR-0034 §9/§10 "待ち受けの可否": the same healthy candidate - no login,
    /// public viewing off - is accepted by the desktop wiring when staged and
    /// when applied, and refused by the `banto-serve` wiring when staged and
    /// right before the swap; the current database's bytes do not change, and
    /// the server still starts on it afterwards.
    #[tokio::test]
    async fn a_no_login_candidate_is_accepted_by_the_desktop_and_refused_by_the_headless_server() {
        let headless = Wiring::Headless {
            seed_viewer_public: false,
        };
        let dir = tempfile::tempdir().unwrap();

        // The candidate: a desktop database in its default mode (no login, no
        // public viewing), started once. The seed is written empty here, not
        // from this app's `FIRST_BOOT_SETTINGS`: a preset's seed may turn
        // public viewing on, and this test is about a candidate without it.
        let candidate_path = dir.path().join("candidate.sqlite3");
        let candidate = migrated(&candidate_path).await;
        SettingsService::new(candidate.clone())
            .seed_first_boot(&[])
            .await
            .unwrap();
        check(&candidate, Wiring::Desktop).await.unwrap();
        exec(&candidate, "PRAGMA wal_checkpoint(TRUNCATE)").await;
        close(candidate).await;
        let bytes = tokio::fs::read(&candidate_path).await.unwrap();
        tokio::fs::remove_file(&candidate_path).await.unwrap();

        // The current database: one both entry points start on (login
        // required, with an administrator).
        let db_path = dir.path().join("app.sqlite3");
        let db = migrated(&db_path).await;
        crate::first_account::create_admin_and_require_login_on(
            &db,
            &[],
            crate::first_account::NewAdmin {
                username: "owner",
                password: "password123",
                display_name: "Owner",
            },
        )
        .await
        .unwrap();
        check(&db, headless).await.unwrap();
        let pending = dir
            .path()
            .join("backups")
            .join("app.sqlite3")
            .join("restore-pending.sqlite3");

        // --- banto-serve: refused when staged ...
        let headless_backup = BackupService::new(db_path.clone(), db.clone())
            .with_migrations(sqlite_restore_manifest(headless));
        let err = headless_backup
            .stage_restore_from_bytes(&bytes)
            .await
            .unwrap_err();
        assert!(matches!(err, BantoError::Validation { .. }), "{err}");
        assert!(headless_backup.pending_restore().await.is_none());

        // ... and right before the swap (the file placed by hand, or staged
        // by the desktop app on the same database file).
        tokio::fs::create_dir_all(pending.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(&pending, &bytes).await.unwrap();
        exec(&db, "PRAGMA wal_checkpoint(TRUNCATE)").await;
        let before = tokio::fs::read(&db_path).await.unwrap();
        let applied = BackupService::apply_pending_restore_at_startup(
            &db_path,
            &sqlite_restore_manifest(headless),
        )
        .await
        .unwrap();
        assert!(applied.is_none());
        assert!(!pending.exists(), "the refused pending file is removed");
        assert_eq!(tokio::fs::read(&db_path).await.unwrap(), before);
        // The server still starts on the database it kept.
        assert!(!check(&db, headless).await.unwrap().auth.disabled);

        // --- the desktop app: staged ...
        let desktop_backup = BackupService::new(db_path.clone(), db.clone())
            .with_migrations(sqlite_restore_manifest(Wiring::Desktop));
        desktop_backup
            .stage_restore_from_bytes(&bytes)
            .await
            .expect("the desktop app starts on this candidate");
        assert!(desktop_backup.pending_restore().await.is_some());
        close(db).await;

        // ... and applied.
        let applied = BackupService::apply_pending_restore_at_startup(
            &db_path,
            &sqlite_restore_manifest(Wiring::Desktop),
        )
        .await
        .unwrap();
        assert!(applied.is_some());
        let db = migrated(&db_path).await;
        assert!(check(&db, Wiring::Desktop).await.unwrap().auth.disabled);
        close(db).await;
    }

    /// ADR-0034 §9: the settings are judged as the next start would read
    /// them. A candidate that has never started (no seed marker) is seeded on
    /// the working copy first - here with a preset that turns public viewing
    /// on, so `banto-serve` accepts it; the same candidate after its first
    /// start (marker there, public viewing off) is refused. The candidate
    /// file itself is never written.
    #[tokio::test]
    async fn an_unseeded_candidate_is_judged_by_its_settings_after_the_seed() {
        const DISPLAY_SEED: &[(&str, &str)] = &[
            ("auth.disabled", "true"),
            ("auth.disabled_role", "viewer"),
            ("server.viewer_public", "true"),
        ];
        async fn prepare(db: Db) -> Result<(), BantoError> {
            crate::db::prepare(&db).await?;
            SettingsService::new(db)
                .seed_first_boot(DISPLAY_SEED)
                .await?;
            Ok(())
        }
        let headless = Wiring::Headless {
            seed_viewer_public: false,
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("candidate.sqlite3");

        let candidate = migrated(&path).await;
        exec(&candidate, "PRAGMA wal_checkpoint(TRUNCATE)").await;
        close(candidate).await;
        let before = tokio::fs::read(&path).await.unwrap();
        assert_eq!(
            check_restore_candidate_with(path.clone(), headless, MIGRATION_SET, prepare)
                .await
                .unwrap(),
            CandidateVerdict::Accepted,
            "judged with the seed's public viewing"
        );
        assert_eq!(tokio::fs::read(&path).await.unwrap(), before);

        // Started once by an app whose seed is empty: the marker is there,
        // so the preset's seed no longer applies.
        let candidate = migrated(&path).await;
        SettingsService::new(candidate.clone())
            .seed_first_boot(&[])
            .await
            .unwrap();
        exec(&candidate, "PRAGMA wal_checkpoint(TRUNCATE)").await;
        close(candidate).await;
        let verdict = check_restore_candidate_with(path.clone(), headless, MIGRATION_SET, prepare)
            .await
            .unwrap();
        assert!(
            matches!(&verdict, CandidateVerdict::Rejected(why) if why.contains("待ち受け")),
            "{verdict:?}"
        );
        // Issue #1177: a restore never points at `create-admin` (it cannot
        // unpack the attachments); it names the side that made the backup.
        assert!(
            matches!(&verdict, CandidateVerdict::Rejected(why)
                if !why.contains("create-admin") && why.contains("作り直して")),
            "{verdict:?}"
        );
    }

    /// Cross-review of PR #865: the restore check prepares its working copy
    /// the way the start of that wiring does. A `banto-serve` started with
    /// `BANTO_VIEWER_PUBLIC=1` writes public viewing on before it checks, so
    /// the same no-login candidate it would otherwise refuse is accepted -
    /// judged by the value written on the copy, never by the variable alone.
    /// And a preparation the start could not finish is "could not check".
    #[tokio::test]
    async fn the_working_copy_is_prepared_like_the_start_of_that_wiring() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("candidate.sqlite3");
        let candidate = migrated(&path).await;
        SettingsService::new(candidate.clone())
            .seed_first_boot(&[])
            .await
            .unwrap();
        exec(&candidate, "PRAGMA wal_checkpoint(TRUNCATE)").await;
        close(candidate).await;
        let before = tokio::fs::read(&path).await.unwrap();

        let refused = check_restore_candidate(
            path.clone(),
            Wiring::Headless {
                seed_viewer_public: false,
            },
        )
        .await
        .unwrap();
        assert!(
            matches!(refused, CandidateVerdict::Rejected(_)),
            "{refused:?}"
        );
        let accepted = check_restore_candidate(
            path.clone(),
            Wiring::Headless {
                seed_viewer_public: true,
            },
        )
        .await
        .unwrap();
        assert_eq!(accepted, CandidateVerdict::Accepted);
        // The candidate itself was never written.
        assert_eq!(tokio::fs::read(&path).await.unwrap(), before);

        // The app's own seed failing on the copy (what stops a start in
        // `init_db*`) is not an acceptance and not a verdict.
        let unchecked = check_restore_candidate_with(
            path.clone(),
            Wiring::Desktop,
            MIGRATION_SET,
            |_db| async { Err(BantoError::Other("seed failed".into())) },
        )
        .await;
        assert!(unchecked.is_err());
    }
}
