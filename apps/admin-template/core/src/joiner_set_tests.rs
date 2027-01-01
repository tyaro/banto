//! The foundation-only migration set of a joining app (`MigrationSet::Joiner`,
//! ADR-0042 段 B6c), on the real migrations of both sets.
//!
//! The template itself runs the standard set (`db::MIGRATION_SET`), so these
//! tests reach the joiner set through the crate's internal entry points that
//! take the set as a parameter (`db::run_migrations_of`, `startup::check_for`,
//! `startup::check_restore_candidate_with`) - the same code the app runs with
//! its one selected set.
//!
//! What is checked:
//!
//! - the acceptance of ADR-0042 段 B6a/B6b for a joining database: the first
//!   start of a new one, the restart after login was required, the restore
//!   check of a candidate of the same set - none of them reads `users`;
//! - a pending restore is never applied across the two real sets, even when
//!   one downstream migration is in both histories;
//! - the two sets share no migration (same version, same content);
//! - the foundation services work on a database without `users` and without
//!   the built-in `admin` row;
//! - the downstream procedure of 段 B6e: a person's UI settings move from a
//!   standard database to a new joiner database only by a confirmed pair of
//!   old account and issuer `account_uid` (the statements of
//!   docs/recipes/join-shared-identity.md).

use std::path::{Path, PathBuf};

use banto_core::BantoError;
use banto_storage::Db;
use sqlx::migrate::{Migration, MigrationType, Migrator};
use sqlx::SqlSafeStr;

use crate::audit::{ActorSession, AuditActor, AuditEntry, AuditLogService};
use crate::backup::{
    BackupService, CandidateCheck, CandidateVerdict, MigrationManifest, StartupRestoreError,
};
use crate::db::{run_migrations_of, MigrationSet};
use crate::settings::{AuthSettings, SettingsService};
use crate::startup::{check_for, check_restore_candidate_with, seed_viewer_public, Remedy, Wiring};
use crate::ui_settings::UiSettingsOwner;

const JOINER: MigrationSet = MigrationSet::Joiner;
const HEADLESS: Wiring = Wiring::Headless {
    seed_viewer_public: false,
};

/// What a start of a joining app does to its database before the checks: the
/// set's migrations and the first-boot settings seed. (No demo seed: that is
/// the template's domain table, which this set does not have.)
///
/// The seed runs with an EMPTY list, not the app's own
/// `first_boot::FIRST_BOOT_SETTINGS`: these tests are about what the joiner
/// set's migrations leave behind (no login, role admin, no public viewing),
/// and the app's list is the one thing a preset changes - `pnpm scaffold
/// --preset display` fills it with `server.viewer_public = true`, after which
/// "the server refuses no login without public viewing" would no longer be
/// the state under test. The marker row is written either way, as on a real
/// first start.
async fn prepare_joiner(db: Db) -> Result<(), BantoError> {
    run_migrations_of(&db, JOINER).await?;
    SettingsService::new(db).seed_first_boot(&[]).await?;
    Ok(())
}

/// A new database of the joiner set at `path`, prepared like a start.
async fn joiner_database(path: &Path) -> Db {
    let db = Db::connect_sqlite(path).await.unwrap();
    prepare_joiner(db.clone()).await.unwrap();
    db
}

async fn close(db: Db) {
    db.as_sqlite().unwrap().close().await;
}

async fn table_names(db: &Db) -> Vec<String> {
    sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .fetch_all(db.as_sqlite().unwrap())
        .await
        .unwrap()
}

/// The joiner set's manifest with the restore check of a joining app: what
/// its wiring passes to `BackupService::with_migrations` and
/// `apply_pending_restore_at_startup` (`startup::sqlite_restore_manifest`
/// builds the same thing from the selected set).
fn joiner_restore_manifest(wiring: Wiring) -> MigrationManifest {
    JOINER
        .sqlite_manifest()
        .with_candidate_check(CandidateCheck::new(move |candidate| {
            check_restore_candidate_with(candidate, wiring, JOINER, prepare_joiner)
        }))
}

fn require_login() -> AuthSettings {
    AuthSettings {
        disabled: false,
        ..AuthSettings::default()
    }
}

/// 受け入れ ①: the first start of a new joining database. No `users` table,
/// no-login mode with the role `admin`, and the start's checks pass without
/// reading local accounts.
#[tokio::test]
async fn a_new_joiner_database_starts_in_no_login_mode_without_users() {
    let dir = tempfile::tempdir().unwrap();
    let db = joiner_database(&dir.path().join("joiner.sqlite3")).await;

    let tables = table_names(&db).await;
    assert!(!tables.contains(&"users".to_string()), "{tables:?}");
    for table in JOINER.required_tables() {
        assert!(tables.contains(&table.to_string()), "{table}: {tables:?}");
    }

    let started = check_for(&db, Wiring::Desktop, Remedy::Startup, JOINER)
        .await
        .expect("a new joining database starts on the desktop");
    assert!(started.users.is_none(), "no built-in row was read");
    assert!(started.auth.disabled);
    assert_eq!(started.auth.disabled_role, crate::users::Role::Admin);

    // The standard set's check on the same database is the one that reads
    // `users` - and cannot (so the branch above did not).
    let err = check_for(
        &db,
        Wiring::Desktop,
        Remedy::Startup,
        MigrationSet::Standard,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, BantoError::Storage(_)), "{err}");

    // The server's rule is not a `users` rule, so it stays: no login and no
    // public viewing is refused - with a remedy that does not name the
    // account CLI.
    let err = check_for(&db, HEADLESS, Remedy::Startup, JOINER)
        .await
        .unwrap_err();
    let message = err.to_string();
    assert!(message.contains("閲覧公開も無効"), "{message}");
    assert!(message.contains("発行元のログイン"), "{message}");
    assert!(!message.contains("create-admin"), "{message}");

    seed_viewer_public(&SettingsService::new(db.clone()))
        .await
        .unwrap();
    check_for(&db, HEADLESS, Remedy::Startup, JOINER)
        .await
        .expect("with public viewing on, the server may listen");
    close(db).await;
}

/// The auth mode's keys stay required (ADR-0042 段 B6a, the owner's decision
/// 1): a joining database without them does not start.
#[tokio::test]
async fn a_joiner_database_without_the_auth_mode_keys_does_not_start() {
    for key in ["auth.disabled", "auth.disabled_role"] {
        let dir = tempfile::tempdir().unwrap();
        let db = joiner_database(&dir.path().join("joiner.sqlite3")).await;
        sqlx::query("DELETE FROM settings WHERE key = ?")
            .bind(key)
            .execute(db.as_sqlite().unwrap())
            .await
            .unwrap();
        let err = check_for(&db, Wiring::Desktop, Remedy::Startup, JOINER)
            .await
            .expect_err("a missing key is never replaced by a default");
        assert!(err.to_string().contains(key), "{key}: {err}");
        close(db).await;
    }
}

/// 受け入れ ②: after the app was switched to login through the issuer, the
/// save and the restart do not ask this database for an administrator.
#[tokio::test]
async fn a_joiner_database_restarts_after_login_was_required() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("joiner.sqlite3");
    let db = joiner_database(&path).await;

    // The default service still asks `users` - which is not there. Nothing
    // is written.
    let err = SettingsService::new(db.clone())
        .set_auth_config(&require_login())
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Storage(_)), "{err}");
    let settings = SettingsService::new(db.clone()).without_local_accounts();
    assert!(settings.auth_config().await.unwrap().disabled);

    // The joining app's wiring: no local accounts.
    settings
        .require_joiner_login(&require_login(), None, async { Ok(()) })
        .await
        .unwrap();
    close(db).await;

    // The restart.
    let db = Db::connect_sqlite(&path).await.unwrap();
    prepare_joiner(db.clone()).await.unwrap();
    for wiring in [Wiring::Desktop, HEADLESS] {
        let started = check_for(&db, wiring, Remedy::Startup, JOINER)
            .await
            .expect("login required, no `users`: the joining app starts");
        assert!(!started.auth.disabled);
        assert!(started.users.is_none());
    }
    // (The migration did not put the saved mode back.)
    assert!(
        !SettingsService::new(db.clone())
            .auth_config()
            .await
            .unwrap()
            .disabled
    );
    close(db).await;
}

/// 受け入れ ③: the restore check of a candidate of the same set, in both auth
/// modes, and the whole restore across a restart.
#[tokio::test]
async fn a_joiner_candidate_passes_the_restore_check_without_users() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("joiner.sqlite3");
    let db = joiner_database(&path).await;
    let settings = SettingsService::new(db.clone()).without_local_accounts();
    settings.set("marker", "from the backup").await.unwrap();
    let backup = BackupService::new(path.clone(), db.clone())
        .with_migrations(joiner_restore_manifest(HEADLESS));

    // No login, no public viewing: the desktop accepts it, the server's own
    // rule refuses it - a verdict about the candidate, without `users`.
    let no_login = backup.create().await.unwrap();
    let candidates = tempfile::tempdir().unwrap();
    let candidate: PathBuf = candidates.path().join("no-login.sqlite3");
    std::fs::write(&candidate, backup.read(&no_login.file_name).await.unwrap()).unwrap();
    assert_eq!(
        check_restore_candidate_with(candidate.clone(), Wiring::Desktop, JOINER, prepare_joiner)
            .await
            .unwrap(),
        CandidateVerdict::Accepted
    );
    let CandidateVerdict::Rejected(reason) =
        check_restore_candidate_with(candidate.clone(), HEADLESS, JOINER, prepare_joiner)
            .await
            .unwrap()
    else {
        panic!("the server does not listen in no-login mode without public viewing");
    };
    assert!(reason.contains("発行元のログイン"), "{reason}");
    assert!(!reason.contains("create-admin"), "{reason}");
    let err = backup
        .stage_restore_from_file(&no_login.file_name)
        .await
        .expect_err("the server's manifest refuses to stage it");
    assert!(format!("{err:?}").contains("閲覧公開"), "{err:?}");

    // Login required: accepted by both, and `has_admin` is not asked.
    settings
        .require_joiner_login(&require_login(), None, async { Ok(()) })
        .await
        .unwrap();
    let with_login = backup.create().await.unwrap();
    let bytes = backup.read(&with_login.file_name).await.unwrap();
    let candidate = candidates.path().join("with-login.sqlite3");
    std::fs::write(&candidate, &bytes).unwrap();
    for wiring in [Wiring::Desktop, HEADLESS] {
        assert_eq!(
            check_restore_candidate_with(candidate.clone(), wiring, JOINER, prepare_joiner)
                .await
                .unwrap(),
            CandidateVerdict::Accepted,
            "{wiring:?}"
        );
    }

    // The whole restore: staged on the running app, applied by the next
    // start onto the database of the same set.
    settings.set("marker", "after the backup").await.unwrap();
    backup.stage_restore_from_bytes(&bytes).await.unwrap();
    close(db).await;
    let applied =
        BackupService::apply_pending_restore_at_startup(&path, &joiner_restore_manifest(HEADLESS))
            .await
            .expect("the same set is restored");
    assert!(applied.is_some());
    let db = joiner_database(&path).await;
    assert_eq!(
        SettingsService::new(db.clone())
            .get("marker")
            .await
            .unwrap()
            .as_deref(),
        Some("from the backup")
    );
    check_for(&db, HEADLESS, Remedy::Startup, JOINER)
        .await
        .expect("the restored database starts");
    close(db).await;
}

/// The evidence a restore tells the sets apart by is "the same version with
/// the same content" (`_sqlx_migrations`' version and checksum, ADR-0042 段
/// B6b). The two sets number from 0001 independently, so no migration of one
/// may be byte-identical to the migration of the other with the same number
/// **inside either set's baseline range**. (`verify-architecture.mjs` checks
/// the same rule on the files, both dialects: `sameVersionSameContent`.)
///
/// The rule, the same in both checks: a same-version same-content pair is
/// refused when the version is within the baseline of EITHER set (a restore
/// by that set's app takes the row as evidence), and allowed only after BOTH
/// baselines - those are the derived app's own migrations (`0009_...` on in
/// the joiner set, recipes/join-shared-identity.md §1), which are not
/// evidence and are not forbidden here.
fn shared_within_a_baseline(standard: &Migrator, joiner: &Migrator) -> Vec<i64> {
    let limit = MigrationSet::Standard
        .baseline_version()
        .max(JOINER.baseline_version());
    let mut shared = Vec::new();
    for theirs in joiner.iter().filter(|m| m.version <= limit) {
        for ours in standard.iter() {
            if ours.version == theirs.version && ours.checksum == theirs.checksum {
                shared.push(ours.version);
            }
        }
    }
    shared
}

#[test]
fn the_two_sets_share_no_migration() {
    let standard = MigrationSet::Standard.sqlite_migrator();
    let joiner = JOINER.sqlite_migrator();
    // The joiner set has its baseline. (Not "exactly 1..=baseline":
    // `pnpm scaffold` removes the set's optional tables, the last files.)
    assert!(joiner
        .iter()
        .any(|m| m.version <= JOINER.baseline_version()));
    assert_eq!(shared_within_a_baseline(&standard, &joiner), [] as [i64; 0]);
    assert_eq!(
        JOINER.required_tables(),
        ["settings", "audit_log", "ui_settings"]
    );
    assert!(!JOINER.has_local_users());
    assert!(MigrationSet::Standard.has_local_users());
}

/// The controls of [`shared_within_a_baseline`]: a common file after BOTH
/// baselines is allowed (and a joiner-only one, the recipe's `0009_orders`),
/// a common file inside EITHER baseline is refused - also one that is after
/// the joiner set's baseline but inside the standard set's.
#[test]
fn a_shared_migration_is_refused_only_within_a_baseline() {
    let standard_baseline = MigrationSet::Standard.baseline_version();
    let joiner_baseline = JOINER.baseline_version();
    assert!(joiner_baseline < standard_baseline);
    let both = |version| {
        shared_within_a_baseline(
            &with_a_shared_migration(MigrationSet::Standard, version),
            &with_a_shared_migration(JOINER, version),
        )
    };
    // After both baselines: allowed.
    assert_eq!(both(DOWNSTREAM_VERSION), [] as [i64; 0]);
    assert_eq!(both(standard_baseline + 1), [] as [i64; 0]);
    // Only the joiner set has it (the app that selected the joiner set).
    assert_eq!(
        shared_within_a_baseline(
            &MigrationSet::Standard.sqlite_migrator(),
            &with_a_shared_migration(JOINER, joiner_baseline + 1),
        ),
        [] as [i64; 0]
    );
    // Inside the joiner set's baseline, and inside the standard set's only.
    assert_eq!(both(joiner_baseline), [joiner_baseline]);
    assert_eq!(both(joiner_baseline + 1), [joiner_baseline + 1]);
    assert_eq!(both(standard_baseline), [standard_baseline]);
}

/// A migration a downstream app added to BOTH of its apps, under the same
/// number - after either set's baseline.
const DOWNSTREAM_VERSION: i64 = 9001;

/// `set`'s migrations plus the downstream one.
fn with_the_downstream_migration(set: MigrationSet) -> Migrator {
    with_a_shared_migration(set, DOWNSTREAM_VERSION)
}

/// `set`'s migrations plus one more with the same content whatever the set,
/// numbered `version`. (Only [`DOWNSTREAM_VERSION`] is ever run.)
fn with_a_shared_migration(set: MigrationSet, version: i64) -> Migrator {
    let mut migrator = set.sqlite_migrator();
    let mut migrations = migrator.migrations.to_vec();
    migrations.push(Migration::new(
        version,
        "downstream orders".into(),
        MigrationType::Simple,
        sqlx::AssertSqlSafe("CREATE TABLE downstream_orders (id INTEGER PRIMARY KEY);")
            .into_sql_str(),
        false,
    ));
    migrator.migrations = migrations.into();
    migrator
}

fn manifest_of(set: MigrationSet, migrator: &Migrator) -> MigrationManifest {
    MigrationManifest::new(
        migrator
            .iter()
            .map(|migration| (migration.version, migration.checksum.to_vec())),
        set.baseline_version(),
    )
    .with_required_tables(set.required_tables().iter().copied())
}

/// A database of `set` with the downstream migration applied, at `path`, and
/// the bytes of a backup of it. The pool is closed.
async fn downstream_database(set: MigrationSet, path: &Path) -> Vec<u8> {
    let migrator = with_the_downstream_migration(set);
    let db = Db::connect_sqlite(path).await.unwrap();
    migrator.run(db.as_sqlite().unwrap()).await.unwrap();
    let backup = BackupService::new(path.to_path_buf(), db.clone())
        .with_migrations(manifest_of(set, &migrator));
    let info = backup.create().await.expect("a backup of the set");
    let bytes = backup.read(&info.file_name).await.unwrap();
    close(db).await;
    // (The backup taken here is not a reservation of this database.)
    std::fs::remove_dir_all(path.parent().unwrap().join("backups")).unwrap();
    bytes
}

/// ADR-0042 段 B6b/B6c の受け入れ: on the two REAL sets, a reservation of one
/// set is not applied onto a database of the other, in both directions - even
/// though one downstream migration (same version, same content) is in both
/// histories. The database, its attachments and the reservation stay.
#[tokio::test]
async fn one_shared_downstream_migration_does_not_restore_across_the_two_sets() {
    for (existing, reserved) in [
        (MigrationSet::Standard, JOINER),
        (JOINER, MigrationSet::Standard),
    ] {
        let source = tempfile::tempdir().unwrap();
        let reservation = downstream_database(reserved, &source.path().join("app.sqlite3")).await;
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("app.sqlite3");
        downstream_database(existing, &db_path).await;

        let pending = BackupService::pending_restore_file(&db_path).unwrap();
        std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
        std::fs::write(&pending, &reservation).unwrap();
        let attachments = dir.path().join("attachments");
        std::fs::create_dir_all(&attachments).unwrap();
        std::fs::write(attachments.join("1"), b"a file of the existing database").unwrap();
        let db_before = std::fs::read(&db_path).unwrap();

        // The build that selected `reserved` starts on the wrong database.
        let manifest = manifest_of(reserved, &with_the_downstream_migration(reserved));
        let err = BackupService::apply_pending_restore_at_startup_with_attachments(
            &db_path,
            &manifest,
            Some(&attachments),
        )
        .await
        .expect_err("not applied onto the other set's database");
        assert!(!err.must_stop_startup(), "{existing:?}: {err}");
        let StartupRestoreError::NotApplied(BantoError::Validation { field_errors }) = err else {
            panic!("{existing:?}: expected NotApplied(Validation)");
        };
        assert!(
            field_errors[0]
                .message
                .contains("migration の組のものではありません"),
            "{existing:?}: {}",
            field_errors[0].message
        );
        assert_eq!(std::fs::read(&db_path).unwrap(), db_before, "{existing:?}");
        assert_eq!(
            std::fs::read(attachments.join("1")).unwrap(),
            b"a file of the existing database"
        );
        assert_eq!(std::fs::read_dir(&attachments).unwrap().count(), 1);
        assert_eq!(std::fs::read(&pending).unwrap(), reservation);

        // The start that follows stops at the migration check, on the
        // database that was not replaced.
        let db = Db::connect_sqlite(&db_path).await.unwrap();
        let err = run_migrations_of(&db, reserved)
            .await
            .expect_err("a database of the other set does not start");
        assert!(matches!(err, BantoError::Storage(_)), "{existing:?}: {err}");
        close(db).await;

        // Control: the same reservation IS applied onto a database of its
        // own set.
        let own = tempfile::tempdir().unwrap();
        let own_path = own.path().join("app.sqlite3");
        downstream_database(reserved, &own_path).await;
        let pending = BackupService::pending_restore_file(&own_path).unwrap();
        std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
        std::fs::write(&pending, &reservation).unwrap();
        let applied = BackupService::apply_pending_restore_at_startup(&own_path, &manifest)
            .await
            .unwrap();
        assert!(applied.is_some(), "{reserved:?}");
    }
}

/// The foundation services on a joining database: no `users` table and no
/// built-in `admin` row, in no-login mode.
#[tokio::test]
async fn the_foundation_services_work_without_users() {
    let dir = tempfile::tempdir().unwrap();
    let db = joiner_database(&dir.path().join("joiner.sqlite3")).await;

    // Settings.
    let settings = SettingsService::new(db.clone()).without_local_accounts();
    settings.set("app.title", "joiner").await.unwrap();
    assert_eq!(
        settings.get("app.title").await.unwrap().as_deref(),
        Some("joiner")
    );

    // Audit: the no-login session is marked as the built-in `admin`, and the
    // wiring has no row id to pass (`Startup.users` is `None`) - `actor_id`
    // is NULL, `actor_kind` is `local`. A person from the issuer is
    // `actor_uid`.
    let audit = AuditLogService::new(db.clone());
    let local = AuditActor::attribute(
        ActorSession {
            username: "local",
            account_id: None,
            account_uid: None,
            role: "admin",
            kind: "local",
            audit_as_builtin_admin: true,
        },
        None,
    );
    let person = AuditActor::shared_account("alice", "uid-alice", "editor");
    for actor in [&local, &person] {
        audit
            .try_record(AuditEntry::by(
                Some(actor),
                "tauri",
                "settings_change",
                "settings",
                Some("app.title"),
                Some(serde_json::json!({ "parentResource": "settings", "parentId": "app" })),
                "ok",
            ))
            .await
            .expect("an audit row on a joining database");
    }
    type Row = (
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
        String,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT actor_username, actor_id, actor_kind, actor_uid, record_resource, record_id \
         FROM audit_log ORDER BY id",
    )
    .fetch_all(db.as_sqlite().unwrap())
    .await
    .unwrap();
    let text = |s: &str| Some(s.to_string());
    assert_eq!(
        rows,
        vec![
            (
                text("admin"),
                None,
                text("local"),
                None,
                "settings".to_string(),
                "app".to_string()
            ),
            (
                text("alice"),
                None,
                text("account"),
                text("uid-alice"),
                "settings".to_string(),
                "app".to_string()
            ),
        ]
    );
    let listed = audit.list(Default::default()).await.unwrap();
    assert_eq!(listed.total_count, 2);

    // UI settings: the owners that are no account work as they are.
    for owner in [
        UiSettingsOwner::Local,
        UiSettingsOwner::Grant("viewer".to_string()),
    ] {
        let saved = settings.ui_put(&owner, "dock", "left", None).await.unwrap();
        let read = settings.ui_get(&owner, "dock").await.unwrap();
        assert_eq!(read.value.as_deref(), Some("left"));
        assert_eq!(read.revision, saved.revision);
        settings
            .ui_put(&owner, "dock", "right", Some(&saved.revision))
            .await
            .unwrap();
        settings.ui_delete(&owner, "dock", None).await.unwrap();
        assert_eq!(settings.ui_get(&owner, "dock").await.unwrap().value, None);
    }
    // `acct:<users.id>` is the standard set's owner of an account: there is
    // no `users.id` here, and the write is refused rather than stored
    // without its account (a person's own values are `sub:<account_uid>`,
    // below).
    settings
        .ui_put(&UiSettingsOwner::Account(1), "dock", "left", None)
        .await
        .expect_err("an `acct:` owner has no place in a joining database");
    let owners: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ui_settings")
        .fetch_one(db.as_sqlite().unwrap())
        .await
        .unwrap();
    assert_eq!(owners, 0);
    // A person who logged in through the issuer owns `sub:<account_uid>`
    // (段 B6d): the row carries the `account_uid`, another person's `sub` is
    // another owner, and no row is left over from the checks.
    let pool = db.as_sqlite().unwrap();
    let alice = UiSettingsOwner::Subject("uid-alice".to_string());
    let bob = UiSettingsOwner::Subject("uid-bob".to_string());
    let saved = settings.ui_put(&alice, "dock", "left", None).await.unwrap();
    settings
        .ui_put(&alice, "theme", "glass", Some("0"))
        .await
        .unwrap();
    let rows: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT owner, key, account_uid FROM ui_settings ORDER BY key")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(
        rows,
        ["dock", "theme"].map(|key| (
            "sub:uid-alice".to_string(),
            key.to_string(),
            Some("uid-alice".to_string())
        ))
    );
    assert_eq!(settings.ui_get(&bob, "dock").await.unwrap().value, None);
    settings
        .ui_put(&bob, "dock", "stolen", Some(&saved.revision))
        .await
        .expect_err("another person's revision does not open alice's row");
    settings.ui_put(&bob, "dock", "right", None).await.unwrap();
    let read = settings.ui_get(&alice, "dock").await.unwrap();
    assert_eq!(read.value.as_deref(), Some("left"));
    assert_eq!(read.revision, saved.revision);
    settings
        .ui_put(&alice, "dock", "top", Some(&saved.revision))
        .await
        .unwrap();
    settings
        .ui_put(
            &UiSettingsOwner::Subject(String::new()),
            "dock",
            "left",
            None,
        )
        .await
        .expect_err("a session without a `sub` owns nothing");
    for (owner, key) in [(&alice, "dock"), (&alice, "theme"), (&bob, "dock")] {
        settings.ui_delete(owner, key, None).await.unwrap();
    }
    let owners: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ui_settings")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(owners, 0);
    // The table's own rule.
    sqlx::query(
        "INSERT INTO ui_settings (owner, key, value, revision, account_uid) \
         VALUES ('sub:uid-alice', 'dock', 'left', 'r1', 'uid-alice')",
    )
    .execute(pool)
    .await
    .expect("a person's row carries the account_uid its owner names");
    for (owner, account_uid) in [
        ("sub:uid-alice", None),
        ("sub:uid-alice", Some("uid-bob")),
        ("local", Some("uid-alice")),
        ("acct:1", None),
    ] {
        sqlx::query(
            "INSERT INTO ui_settings (owner, key, value, revision, account_uid) \
             VALUES (?, 'other', 'v', 'r1', ?)",
        )
        .bind(owner)
        .bind(account_uid)
        .execute(pool)
        .await
        .expect_err("owner and account_uid must agree");
    }
    // [scaffold:config-drafts] begin
    // Config drafts: the targets are seeded and read.
    {
        use banto_admin_services::config_drafts::{
            ConfigDraftsService, ConfigEditor, ConfigTarget, ConfigTargetRegistry, PublishStamp,
            CONFIG_DRAFT_ABSENT_REVISION,
        };
        let target = ConfigTarget::new("layout", serde_json::json!({ "columns": 2 }), &[]).unwrap();
        let drafts = ConfigDraftsService::new(
            db.clone(),
            ConfigTargetRegistry::empty().register(target).unwrap(),
        );
        drafts.ensure_targets().await.unwrap();
        let published = drafts.published("layout").await.unwrap();
        assert_eq!(published.version, 0);
        assert_eq!(published.value, serde_json::json!({ "columns": 2 }));
        // A person who logged in through the issuer edits as
        // `sub:<account_uid>` (the REST router's `editor_of`): the lock
        // table of this set stores that holder, another person's `sub` is
        // another holder, and the history has no `users.id` to record.
        let editor = |sub: &str, name: &str| ConfigEditor {
            holder: format!("sub:{sub}"),
            name: name.to_string(),
        };
        let (alice, bob) = (editor("uid-alice", "alice"), editor("uid-bob", "bob"));
        drafts.lock_acquire("layout", &alice).await.unwrap();
        let holder: String = sqlx::query_scalar("SELECT holder FROM config_locks")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(holder, "sub:uid-alice");
        drafts
            .lock_acquire("layout", &bob)
            .await
            .expect_err("another person's `sub` does not hold alice's lock");
        let value = serde_json::json!({ "columns": 3 });
        let saved = drafts
            .draft_put(
                "layout",
                &alice,
                &value,
                CONFIG_DRAFT_ABSENT_REVISION,
                Some(&published.revision),
            )
            .await
            .unwrap();
        drafts
            .draft_put("layout", &bob, &value, &saved.revision, None)
            .await
            .expect_err("another person's `sub` does not write alice's draft");
        let stamp = PublishStamp {
            actor_username: "alice",
            actor_id: None,
            actor_kind: "account",
            origin: "rest",
            comment: None,
        };
        drafts
            .publish("layout", &alice, &saved.revision, &stamp)
            .await
            .unwrap();
        let published = drafts.published("layout").await.unwrap();
        assert_eq!((published.version, published.value), (1, value));
    }
    // [scaffold:config-drafts] end
    // [scaffold:attachments] begin
    // Attachments: a file is stored, listed and read back.
    {
        use banto_attachments::{AttachmentsService, NewAttachment};
        let attachments = AttachmentsService::new(db.clone(), dir.path().join("attachments"));
        let meta = attachments
            .upload(NewAttachment {
                resource: "orders".to_string(),
                resource_id: "1".to_string(),
                file_name: "note.txt".to_string(),
                created_by: Some("alice".to_string()),
                bytes: b"hello".to_vec(),
            })
            .await
            .expect("an attachment on a joining database");
        let listed = attachments.list_for_record("orders", "1").await.unwrap();
        assert_eq!(listed.len(), 1);
        let (_, body) = attachments.read_body(meta.id).await.unwrap();
        assert_eq!(body, b"hello");
    }
    // [scaffold:attachments] end
    // [scaffold:comments] begin
    // Record comments (Issue #1365): the joiner set's 0012 has the table. The
    // writer's id is the assertion's `sub`.
    {
        use banto_comments::{CommentAuthor, CommentsService, NewComment};
        let comments = CommentsService::new(db.clone());
        let written = comments
            .create(NewComment {
                resource: "orders".to_string(),
                resource_id: "1".to_string(),
                body: "hello".to_string(),
                author: CommentAuthor {
                    uid: Some("sub-alice".to_string()),
                    username: "alice".to_string(),
                    name: "Alice".to_string(),
                },
            })
            .await
            .expect("a comment on a joining database");
        assert!(written.is_author(Some("sub-alice")) && !written.is_author(Some("sub-bob")));
        let page = comments.list_for_record("orders", "1", None).await.unwrap();
        assert_eq!(page.rows, vec![written.clone()]);
        let edited = comments
            .update(written.id, written.version, "edited")
            .await
            .unwrap();
        comments.delete(edited.id, edited.version).await.unwrap();
    }
    // [scaffold:comments] end
    // Message overrides (Issue #1266): the joiner set's 0007 has the table,
    // and 0008 the added languages'.
    crate::message_overrides_tests::round_trip_on(&db).await;
    // The trash (Issue #1361): the joiner set's 0011 has the table.
    crate::trash_tests::round_trip_on(&db).await;
    close(db).await;
}

// The statements of the downstream procedure "move a person's UI settings
// from a standard database to a new joiner database" (ADR-0042 段 B6e). They
// are the ones written in docs/recipes/join-shared-identity.md (and its
// English pair): a change here is a change there.
const MOVE_ATTACH_OLD: &str = "ATTACH DATABASE ? AS old";
const MOVE_CREATE_MAP: &str = "CREATE TEMP TABLE ui_owner_map (\
     old_user_id INTEGER PRIMARY KEY, account_uid TEXT NOT NULL UNIQUE)";
const MOVE_COPY_CONFIRMED: &str =
    "INSERT INTO ui_settings (owner, key, value, revision, account_uid, updated_at) \
     SELECT 'sub:' || m.account_uid, s.key, s.value, s.revision, m.account_uid, s.updated_at \
     FROM old.ui_settings AS s JOIN ui_owner_map AS m ON s.user_id = m.old_user_id \
     WHERE true ON CONFLICT (owner, key) DO NOTHING";
const MOVE_LIST_UNCONFIRMED: &str = "SELECT u.id, u.username, s.key \
     FROM old.ui_settings AS s JOIN old.users AS u ON u.id = s.user_id \
     WHERE s.user_id NOT IN (SELECT old_user_id FROM ui_owner_map) \
     ORDER BY u.id, s.key";

/// 段 B6e: what the downstream docs say about a person's UI settings when an
/// app with its own accounts becomes a joining app.
///
/// - A standard database that is merely pointed at by a joining app cannot
///   take a person's row (`sub:` has no column there): the save fails as a
///   storage error (500 over REST), and nothing is written.
/// - The documented statements copy `acct:<users.id>` rows into a new joiner
///   database as `sub:<account_uid>` for the CONFIRMED pairs only. A person
///   of the same name without a confirmed pair gets nothing; their old rows
///   stay in the old file and are listed.
/// - Running the statements again later (a pair confirmed afterwards) adds
///   the new person's rows and does not put an old value over a newer one.
/// - The joiner database still has no `users`, and starts.
#[tokio::test]
async fn ui_settings_move_to_a_joiner_database_only_by_a_confirmed_mapping() {
    use crate::users::{Role, UsersService};

    let dir = tempfile::tempdir().unwrap();
    let old_path = dir.path().join("old.sqlite3");
    let old = Db::connect_sqlite(&old_path).await.unwrap();
    run_migrations_of(&old, MigrationSet::Standard)
        .await
        .unwrap();
    let users = UsersService::new(old.clone());
    let alice = users
        .create_user("alice", "password123", "Alice", Role::Editor)
        .await
        .unwrap();
    let bob = users
        .create_user("bob", "password123", "Bob", Role::Viewer)
        .await
        .unwrap();
    let old_settings = SettingsService::new(old.clone());
    let alice_dock = old_settings
        .ui_put(&UiSettingsOwner::Account(alice.id), "dock", "left", None)
        .await
        .unwrap();
    old_settings
        .ui_put(&UiSettingsOwner::Account(alice.id), "theme", "glass", None)
        .await
        .unwrap();
    old_settings
        .ui_put(&UiSettingsOwner::Account(bob.id), "dock", "right", None)
        .await
        .unwrap();

    // The app is switched to joining, but still on the old database.
    let at_issuer = UiSettingsOwner::Subject("uid-alice-at-issuer".to_string());
    let err = old_settings
        .ui_put(&at_issuer, "dock", "top", None)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Storage(_)), "{err}");
    assert_eq!(
        old_settings.ui_get(&at_issuer, "dock").await.unwrap().value,
        None
    );
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ui_settings")
        .fetch_one(old.as_sqlite().unwrap())
        .await
        .unwrap();
    assert_eq!(rows, 3, "the failed save wrote nothing");
    close(old).await;

    // The new database of the joiner set, and the documented statements on
    // ONE connection (ATTACH and the TEMP table belong to the connection).
    // Only alice's pair is confirmed. The issuer has a "bob" too - the same
    // name is not a pair.
    let path = dir.path().join("joiner.sqlite3");
    let db = joiner_database(&path).await;
    let settings = SettingsService::new(db.clone()).without_local_accounts();
    let bob_at_issuer = UiSettingsOwner::Subject("uid-bob-at-issuer".to_string());
    let mut conn = db.as_sqlite().unwrap().acquire().await.unwrap();
    sqlx::query(MOVE_ATTACH_OLD)
        .bind(old_path.to_str().unwrap())
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query(MOVE_CREATE_MAP)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ui_owner_map (old_user_id, account_uid) VALUES (?, ?)")
        .bind(alice.id)
        .bind("uid-alice-at-issuer")
        .execute(&mut *conn)
        .await
        .unwrap();
    // One person at the issuer is never given two old accounts' rows.
    sqlx::query("INSERT INTO ui_owner_map (old_user_id, account_uid) VALUES (?, ?)")
        .bind(bob.id)
        .bind("uid-alice-at-issuer")
        .execute(&mut *conn)
        .await
        .expect_err("two old accounts do not map to one person");
    let copied = sqlx::query(MOVE_COPY_CONFIRMED)
        .execute(&mut *conn)
        .await
        .unwrap();
    assert_eq!(copied.rows_affected(), 2);
    let unconfirmed: Vec<(i64, String, String)> = sqlx::query_as(MOVE_LIST_UNCONFIRMED)
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    assert_eq!(
        unconfirmed,
        [(bob.id, "bob".to_string(), "dock".to_string())],
        "bob's row stays in the old file, and is listed"
    );

    let rows: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT owner, key, account_uid FROM main.ui_settings ORDER BY key")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert_eq!(
        rows,
        ["dock", "theme"].map(|key| (
            "sub:uid-alice-at-issuer".to_string(),
            key.to_string(),
            Some("uid-alice-at-issuer".to_string())
        ))
    );
    // Alice finds her settings (the revision came along, so a conditional
    // write from it goes through); the issuer's bob finds none.
    let read = settings.ui_get(&at_issuer, "dock").await.unwrap();
    assert_eq!(read.value.as_deref(), Some("left"));
    assert_eq!(read.revision, alice_dock.revision);
    settings
        .ui_put(&at_issuer, "dock", "top", Some(&alice_dock.revision))
        .await
        .unwrap();
    assert_eq!(
        settings.ui_get(&bob_at_issuer, "dock").await.unwrap().value,
        None
    );

    // Later: bob's pair is confirmed, and the same statement runs again. It
    // adds bob's row and leaves alice's newer value alone.
    sqlx::query("INSERT INTO ui_owner_map (old_user_id, account_uid) VALUES (?, ?)")
        .bind(bob.id)
        .bind("uid-bob-at-issuer")
        .execute(&mut *conn)
        .await
        .unwrap();
    let copied = sqlx::query(MOVE_COPY_CONFIRMED)
        .execute(&mut *conn)
        .await
        .unwrap();
    assert_eq!(copied.rows_affected(), 1);
    sqlx::query("DETACH DATABASE old")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(
        settings
            .ui_get(&bob_at_issuer, "dock")
            .await
            .unwrap()
            .value
            .as_deref(),
        Some("right")
    );
    assert_eq!(
        settings
            .ui_get(&at_issuer, "dock")
            .await
            .unwrap()
            .value
            .as_deref(),
        Some("top")
    );

    // Nothing of the old accounts came along, and the app starts.
    assert!(!table_names(&db).await.contains(&"users".to_string()));
    check_for(&db, Wiring::Desktop, Remedy::Startup, JOINER)
        .await
        .expect("the joining database starts after the move");
    close(db).await;
}

/// The PostgreSQL side of the joiner set, on a real server: the migrations of
/// `migrations-joiner-postgres/` run, the database has no `users`, it starts
/// in no-login mode, and the foundation services write to it.
///
/// Skipped unless `BANTO_TEST_PG_URL` is set (CI's `app-postgres` job). The
/// test makes its own database under a name no other run uses, and drops
/// that one database - and only after it created it. It drops nothing before
/// it starts: the server behind the URL may be shared, and a database that is
/// already there is not this run's to remove (`CREATE DATABASE` fails on a
/// name that exists, and the test stops there). The `public` schema of the
/// URL's database is not touched.
#[cfg(feature = "postgres")]
#[tokio::test]
async fn pg_joiner_set_runs_on_postgres() {
    use sqlx::postgres::{PgConnectOptions, PgPool};
    use sqlx::ConnectOptions;
    use std::str::FromStr;

    let Ok(admin_url) = std::env::var("BANTO_TEST_PG_URL") else {
        eprintln!("pg_joiner_set: BANTO_TEST_PG_URL unset - skipping (no PostgreSQL server)");
        return;
    };
    // One name per run: the process id and the clock, so neither a parallel
    // run on the same server nor a leftover of an earlier one has it.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("the clock is after the epoch")
        .as_nanos();
    let database = format!("banto_joiner_set_{}_{nanos}", std::process::id());
    let admin = PgPool::connect(&admin_url)
        .await
        .expect("connect with BANTO_TEST_PG_URL");
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE \"{database}\""
    )))
    .execute(&admin)
    .await
    .expect("create this run's own database");
    // From here on the database is this run's: drop it whether the checks
    // pass or panic (the checks run as a task, so a panic comes back as a
    // value and the cleanup still runs).
    let url = PgConnectOptions::from_str(&admin_url)
        .expect("BANTO_TEST_PG_URL parses")
        .database(&database)
        .to_url_lossy()
        .to_string();
    let outcome = tokio::spawn(pg_joiner_set_checks(url)).await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP DATABASE \"{database}\" WITH (FORCE)"
    )))
    .execute(&admin)
    .await
    .expect("drop this run's own database");
    admin.close().await;
    if let Err(err) = outcome {
        std::panic::resume_unwind(err.into_panic());
    }
}

/// The checks of [`pg_joiner_set_runs_on_postgres`], on the database at `url`.
#[cfg(feature = "postgres")]
async fn pg_joiner_set_checks(url: String) {
    let db = Db::connect_postgres(&url).await.unwrap();
    prepare_joiner(db.clone()).await.unwrap();
    // A second start applies nothing and changes nothing.
    prepare_joiner(db.clone()).await.unwrap();
    let pool = db.as_postgres().unwrap();

    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables \
         WHERE table_schema = current_schema() ORDER BY table_name",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(!tables.contains(&"users".to_string()), "{tables:?}");
    for table in JOINER.required_tables() {
        assert!(tables.contains(&table.to_string()), "{table}: {tables:?}");
    }

    let started = check_for(&db, Wiring::Desktop, Remedy::Startup, JOINER)
        .await
        .expect("a new joining database starts");
    assert!(started.users.is_none());
    assert!(started.auth.disabled);
    let settings = SettingsService::new(db.clone()).without_local_accounts();
    settings
        .require_joiner_login(&require_login(), None, async { Ok(()) })
        .await
        .unwrap();
    for wiring in [Wiring::Desktop, HEADLESS] {
        let started = check_for(&db, wiring, Remedy::Startup, JOINER)
            .await
            .expect("login required, no `users`");
        assert!(!started.auth.disabled);
    }

    // Audit: the generated record scope and `actor_uid`.
    let person = AuditActor::shared_account("alice", "uid-alice", "editor");
    AuditLogService::new(db.clone())
        .try_record(AuditEntry::by(
            Some(&person),
            "rest",
            "settings_change",
            "settings",
            Some("app.title"),
            Some(serde_json::json!({ "parentResource": "settings", "parentId": "app" })),
            "ok",
        ))
        .await
        .expect("an audit row on a joining database");
    let row: (Option<i64>, Option<String>, String, String) =
        sqlx::query_as("SELECT actor_id, actor_uid, record_resource, record_id FROM audit_log")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        row,
        (
            None,
            Some("uid-alice".to_string()),
            "settings".to_string(),
            "app".to_string()
        )
    );

    // UI settings: an owner that is no account, and the table's own rule.
    let saved = settings
        .ui_put(&UiSettingsOwner::Local, "dock", "left", None)
        .await
        .unwrap();
    assert_eq!(
        settings
            .ui_get(&UiSettingsOwner::Local, "dock")
            .await
            .unwrap()
            .revision,
        saved.revision
    );
    settings
        .ui_put(&UiSettingsOwner::Account(1), "dock", "left", None)
        .await
        .expect_err("an `acct:` owner has no place in a joining database");
    // A person's own values (段 B6d): `sub:<account_uid>`, with the column.
    let alice = UiSettingsOwner::Subject("uid-alice".to_string());
    let bob = UiSettingsOwner::Subject("uid-bob".to_string());
    let first = settings.ui_put(&alice, "dock", "left", None).await.unwrap();
    let second = settings
        .ui_put(&alice, "dock", "right", Some(&first.revision))
        .await
        .unwrap();
    settings
        .ui_put(&alice, "theme", "glass", Some("0"))
        .await
        .unwrap();
    assert_eq!(settings.ui_get(&bob, "dock").await.unwrap().value, None);
    let read = settings.ui_get(&alice, "dock").await.unwrap();
    assert_eq!(read.value.as_deref(), Some("right"));
    assert_eq!(read.revision, second.revision);
    let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT owner, key, account_uid FROM ui_settings WHERE owner LIKE 'sub:%' ORDER BY key",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        ["dock", "theme"].map(|key| (
            "sub:uid-alice".to_string(),
            key.to_string(),
            Some("uid-alice".to_string())
        ))
    );
    settings.ui_delete(&alice, "theme", None).await.unwrap();
    settings
        .ui_delete(&alice, "dock", Some(&second.revision))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ui_settings (owner, key, value, revision, account_uid) \
         VALUES ('sub:uid-alice', 'dock', 'left', 'r1', 'uid-alice')",
    )
    .execute(pool)
    .await
    .expect("a person's row carries the account_uid its owner names");
    sqlx::query(
        "INSERT INTO ui_settings (owner, key, value, revision, account_uid) \
         VALUES ('sub:uid-alice', 'other', 'v', 'r1', 'uid-bob')",
    )
    .execute(pool)
    .await
    .expect_err("owner and account_uid must agree");

    // Message overrides (Issue #1266): the joiner set's 0007 and 0008
    // (the added languages), PostgreSQL.
    crate::message_overrides_tests::round_trip_on(&db).await;
    // The trash (Issue #1361): the joiner set's 0011, PostgreSQL.
    crate::trash_tests::round_trip_on(&db).await;

    pool.close().await;
}
