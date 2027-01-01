//! Unit tests for the Tauri command layer (split out of `lib.rs`, Issue #820).
//!
//! Loaded by `#[cfg(test)] mod tests;` in `lib.rs`; private items stay
//! reachable through `use super::*`.

use super::*;

// [scaffold:config-drafts] begin
// Issue #938: the `config_*` commands (`src/tests/config_drafts.rs`).
mod config_drafts;
// [scaffold:config-drafts] end
// Issue #793: `server_apply` with writes of the stopped listener still
// running (`src/tests/server_writes.rs`).
mod server_writes;
// Issue #1071 / ADR-0040: the `banto-doc` scheme and `local_document_open`
// (`src/tests/local_documents.rs`).
mod local_documents;
// Issue #1071: the settings screen's documents folder
// (`src/tests/documents_setting.rs`).
mod documents_setting;
// Issue #1266 / ADR-0044: the `message_overrides_*` commands
// (`src/tests/message_overrides.rs`).
mod message_overrides;
// Issue #1363: `sessions_list`, `sessions_revoke` and `users_end_sessions`
// (`src/tests/sessions.rs`).
mod sessions;
// Issue #1361: `trash_resources`, `trash_list` and `trash_purge`
// (`src/tests/trash.rs`).
mod trash;
// [scaffold:comments] begin
// Issue #1365: the `comments_*` commands (`src/tests/comments.rs`).
mod comments;
// [scaffold:comments] end

/// [`auth_config_apply_with_permissions_body`] without permissions,
/// returning just the settings (most tests do not care about them).
async fn auth_config_apply_body(
    state: &AppState,
    disabled: bool,
    disabled_role: &str,
) -> Result<AuthSettings, BantoError> {
    Ok(
        auth_config_apply_with_permissions_body(state, disabled, disabled_role, None)
            .await?
            .settings,
    )
}

use std::path::PathBuf;

impl AppState {
    /// Install `session` as if a session-changing command had written it
    /// (advancing `seq`, Issue #260 I-11).
    fn set_session_for_test(&self, session: Option<DesktopSession>) {
        let mut slot = self.auth.lock().expect("auth mutex poisoned");
        slot.session = session;
        slot.seq += 1;
    }
}

/// The `UsersService` wiring of `run()` (ADR-0034 §4): the grants' fixed ids
/// are reserved as account names, on top of the built-in `admin`.
macro_rules! wired_users {
    ($pool:expr) => {
        UsersService::new($pool.clone()).with_reserved_usernames(
            admin_template_core::startup::reserved_usernames(&SettingsService::new($pool.clone())),
        )
    };
}
// [scaffold:config-drafts] begin

/// The one target of a test state's `config_drafts` (Issue #938).
const CONFIG_TEST_TARGET: &str = "plc.line1";

/// The `ConfigDraftsService` of a test state: built and seeded like
/// `admin_template_core::open_config_drafts` does at startup, but with ONE
/// registered target ([`CONFIG_TEST_TARGET`], with a secret path). The
/// template itself registers none (`admin_template_core::config_targets`),
/// and a command cannot be exercised without a target; this stands for what
/// a derived app registers. A macro, like [`wired_users`]: this crate cannot
/// name the pool's type.
macro_rules! config_drafts_for_tests {
    ($pool:expr) => {{
        use admin_template_core::config_drafts::{ConfigTarget, ConfigTargetRegistry};
        let target = ConfigTarget::new(
            CONFIG_TEST_TARGET,
            serde_json::json!({"limit": 1, "secret": "s0"}),
            &["/secret"],
        )
        .expect("the test target");
        let targets = ConfigTargetRegistry::empty()
            .register(target)
            .expect("register the test target");
        let service = ConfigDraftsService::new($pool.clone(), targets);
        service
            .ensure_targets()
            .await
            .expect("seed the test target");
        service
    }};
}
// [scaffold:config-drafts] end

/// The startup check of `run()` on a new database, then the database put in
/// the LOGIN-REQUIRED mode with no account yet - the baseline most tests
/// here build on (they are about account sessions: each creates its accounts
/// and logs them in). The app itself cannot produce that state (requiring
/// login needs an administrator, ADR-0034 §6), so it is written directly.
/// [`new_database_state`] is the state a real first launch has: no login.
///
/// A macro, like [`wired_users`]: this crate cannot name the pool's type.
/// Evaluates to the built-in row's id.
macro_rules! started_for_tests {
    ($pool:expr) => {{
        let settings = SettingsService::new($pool.clone());
        // A second state on the same file (two processes sharing a database)
        // finds the mode already written by the first.
        let new = settings
            .get("auth.disabled")
            .await
            .expect("settings")
            .as_deref()
            == Some("true");
        if new {
            admin_template_core::startup::check(
                &$pool,
                admin_template_core::startup::Wiring::Desktop,
            )
            .await
            .expect("the startup check passes on a new database");
            settings
                .set("auth.disabled", "false")
                .await
                .expect("login required, for the tests");
        }
        wired_users!($pool)
            .check_startup()
            .await
            .expect("the built-in row")
            .builtin_admin_id
    }};
}

/// Put `state` where a first launch leaves a new database (ADR-0034 §5), with
/// the no-login session's role `role`: the mode stored, the embedded server's
/// `AuthState` in it, and the local session installed with its synthetic
/// `login` row - what `run()`'s bootstrap does. `seq` advances once.
async fn start_in_no_login_mode(state: &AppState, role: Role) {
    let config = AuthSettings {
        disabled: true,
        disabled_role: role,
        ..AuthSettings::default()
    };
    state
        .settings
        .set_auth_config(&config)
        .await
        .expect("no-login mode needs no account");
    apply_mode_to_rest_sessions(&state.rest_auth, true);
    let local = local_identity(role);
    record_local_login(&state.audit, state.builtin_admin_id, &local).await;
    state.set_session_for_test(Some(DesktopSession::AuthDisabledLocal(local)));
}

/// [`app_state`] as a real first launch leaves it: no login, as `admin`.
async fn new_database_state() -> AppState {
    let state = app_state().await;
    start_in_no_login_mode(&state, Role::Admin).await;
    state
}

/// The trash wiring of a test state (Issue #1361), over the same database,
/// assembled from the same parts as `run()`'s - and like the state's own
/// `items`, without `with_trash()`. `attachments_dir` is where the state's
/// `AttachmentsService` keeps its files.
fn trash_for_tests(
    resources: AppResources,
    events: &broadcast::Sender<ServerEvent>,
    attachments_dir: PathBuf,
) -> TrashWiring {
    // Nothing reads it when the app has no attachments.
    let _ = &attachments_dir;
    let pool = resources.db().clone();
    TrashWiring::new(TrashParts {
        // [scaffold:items] begin
        items: ItemsService::new(pool.clone()).with_events(events.clone()),
        // [scaffold:items] end
        resources,
        // [scaffold:attachments] begin
        attachments: AttachmentsService::new(pool.clone(), attachments_dir),
        // [scaffold:attachments] end
        // [scaffold:comments] begin
        comments: admin_template_core::comment_wiring::CommentsService::new(pool.clone()),
        // [scaffold:comments] end
        audit: AuditLogService::new(pool.clone()),
        events: events.clone(),
        origin: "tauri",
    })
}

/// A minimal [`AppState`] over an in-memory DB, no running server, and a
/// dummy REST verifier - just enough state to exercise command bodies
/// (like [`change_own_password`]) that only touch the service handles.
async fn app_state() -> AppState {
    let pool = admin_template_core::db::init_db_memory()
        .await
        .expect("init_db_memory");
    let events = event_channel();
    // What `run()` reads once at startup (ADR-0034 §3), through the same
    // startup check.
    let builtin_admin_id = started_for_tests!(pool);
    AppState {
        audit_export_dir: None,
        // [scaffold:items] begin
        items: ItemsService::new(pool.clone()).with_events(events.clone()),
        exports_dir: PathBuf::from("unused-in-tests").join("exports"),
        // [scaffold:items] end
        // [scaffold:comments] begin
        comments: admin_template_core::comment_wiring::CommentsService::new(pool.clone()),
        // [scaffold:comments] end
        resources: AppResources::new(&pool, &events),
        // [scaffold:config-drafts] begin
        config_drafts: config_drafts_for_tests!(pool),
        // [scaffold:config-drafts] end
        message_overrides: admin_template_core::open_message_overrides(&pool)
            .expect("the message catalog"),
        trash: trash_for_tests(
            AppResources::new(&pool, &events),
            &events,
            PathBuf::from("unused-in-tests").join("attachments"),
        ),
        auth: Mutex::new(AuthSlot::default()),
        firewall_change_running: std::sync::atomic::AtomicBool::new(false),
        auth_config_lock: AsyncMutex::new(()),
        builtin_admin_id,
        auth_io: AuthIo::production(&wired_users!(pool), &SettingsService::new(pool.clone())),
        users: wired_users!(pool),
        settings: SettingsService::new(pool.clone()),
        events,
        // Issue #204: the production wiring, so cross-transport tests
        // exercise the same session re-check the embedded server uses.
        rest_auth: user_auth_state(wired_users!(pool), AuditLogService::new(pool.clone()))
            .with_builtin_admin_id(builtin_admin_id),
        server: AsyncMutex::new(ServerSlot::new(None, None)),
        reach_check: ReachCheckState::new(),
        audit: AuditLogService::new(pool.clone()),
        backup: BackupService::new(
            PathBuf::from("unused-in-tests").join("admin-template.sqlite3"),
            pool.clone(),
        ),
        system_info: SystemInfoService::new(pool.clone()),
        // ADR-0013: no probe wired in this minimal test state - these
        // tests exercise command bodies that never touch `metrics`.
        metrics: None,
        attachments: AttachmentsService::new(
            pool,
            PathBuf::from("unused-in-tests").join("attachments"),
        ),
        attachments_dir: PathBuf::from("unused-in-tests").join("attachments"),
        started_at: std::time::Instant::now(),
    }
}

/// Like [`app_state`], but backed by a REAL on-disk db in a fresh temp
/// directory rather than `:memory:` - required for the M17 backup tests
/// below, since `BackupService::create`'s `VACUUM INTO` silently writes
/// nothing when its source pool is `:memory:` (see
/// `admin_template_core::backup`'s test module doc comment for the
/// empirically-verified reason). The returned `TempDir` guard must be
/// kept alive by the caller for as long as `AppState` is still in use.
async fn app_state_with_tempdir() -> (AppState, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = app_state_in(&dir).await;
    (state, dir)
}

/// The [`AppState`] of [`app_state_with_tempdir`], over the DB file in
/// `dir`. Every call opens its OWN pool on that file, so two states built
/// from the same `dir` stand for two app processes sharing one database
/// (Issue #204's cross-process session tests).
async fn app_state_in(dir: &tempfile::TempDir) -> AppState {
    let db_path = dir.path().join("admin-template.sqlite3");
    let pool = admin_template_core::db::init_db(&db_path)
        .await
        .expect("init_db");
    let events = event_channel();
    // What `run()` reads once at startup (ADR-0034 §3), through the same
    // startup check.
    let builtin_admin_id = started_for_tests!(pool);
    AppState {
        audit_export_dir: None,
        // [scaffold:items] begin
        items: ItemsService::new(pool.clone()).with_events(events.clone()),
        exports_dir: dir.path().join("exports"),
        // [scaffold:items] end
        // [scaffold:comments] begin
        comments: admin_template_core::comment_wiring::CommentsService::new(pool.clone()),
        // [scaffold:comments] end
        resources: AppResources::new(&pool, &events),
        // [scaffold:config-drafts] begin
        config_drafts: config_drafts_for_tests!(pool),
        // [scaffold:config-drafts] end
        message_overrides: admin_template_core::open_message_overrides(&pool)
            .expect("the message catalog"),
        trash: trash_for_tests(
            AppResources::new(&pool, &events),
            &events,
            dir.path().join("attachments"),
        ),
        auth: Mutex::new(AuthSlot::default()),
        firewall_change_running: std::sync::atomic::AtomicBool::new(false),
        auth_config_lock: AsyncMutex::new(()),
        builtin_admin_id,
        auth_io: AuthIo::production(&wired_users!(pool), &SettingsService::new(pool.clone())),
        users: wired_users!(pool),
        settings: SettingsService::new(pool.clone()),
        events,
        // Issue #204: the production wiring, so cross-transport tests
        // exercise the same session re-check the embedded server uses.
        rest_auth: user_auth_state(wired_users!(pool), AuditLogService::new(pool.clone()))
            .with_builtin_admin_id(builtin_admin_id),
        server: AsyncMutex::new(ServerSlot::new(None, None)),
        reach_check: ReachCheckState::new(),
        audit: AuditLogService::new(pool.clone()),
        backup: BackupService::new(db_path, pool.clone())
            .with_migrations(admin_template_core::db::sqlite_migration_manifest()),
        system_info: SystemInfoService::new(pool.clone()),
        metrics: None,
        attachments: AttachmentsService::new(pool, dir.path().join("attachments")),
        attachments_dir: dir.path().join("attachments"),
        started_at: std::time::Instant::now(),
    }
}

/// Spec M14: the Tauri-side self-service password change must be
/// recorded as `password_change` (actor = entity = the caller), and the
/// entry's `detail` must never carry the password.
#[tokio::test]
async fn change_own_password_is_recorded_as_password_change() {
    let state = app_state().await;
    let owner = state
        .users
        .create_user("owner", "password123", "オーナー", Role::Admin)
        .await
        .expect("create admin");
    let owner_id = owner.id;
    state.set_session_for_test(Some(DesktopSession::Account(owner)));

    change_own_password(&state, "password123", "newpassword1")
        .await
        .expect("change_own_password should succeed");

    let result = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = result
        .rows
        .iter()
        .find(|r| r.action == "password_change")
        .unwrap_or_else(|| panic!("expected a password_change entry, got {:?}", result.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("owner"));
    assert_eq!(entry.actor_role.as_deref(), Some("admin"));
    assert_eq!(entry.resource, "users");
    assert_eq!(
        entry.entity_id.as_deref(),
        Some(owner_id.to_string().as_str())
    );
    assert_eq!(entry.origin, "tauri");
    assert_eq!(entry.result, "ok");
    assert_eq!(entry.detail, None, "detail must never carry the password");
}

/// A FAILED password change (wrong current password) must record
/// nothing - only the success path is a completed security event.
#[tokio::test]
async fn failed_change_own_password_records_nothing() {
    let state = app_state().await;
    let owner = state
        .users
        .create_user("owner", "password123", "オーナー", Role::Admin)
        .await
        .expect("create admin");
    state.set_session_for_test(Some(DesktopSession::Account(owner)));

    change_own_password(&state, "not-the-password", "newpassword1")
        .await
        .expect_err("wrong current password should fail");

    let result = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    assert!(
        result.rows.iter().all(|r| r.action != "password_change"),
        "a failed change must not be recorded as password_change: {:?}",
        result.rows
    );
}

// [scaffold:items] begin
// --- M15: CSV import -----------------------------------------------------
//
// D1-d/PR-D2: the whole M15 suite exercises `items_import_body`, so it is
// items-only and travels with the `items` remover.

/// `editor` can import; a mixed create+update batch succeeds and is
/// recorded as exactly ONE `action: "import"` audit entry (spec M15:
/// "件数サマリ付き1件記録"), with a `{created,updated}` summary detail
/// and no `entityId`.
#[tokio::test]
async fn items_import_records_one_audit_entry_on_success() {
    let state = app_state().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));

    let existing = state
        .items
        .create(ItemInput {
            name: "Existing".to_string(),
            price: 10,
            stock: 1,
            version: None,
        })
        .await
        .expect("seed create");

    let result = items_import_body(
        &state,
        vec![
            ItemImportRow {
                id: Some(existing.id),
                name: "Updated".to_string(),
                price: 20,
                stock: 2,
            },
            ItemImportRow {
                id: None,
                name: "Brand New".to_string(),
                price: 30,
                stock: 3,
            },
        ],
    )
    .await
    .expect("items_import_body should succeed");
    assert_eq!(result.created, 1);
    assert_eq!(result.updated, 1);
    assert!(result.errors.is_empty());

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entries: Vec<_> = audit.rows.iter().filter(|r| r.action == "import").collect();
    assert_eq!(
        entries.len(),
        1,
        "expected exactly one import entry, got {:?}",
        audit.rows
    );
    let entry = entries[0];
    assert_eq!(entry.actor_username.as_deref(), Some("editor"));
    assert_eq!(entry.actor_role.as_deref(), Some("editor"));
    assert_eq!(entry.resource, "items");
    assert_eq!(entry.entity_id, None);
    assert_eq!(entry.origin, "tauri");
    assert_eq!(entry.result, "ok");
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail should be set")).unwrap();
    assert_eq!(detail, serde_json::json!({ "created": 1, "updated": 1 }));
}

/// A per-row validation error rolls the whole batch back - including the
/// otherwise-valid row in the same batch - and is recorded as a single
/// `result: "failed"` entry summarizing the error count (spec M15).
#[tokio::test]
async fn items_import_validation_error_rolls_back_and_is_recorded_as_failed() {
    let state = app_state().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));

    // `app_state()` is backed by `init_db_memory` (spec §12), which
    // seeds 1,000 demo rows - capture that baseline rather than
    // asserting an absolute `0` below, since this test cares about "did
    // the import add anything", not "is the table empty".
    let before = state
        .items
        .list(ListParams::default())
        .await
        .expect("list")
        .total_count;

    let result = items_import_body(
        &state,
        vec![
            ItemImportRow {
                id: None,
                name: "Valid".to_string(),
                price: 10,
                stock: 1,
            },
            ItemImportRow {
                id: None,
                name: "".to_string(), // fails validation
                price: 1,
                stock: 1,
            },
        ],
    )
    .await
    .expect("items_import_body should return Ok with row errors, not Err");
    assert_eq!(result.created, 0);
    assert_eq!(result.updated, 0);
    assert_eq!(result.errors.len(), 1);

    let list = state.items.list(ListParams::default()).await.expect("list");
    assert_eq!(
        list.total_count, before,
        "a rolled-back import must not leave partial rows"
    );

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "import")
        .unwrap_or_else(|| panic!("expected an import entry, got {:?}", audit.rows));
    assert_eq!(entry.result, "failed");
    assert_eq!(entry.actor_username.as_deref(), Some("editor"));
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail should be set")).unwrap();
    assert_eq!(detail, serde_json::json!({ "errorCount": 1 }));
}

/// `viewer` cannot import (spec M15: editor+ only, same `require_role`
/// floor as `items_create`/`update`/`delete`).
#[tokio::test]
async fn viewer_cannot_import_items() {
    let state = app_state().await;
    let viewer = state
        .users
        .create_user("viewer", "password123", "閲覧者", Role::Viewer)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(viewer)));
    let before = state
        .items
        .list(ListParams::default())
        .await
        .expect("list")
        .total_count;

    let err = items_import_body(
        &state,
        vec![ItemImportRow {
            id: None,
            name: "Nope".to_string(),
            price: 1,
            stock: 1,
        }],
    )
    .await
    .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden));

    let list = state.items.list(ListParams::default()).await.expect("list");
    assert_eq!(
        list.total_count, before,
        "a forbidden import must not touch the table"
    );
}

/// Issue #793 S2 (review of #843), the Tauri twin of REST's
/// `an_import_is_refused_when_its_editor_is_demoted_while_the_body_is_open`:
/// REST decides the role again once the rows are in, because a body over
/// 2 MiB reaches its handler after the guards. A Tauri command has no such
/// wait - it holds its rows before `require_role` runs - so the same account
/// change gives the same result with no extra check: an editor demoted after
/// logging in is refused (a role change ends the account's sessions, Issue
/// #204), nothing is imported and no `import` row is written.
#[tokio::test]
async fn items_import_decides_on_the_account_as_it_is_when_the_rows_are_in() {
    let state = app_state().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    let editor_id = editor.id;
    state.set_session_for_test(Some(DesktopSession::Account(editor)));
    let before = state
        .items
        .list(ListParams::default())
        .await
        .expect("list")
        .total_count;

    state
        .users
        .update_user(editor_id, "編集者", Role::Viewer)
        .await
        .expect("demote");

    let result = items_import_body(
        &state,
        vec![ItemImportRow {
            id: None,
            name: "Nope".to_string(),
            price: 1,
            stock: 1,
        }],
    )
    .await;
    assert!(
        matches!(result, Err(BantoError::Unauthorized)),
        "{result:?}"
    );

    let list = state.items.list(ListParams::default()).await.expect("list");
    assert_eq!(list.total_count, before, "a refused import writes nothing");
    let audit = state.audit.list(ListParams::default()).await.unwrap();
    assert!(
        audit.rows.iter().all(|row| row.action != "import"),
        "{:?}",
        audit.rows
    );
}
// [scaffold:items] end

#[tokio::test]
async fn machine_tokens_admin_only_and_audit_both_outcomes() {
    let state = app_state().await;
    let tokens = MachineTokens::new(&state.settings, true);
    let viewer = state
        .users
        .create_user("viewer", "password123", "閲覧者", Role::Viewer)
        .await
        .unwrap();
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .unwrap();
    let input = || MachineTokenInput {
        name: "terminal".into(),
        role: Role::Viewer,
        expires_at: None,
    };
    state.set_session_for_test(Some(DesktopSession::Account(viewer)));
    assert!(matches!(
        machine_tokens_issue_body(&state, tokens.clone(), input()).await,
        Err(BantoError::Forbidden)
    ));
    assert!(matches!(
        machine_tokens_revoke_body(&state, tokens.clone(), "unknown").await,
        Err(BantoError::Forbidden)
    ));
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    let issued = machine_tokens_issue_body(&state, tokens.clone(), input())
        .await
        .unwrap();
    tokens.authenticate(&issued.token).await.unwrap();
    machine_tokens_revoke_body(&state, tokens.clone(), &issued.info.id)
        .await
        .unwrap();
    assert!(tokens.authenticate(&issued.token).await.is_err());
    let log = state.audit.list(ListParams::default()).await.unwrap();
    let rows = log
        .rows
        .iter()
        .filter(|e| e.resource == "machine_tokens" && e.origin == "tauri");
    for (action, count) in [("denied", 2), ("create", 1), ("delete", 1)] {
        assert_eq!(rows.clone().filter(|e| e.action == action).count(), count);
    }
}

#[tokio::test]
async fn audit_log_export_requires_admin_and_records_the_snapshot_size() {
    let (mut state, app) = app_state_with_tempdir().await;
    let viewer = state
        .users
        .create_user("viewer", "password123", "閲覧者", Role::Viewer)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(viewer)));
    assert!(matches!(
        audit_log_export_body(&state, ListParams::default()).await,
        Err(BantoError::Forbidden)
    ));

    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    assert!(audit_log_export_body(&state, ListParams::default())
        .await
        .unwrap()
        .is_none());
    let private = tempfile::tempdir().unwrap();
    let shared = app.path().join("exports");
    std::fs::create_dir_all(&shared).unwrap();
    assert!(audit_destination(app.path(), &shared).is_none());
    state.audit_export_dir = audit_destination(app.path(), private.path());
    let response = audit_log_export_body(&state, ListParams::default())
        .await
        .unwrap()
        .unwrap();
    assert!(response
        .rows
        .iter()
        .any(|r| r.action == "denied" && r.resource == "audit_log" && r.origin == "tauri"));
    assert!(!response.rows.iter().any(|r| r.action == "export"));
    let log = state.audit.list(ListParams::default()).await.unwrap();
    let releases: Vec<_> = log.rows.iter().filter(|r| r.action == "export").collect();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0].actor_username.as_deref(), Some("manager"));
    assert_eq!(releases[0].origin, "tauri");
    assert_eq!(releases[0].resource, "audit_log");
    assert_eq!(
        releases[0].detail,
        Some(serde_json::json!({"rowCount":response.total_count}).to_string())
    );
    let saved = audit_log_save_csv_body(&state, "header").await.unwrap();
    assert_eq!(std::fs::read_to_string(saved).unwrap(), "header");
    assert_eq!(std::fs::read_dir(&shared).unwrap().count(), 0);
    let viewer = state
        .users
        .create_user("next", "password123", "次の閲覧者", Role::Viewer)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(viewer)));
    assert!(matches!(
        audit_log_save_csv_body(&state, "refused").await,
        Err(BantoError::Forbidden)
    ));
    assert_eq!(std::fs::read_dir(private.path()).unwrap().count(), 1);
}

// --- M17: SQLite backup/restore -------------------------------------------

/// `admin` can create a backup, and it is recorded as `action: "backup"`
/// with `entityId` = the created file name (spec M17).
#[tokio::test]
async fn backups_create_records_a_backup_audit_entry() {
    let (state, _dir) = app_state_with_tempdir().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));

    let info = backups_create_body(&state)
        .await
        .expect("backups_create_body should succeed");
    assert!(info.file_name.starts_with("banto-"));
    assert!(info.size_bytes > 0);

    let listed = state.backup.list().await.expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].file_name, info.file_name);

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "backup")
        .unwrap_or_else(|| panic!("expected a backup entry, got {:?}", audit.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("manager"));
    assert_eq!(entry.resource, "backups");
    assert_eq!(entry.entity_id.as_deref(), Some(info.file_name.as_str()));
    assert_eq!(entry.origin, "tauri");
    assert_eq!(entry.result, "ok");
}

/// Issue #1162: a backup that cannot be completed is recorded as the same
/// `backup` action with `result: "failed"` - the row REST's `POST
/// /api/backups` writes (conventions section 1).
#[tokio::test]
async fn a_failed_backup_is_recorded_in_the_audit_log() {
    let (state, dir) = app_state_with_tempdir().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    // A file where the backup directory goes: the run cannot even start.
    std::fs::write(dir.path().join("backups"), b"in the way").expect("block the directory");

    backups_create_body(&state)
        .await
        .expect_err("the backup must fail");

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "backup")
        .unwrap_or_else(|| panic!("expected a backup entry, got {:?}", audit.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("manager"));
    assert_eq!(entry.resource, "backups");
    assert_eq!(entry.entity_id, None);
    assert_eq!(entry.origin, "tauri");
    assert_eq!(entry.result, "failed");
}

#[tokio::test]
async fn postgres_backups_guard_precedes_availability() {
    let state = app_state().await;
    state.set_session_for_test(None);
    assert!(matches!(
        postgres_backups_create_body(&state).await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        postgres_backups_list_body(&state).await,
        Err(BantoError::Unauthorized)
    ));
    for (name, role) in [("edpg", Role::Editor), ("viewpg", Role::Viewer)] {
        let user = state
            .users
            .create_user(name, "password123", name, role)
            .await
            .unwrap();
        state.set_session_for_test(Some(DesktopSession::Account(user)));
        assert!(matches!(
            postgres_backups_create_body(&state).await,
            Err(BantoError::Forbidden)
        ));
        assert!(matches!(
            postgres_backups_list_body(&state).await,
            Err(BantoError::Forbidden)
        ));
    }
    let admin = state
        .users
        .create_user("manager", "password123", "manager", Role::Admin)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    assert!(!postgres_backups_list_body(&state).await.unwrap().available);
    assert!(matches!(
        postgres_backups_create_body(&state).await,
        Err(BantoError::BadRequest(_))
    ));
    let rows = state.audit.list(ListParams::default()).await.unwrap().rows;
    let rows: Vec<_> = rows.iter().filter(|r| r.resource == "backups").collect();
    assert_eq!(rows.len(), 4);
    assert!(rows
        .iter()
        .all(|r| r.action == "denied" && r.origin == "tauri"));
}

fn keeping(keep_count: Option<i64>) -> BackupSettingsUpdate {
    BackupSettingsUpdate {
        keep_count,
        ..Default::default()
    }
}

/// Issue #1356: the desktop answers the age of the last backup to an admin
/// only, and records the refusals like REST.
#[tokio::test]
async fn backup_status_is_for_admins_and_not_audited() {
    let (state, _dir) = app_state_with_tempdir().await;
    assert!(matches!(
        backups_status_body(&state).await,
        Err(BantoError::Unauthorized)
    ));
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create_user");
    for (name, role) in [("editor", Role::Editor), ("viewer", Role::Viewer)] {
        let user = state
            .users
            .create_user(name, "password123", name, role)
            .await
            .expect("create_user");
        state.set_session_for_test(Some(DesktopSession::Account(user)));
        assert!(matches!(
            backups_status_body(&state).await,
            Err(BantoError::Forbidden)
        ));
    }
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    let status = backups_status_body(&state).await.expect("status");
    assert!(status.last_backup_at.is_none() && !status.due);
    let created = backups_create_body(&state).await.expect("create");
    let status = backups_status_body(&state).await.expect("status");
    assert_eq!(status.last_backup_at, Some(created.created_at));
    assert_eq!(status.elapsed_days, Some(0));

    let rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    let denied = rows
        .iter()
        .filter(|r| r.action == "denied" && r.resource == "backups")
        .count();
    assert_eq!(denied, 2);
}

/// Issue #1331: the desktop setting and the clean-up write REST's rows with
/// `origin: "tauri"`; below `admin` the setting is neither read nor written.
#[tokio::test]
async fn a_saved_keep_count_deletes_older_backups_after_a_creation() {
    let (state, _dir) = app_state_with_tempdir().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create_user");
    for (name, role) in [("editor", Role::Editor), ("viewer", Role::Viewer)] {
        let user = state
            .users
            .create_user(name, "password123", name, role)
            .await
            .expect("create_user");
        state.set_session_for_test(Some(DesktopSession::Account(user)));
        assert!(matches!(
            backups_config_get_body(&state).await,
            Err(BantoError::Forbidden)
        ));
        assert!(matches!(
            backups_config_set_body(&state, keeping(Some(1))).await,
            Err(BantoError::Forbidden)
        ));
    }
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    assert_eq!(
        backups_config_get_body(&state).await.unwrap().keep_count,
        None
    );
    let first = backups_create_body(&state).await.expect("create");
    assert!(matches!(
        backups_config_set_body(&state, keeping(Some(1001))).await,
        Err(BantoError::Validation { .. })
    ));
    let saved = backups_config_set_body(&state, keeping(Some(1)))
        .await
        .unwrap();
    assert_eq!(saved.keep_count, Some(1));
    let second = backups_create_body(&state).await.expect("create");
    let listed = state.backup.list().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].file_name, second.file_name);

    let mut rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.sort_by_key(|r| r.id);
    let denied = rows
        .iter()
        .filter(|r| r.action == "denied" && r.resource == "settings")
        .count();
    assert_eq!(denied, 4);
    let save = rows
        .iter()
        .find(|r| r.action == "settings_change")
        .expect("settings_change");
    assert_eq!(save.origin, "tauri");
    assert_eq!(
        save.detail.as_deref(),
        Some(r#"{"backupKeepCount":1,"backupReminderDays":7}"#)
    );
    let at = rows.iter().position(|r| r.action == "delete").unwrap();
    assert_eq!(rows[at - 1].action, "backup");
    assert_eq!(
        rows[at - 1].entity_id.as_deref(),
        Some(second.file_name.as_str())
    );
    assert_eq!(rows[at].resource, "backups");
    assert_eq!(rows[at].origin, "tauri");
    assert_eq!(rows[at].result, "ok");
    assert_eq!(
        rows[at].entity_id.as_deref(),
        Some(first.file_name.as_str())
    );
    let detail: serde_json::Value =
        serde_json::from_str(rows[at].detail.as_deref().unwrap()).unwrap();
    assert_eq!(
        detail,
        serde_json::json!({ "sizeBytes": first.size_bytes, "reason": "retention", "keep": 1 })
    );
}

/// Issue #1331: the desktop delete writes REST's row with `origin: "tauri"`,
/// and is refused (and recorded as denied) below `admin`.
#[tokio::test]
async fn backups_delete_is_for_admins_and_is_recorded() {
    let (state, _dir) = app_state_with_tempdir().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(admin.clone())));
    let info = backups_create_body(&state).await.expect("create");

    let viewer = state
        .users
        .create_user("viewer", "password123", "閲覧者", Role::Viewer)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(viewer)));
    let err = backups_delete_body(&state, &info.file_name, &info.version)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden));
    let err = postgres_backups_delete_body(&state, "00000000-0000-0000-0000-000000000001")
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden));
    assert_eq!(state.backup.list().await.unwrap().len(), 1);

    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    backups_delete_body(&state, &info.file_name, &info.version)
        .await
        .expect("delete");
    assert!(state.backup.list().await.unwrap().is_empty());

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let denied = audit.rows.iter().filter(|r| r.action == "denied").count();
    assert_eq!(denied, 2);
    let deletes: Vec<_> = audit.rows.iter().filter(|r| r.action == "delete").collect();
    assert_eq!(deletes.len(), 1, "{:?}", audit.rows);
    assert_eq!(deletes[0].resource, "backups");
    assert_eq!(
        deletes[0].entity_id.as_deref(),
        Some(info.file_name.as_str())
    );
    assert_eq!(deletes[0].origin, "tauri");
    assert_eq!(deletes[0].result, "ok");
}

/// A `viewer` cannot create a backup (spec M17: "admin以外は全API 403"
/// on the Tauri side too).
#[tokio::test]
async fn viewer_cannot_create_backups() {
    let (state, _dir) = app_state_with_tempdir().await;
    let viewer = state
        .users
        .create_user("viewer", "password123", "閲覧者", Role::Viewer)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(viewer)));

    let err = backups_create_body(&state).await.unwrap_err();
    assert!(matches!(err, BantoError::Forbidden));
    assert!(state.backup.list().await.unwrap().is_empty());
}

/// Stage a restore from an existing backup, then confirm it shows up as
/// pending - the round trip `backups_create` -> `backups_stage_restore`
/// -> `backups_pending` (spec M17), plus the `restore_staged` audit
/// entry.
#[tokio::test]
async fn stage_restore_then_pending_reports_it() {
    let (state, _dir) = app_state_with_tempdir().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));

    let info = backups_create_body(&state).await.expect("create");
    assert!(state.backup.pending_restore().await.is_none());

    backups_stage_restore_body(&state, &info.file_name)
        .await
        .expect("stage_restore should succeed");

    let pending = state
        .backup
        .pending_restore()
        .await
        .expect("should now be pending");
    assert!(pending.size_bytes > 0);

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "restore_staged")
        .unwrap_or_else(|| panic!("expected a restore_staged entry, got {:?}", audit.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("manager"));
    assert_eq!(entry.resource, "backups");
    // Issue #793 S2: the backup file's real name, as on the REST path
    // (`POST /api/backups/{fileName}/restore`) - it used to be `None` here.
    assert_eq!(entry.entity_id.as_deref(), Some(info.file_name.as_str()));
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail present"))
            .expect("detail is json");
    assert_eq!(
        detail,
        serde_json::json!({ "source": "existing", "fileName": info.file_name })
    );
    assert_eq!(entry.origin, "tauri");
    assert_eq!(entry.result, "ok");

    backups_cancel_restore_body(&state)
        .await
        .expect("cancel_restore should succeed");
    assert!(state.backup.pending_restore().await.is_none());

    let audit_after_cancel = state.audit.list(ListParams::default()).await.unwrap();
    assert!(
        audit_after_cancel
            .rows
            .iter()
            .any(|r| r.action == "restore_cancelled"),
        "expected a restore_cancelled entry, got {:?}",
        audit_after_cancel.rows
    );
}

/// Issue #1169: an admin takes a backup file from outside into `backups/`;
/// it is listed, and the audit row carries the saved name but not the chosen
/// file's own name.
#[tokio::test]
async fn backups_import_saves_the_file_and_records_it() {
    let (state, _dir) = app_state_with_tempdir().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    let made = backups_create_body(&state).await.expect("create");
    let bytes = state.backup.read(&made.file_name).await.expect("read");

    let info = backups_import_body(&state, "from-usb.sqlite3".to_string(), &bytes)
        .await
        .expect("import should succeed");
    assert_eq!(info.file_name, "from-usb.sqlite3");
    let listed = state.backup.list().await.unwrap();
    assert!(listed.iter().any(|b| b.file_name == "from-usb.sqlite3"));

    // A second one with the same name is saved beside it, not over it.
    let again = backups_import_body(&state, "from-usb.sqlite3".to_string(), &bytes)
        .await
        .expect("import should succeed");
    assert_eq!(again.file_name, "from-usb-2.sqlite3");

    let audit = state.audit.list(ListParams::default()).await.unwrap();
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "import" && r.entity_id.as_deref() == Some("from-usb-2.sqlite3"))
        .unwrap_or_else(|| panic!("expected an import entry, got {:?}", audit.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("manager"));
    assert_eq!(entry.resource, "backups");
    assert_eq!(entry.origin, "tauri");
    assert_eq!(entry.result, "ok");
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail present")).unwrap();
    assert_eq!(
        detail,
        serde_json::json!({ "sizeBytes": bytes.len(), "renamed": true })
    );
}

/// Only an `admin` may import a backup file; nothing is saved otherwise.
#[tokio::test]
async fn backups_import_is_for_admins_only() {
    let (state, _dir) = app_state_with_tempdir().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    let made = backups_create_body(&state).await.expect("create");
    let bytes = state.backup.read(&made.file_name).await.expect("read");

    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));
    let err = backups_import_body(&state, "x.sqlite3".to_string(), &bytes)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden));
    assert_eq!(state.backup.list().await.unwrap().len(), 1);
}

/// A file that is not a restorable backup is refused, saved nowhere, and
/// leaves no success row in the audit log.
#[tokio::test]
async fn backups_import_refuses_a_broken_file_without_an_audit_success() {
    let (state, _dir) = app_state_with_tempdir().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));

    let err = backups_import_body(
        &state,
        "broken.sqlite3".to_string(),
        b"not a sqlite file at all",
    )
    .await
    .unwrap_err();
    assert!(matches!(err, BantoError::Validation { .. }), "{err:?}");
    assert!(state.backup.list().await.unwrap().is_empty());
    let audit = state.audit.list(ListParams::default()).await.unwrap();
    assert!(
        !audit.rows.iter().any(|r| r.action == "import"),
        "got {:?}",
        audit.rows
    );
}

/// A file over the cap shared with LAN's restore upload is refused (field
/// `file`), saved nowhere, and leaves no success row in the audit log.
#[tokio::test]
async fn backups_import_refuses_a_file_over_the_size_limit() {
    let (state, _dir) = app_state_with_tempdir().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    // Zeroed and never touched: the length alone decides.
    let bytes = vec![0u8; admin_template_core::backup::MAX_BACKUP_UPLOAD_BYTES + 1];

    let err = backups_import_body(&state, "big.sqlite3".to_string(), &bytes)
        .await
        .unwrap_err();
    match err {
        BantoError::Validation { field_errors } => assert_eq!(field_errors[0].field, "file"),
        other => panic!("expected Validation, got {other:?}"),
    }
    assert!(state.backup.list().await.unwrap().is_empty());
    let audit = state.audit.list(ListParams::default()).await.unwrap();
    assert!(!audit.rows.iter().any(|r| r.action == "import"));
}

// [scaffold:items] begin
/// Issue #638: [`items_delete_body`] with a stale `version` answers a
/// `Conflict`, deletes nothing and records nothing - the same as REST's
/// `DELETE /api/items/{id}?version=N` (conventions section 1); the
/// matching version deletes and records as usual.
#[tokio::test]
async fn items_delete_with_a_stale_version_conflicts_without_an_audit_row() {
    let state = app_state().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));
    let item = state
        .items
        .create(ItemInput {
            name: "Locked".to_string(),
            price: 1,
            stock: 1,
            version: None,
        })
        .await
        .expect("seed item");

    let result = items_delete_body(&state, item.id, Some(2)).await;
    assert!(
        matches!(result, Err(BantoError::Conflict { .. })),
        "{result:?}"
    );
    assert!(state.items.get(item.id).await.is_ok(), "row must remain");
    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    assert!(
        !audit
            .rows
            .iter()
            .any(|r| r.action == "delete" && r.resource == "items"),
        "a conflict must not be recorded: {:?}",
        audit.rows
    );

    items_delete_body(&state, item.id, Some(1))
        .await
        .expect("matching version deletes");
}

/// [`items_delete_body`] records the removed values in its audit detail.
#[tokio::test]
async fn items_delete_is_recorded_as_delete() {
    let state = app_state().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));
    let item = state
        .items
        .create(ItemInput {
            name: "Doomed".to_string(),
            price: 1,
            stock: 1,
            version: None,
        })
        .await
        .expect("seed item");

    items_delete_body(&state, item.id, None)
        .await
        .expect("delete should succeed");

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "delete" && r.resource == "items")
        .unwrap_or_else(|| panic!("expected a delete/items entry, got {:?}", audit.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("editor"));
    assert_eq!(entry.actor_role.as_deref(), Some("editor"));
    assert_eq!(
        entry.entity_id.as_deref(),
        Some(item.id.to_string().as_str())
    );
    assert_eq!(entry.origin, "tauri");
    assert_eq!(entry.result, "ok");
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail")).unwrap();
    assert_eq!(detail["name"], "Doomed");
    assert_eq!(
        detail["changes"],
        serde_json::json!([
            { "field": "name", "before": "Doomed", "after": null },
            { "field": "price", "before": 1, "after": null },
            { "field": "stock", "before": 1, "after": null }
        ])
    );
    assert!(detail.get("attachmentsRemoved").is_none());
}

// --- Issue #713: bulk delete (+ the viewer denial of a single delete) ---

/// An `AppState` whose session is a fresh account of `role`.
async fn app_state_as(role: Role) -> AppState {
    let state = app_state().await;
    let user = state
        .users
        .create_user("actor", "password123", "操作者", role)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
    state
}

async fn seed_item(state: &AppState, name: &str) -> Item {
    state
        .items
        .create(ItemInput {
            name: name.to_string(),
            price: 1,
            stock: 1,
            version: None,
        })
        .await
        .expect("seed item")
}

async fn items_total(state: &AppState) -> u64 {
    state
        .items
        .list(ListParams::default())
        .await
        .expect("list")
        .total_count
}

async fn audit_rows_for(state: &AppState, action: &str) -> Vec<serde_json::Value> {
    state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows
        .iter()
        .filter(|r| r.action == action && r.resource == "items")
        .map(|r| serde_json::to_value(r).expect("audit row"))
        .collect()
}

fn bulk_ids(items: &[(i64, Option<i64>)]) -> admin_template_core::items::BulkDeleteTarget {
    admin_template_core::items::BulkDeleteTarget::Ids {
        items: items
            .iter()
            .map(|&(id, version)| admin_template_core::items::BulkDeleteItem { id, version })
            .collect(),
    }
}

/// `viewer` cannot delete (editor+): `Forbidden`, the row stays, and the
/// refusal is one `denied` audit row - REST's `RoleGuard` twin.
#[tokio::test]
async fn viewer_cannot_delete_items() {
    let state = app_state_as(Role::Viewer).await;
    let item = seed_item(&state, "Kept").await;

    let err = items_delete_body(&state, item.id, Some(1))
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden));
    assert!(state.items.get(item.id).await.is_ok(), "row must remain");
    let denied = audit_rows_for(&state, "denied").await;
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0]["actorUsername"], "actor");
    assert_eq!(denied[0]["actorRole"], "viewer");
    assert_eq!(denied[0]["origin"], "tauri");
    assert_eq!(denied[0]["result"], "denied");
    assert!(audit_rows_for(&state, "delete").await.is_empty());
}

/// `viewer` cannot bulk-delete either: same refusal, same `denied` row.
#[tokio::test]
async fn viewer_cannot_bulk_delete_items() {
    let state = app_state_as(Role::Viewer).await;
    let item = seed_item(&state, "Kept").await;
    let before = items_total(&state).await;

    let err = items_bulk_delete_body(&state, bulk_ids(&[(item.id, Some(1))]))
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden));
    assert_eq!(items_total(&state).await, before);
    let denied = audit_rows_for(&state, "denied").await;
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0]["actorUsername"], "actor");
    assert_eq!(denied[0]["result"], "denied");
    assert!(audit_rows_for(&state, "bulk_delete").await.is_empty());
}

/// `editor` deletes the named rows; the whole request is ONE
/// `bulk_delete` entry with the same detail shape as REST's.
#[tokio::test]
async fn items_bulk_delete_by_ids_records_one_audit_entry() {
    let state = app_state_as(Role::Editor).await;
    let a = seed_item(&state, "A").await;
    let b = seed_item(&state, "B").await;
    let before = items_total(&state).await;

    let result = items_bulk_delete_body(&state, bulk_ids(&[(a.id, Some(1)), (b.id, Some(1))]))
        .await
        .expect("bulk delete should succeed");
    assert_eq!(result.deleted, 2);
    assert_eq!(items_total(&state).await, before - 2);

    let entries = audit_rows_for(&state, "bulk_delete").await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let entry = &entries[0];
    assert_eq!(entry["actorUsername"], "actor");
    assert_eq!(entry["actorRole"], "editor");
    assert_eq!(entry["origin"], "tauri");
    assert_eq!(entry["result"], "ok");
    assert!(entry["entityId"].is_null());
    let detail: serde_json::Value =
        serde_json::from_str(entry["detail"].as_str().expect("detail")).unwrap();
    assert_eq!(
        detail,
        serde_json::json!({ "mode": "ids", "count": 2, "ids": [a.id, b.id] })
    );
    assert!(
        audit_rows_for(&state, "delete").await.is_empty(),
        "no per-row delete entries"
    );
}

/// One stale version (or one missing id) refuses the whole request:
/// `Conflict`, nothing deleted, nothing audited.
#[tokio::test]
async fn items_bulk_delete_with_a_stale_version_deletes_nothing() {
    let state = app_state_as(Role::Editor).await;
    let a = seed_item(&state, "A").await;
    let b = seed_item(&state, "B").await;
    let before = items_total(&state).await;

    for target in [
        bulk_ids(&[(a.id, Some(1)), (b.id, Some(7))]),
        bulk_ids(&[(a.id, Some(1)), (i64::MAX, Some(1))]),
    ] {
        let result = items_bulk_delete_body(&state, target).await;
        assert!(
            matches!(result, Err(BantoError::Conflict { .. })),
            "{result:?}"
        );
        assert_eq!(items_total(&state).await, before);
    }
    assert!(audit_rows_for(&state, "bulk_delete").await.is_empty());
}

/// More than `MAX_BULK_DELETE_ROWS` (or no target at all) is
/// `BadRequest`: nothing deleted, nothing audited.
#[tokio::test]
async fn items_bulk_delete_over_the_limit_or_empty_is_bad_request() {
    let state = app_state_as(Role::Editor).await;
    let before = items_total(&state).await;
    let over = admin_template_core::items::MAX_BULK_DELETE_ROWS as i64 + 1;
    let too_many: Vec<(i64, Option<i64>)> = (1..=over).map(|id| (id, Some(1))).collect();

    for target in [bulk_ids(&too_many), bulk_ids(&[])] {
        let result = items_bulk_delete_body(&state, target).await;
        assert!(
            matches!(result, Err(BantoError::BadRequest(_))),
            "{result:?}"
        );
    }
    assert_eq!(items_total(&state).await, before);
    assert!(audit_rows_for(&state, "bulk_delete").await.is_empty());
}

// --- Issue #1362: items_bulk_update ---

fn bulk_update_request(items: &[(i64, i64)], changes: serde_json::Value) -> serde_json::Value {
    let items: Vec<serde_json::Value> = items
        .iter()
        .map(|&(id, version)| serde_json::json!({ "id": id, "version": version }))
        .collect();
    serde_json::json!({ "kind": "ids", "items": items, "changes": changes })
}

/// `viewer` cannot bulk-update (editor+): `Forbidden`, the row stays as it
/// was, one `denied` audit row and no `update` row.
#[tokio::test]
async fn viewer_cannot_bulk_update_items() {
    let state = app_state_as(Role::Viewer).await;
    let item = seed_item(&state, "Kept").await;

    let err = items_bulk_update_body(
        &state,
        bulk_update_request(&[(item.id, 1)], serde_json::json!({ "stock": 0 })),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden));
    assert_eq!(state.items.get(item.id).await.unwrap(), item);
    let denied = audit_rows_for(&state, "denied").await;
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0]["actorUsername"], "actor");
    assert_eq!(denied[0]["origin"], "tauri");
    assert_eq!(denied[0]["result"], "denied");
    assert!(audit_rows_for(&state, "update").await.is_empty());
}

/// `editor` sets the values; one `update` entry for each WRITTEN row with
/// the same detail shape as REST's (a single update's plus the shared
/// `bulk` mark), and none for the row that already had the value.
#[tokio::test]
async fn items_bulk_update_records_one_audit_entry_a_written_row() {
    let state = app_state_as(Role::Editor).await;
    let a = seed_item(&state, "A").await;
    let b = seed_item(&state, "B").await;
    let same = seed_item(&state, "Same").await;
    let stock = a.stock + 5;
    let same = state
        .items
        .update(
            same.id,
            ItemInput {
                name: same.name.clone(),
                price: same.price,
                stock,
                version: Some(1),
            },
        )
        .await
        .unwrap();

    let result = items_bulk_update_body(
        &state,
        bulk_update_request(
            &[(b.id, 1), (same.id, 2), (a.id, 1)],
            serde_json::json!({ "stock": stock }),
        ),
    )
    .await
    .expect("bulk update should succeed");
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        serde_json::json!({ "updated": 2, "unchanged": 1 })
    );
    for id in [a.id, b.id] {
        let row = state.items.get(id).await.unwrap();
        assert_eq!((row.stock, row.price, row.version), (stock, a.price, 2));
    }
    assert_eq!(state.items.get(same.id).await.unwrap(), same);

    let mut entries = audit_rows_for(&state, "update").await;
    entries.sort_by_key(|entry| entry["id"].as_i64());
    assert_eq!(entries.len(), 2, "{entries:?}");
    let details: Vec<serde_json::Value> = entries
        .iter()
        .map(|entry| serde_json::from_str(entry["detail"].as_str().expect("detail")).unwrap())
        .collect();
    let bulk_id = details[0]["bulk"]["id"].as_str().expect("bulk.id");
    for ((entry, detail), row) in entries.iter().zip(&details).zip([&a, &b]) {
        assert_eq!(entry["entityId"], row.id.to_string());
        assert_eq!(entry["actorUsername"], "actor");
        assert_eq!(entry["actorRole"], "editor");
        assert_eq!(entry["origin"], "tauri");
        assert_eq!(entry["result"], "ok");
        assert_eq!(
            *detail,
            serde_json::json!({
                "name": row.name,
                "changes": [{ "field": "stock", "before": row.stock, "after": stock }],
                "bulk": { "id": bulk_id, "count": 2 },
            })
        );
    }
}

/// A stale version or a missing row (`Conflict`), a broken rule
/// (`Validation`) and a request of the wrong shape or size (`BadRequest`,
/// the same as REST's 400) change nothing and record nothing.
#[tokio::test]
async fn a_refused_items_bulk_update_changes_nothing_and_is_not_audited() {
    let state = app_state_as(Role::Editor).await;
    let a = seed_item(&state, "A").await;
    let b = seed_item(&state, "B").await;
    let stock = serde_json::json!({ "stock": a.stock + 1 });
    let both = [(a.id, 1), (b.id, 1)];

    for request in [
        bulk_update_request(&[(a.id, 1), (b.id, 7)], stock.clone()),
        bulk_update_request(&[(a.id, 1), (i64::MAX, 1)], stock.clone()),
    ] {
        let result = items_bulk_update_body(&state, request).await;
        assert!(
            matches!(result, Err(BantoError::Conflict { .. })),
            "{result:?}"
        );
    }
    let result = items_bulk_update_body(
        &state,
        bulk_update_request(&both, serde_json::json!({ "stock": -1 })),
    )
    .await;
    match result {
        Err(BantoError::Validation { field_errors }) => assert_eq!(field_errors[0].field, "stock"),
        other => panic!("expected Validation, got {other:?}"),
    }

    let over = admin_template_core::items::MAX_BULK_UPDATE_ROWS as i64 + 1;
    let too_many: Vec<(i64, i64)> = (1..=over).map(|id| (id, 1)).collect();
    for request in [
        bulk_update_request(&too_many, stock.clone()),
        bulk_update_request(&[], stock.clone()),
        bulk_update_request(&both, serde_json::json!({})),
        bulk_update_request(&[(a.id, 1), (a.id, 1)], stock.clone()),
        bulk_update_request(&both, serde_json::json!({ "name": "x" })),
        bulk_update_request(&both, serde_json::json!({ "stock": null })),
        serde_json::json!({ "kind": "ids", "items": [{ "id": a.id }], "changes": stock }),
        serde_json::json!({}),
    ] {
        let result = items_bulk_update_body(&state, request.clone()).await;
        assert!(
            matches!(result, Err(BantoError::BadRequest(_))),
            "{request}: {result:?}"
        );
    }

    assert_eq!(state.items.get(a.id).await.unwrap(), a);
    assert_eq!(state.items.get(b.id).await.unwrap(), b);
    assert!(audit_rows_for(&state, "update").await.is_empty());
}

// --- Issue #1361: the trash ---

/// An `AppState` whose session is a fresh account of `role` and whose `items`
/// keep deleted rows in the trash, as `run()` wires them (the other tests
/// here run without it: the old behavior). Over a DB file, so the tests can
/// look at the `trash` table through `direct`, a second connection.
struct TrashState {
    state: AppState,
    direct: sqlx::SqlitePool,
    _dir: tempfile::TempDir,
}

async fn trash_app_state_as(role: Role) -> TrashState {
    let (mut state, dir) = app_state_with_tempdir().await;
    state.items = state.items.clone().with_trash();
    let user = state
        .users
        .create_user("actor", "password123", "操作者", role)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
    let direct = sqlx::SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new()
            .filename(dir.path().join("admin-template.sqlite3")),
    )
    .await
    .expect("connect direct");
    TrashState {
        state,
        direct,
        _dir: dir,
    }
}

async fn trash_count(direct: &sqlx::SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM trash WHERE resource = 'items'")
        .fetch_one(direct)
        .await
        .expect("count")
}

/// `items_delete` answers `{ trashId }` (REST: the `X-Banto-Trash-Id`
/// header) and `items_restore` puts the same row back as ONE `restore` entry
/// with REST's detail shape - the row id, nothing of the row.
#[tokio::test]
async fn items_delete_answers_the_trash_id_and_items_restore_puts_the_row_back() {
    let TrashState {
        state,
        direct,
        _dir,
    } = trash_app_state_as(Role::Editor).await;
    let item = seed_item(&state, "Secret name").await;

    let answer = items_delete_body(&state, item.id, Some(1))
        .await
        .expect("delete")
        .expect("a trash id");
    assert_eq!(
        serde_json::to_value(&answer).unwrap(),
        serde_json::json!({ "trashId": answer.trash_id })
    );
    assert!(state.items.get(item.id).await.is_err());
    let deleted_by: Option<String> =
        sqlx::query_scalar("SELECT deleted_by FROM trash WHERE id = ?")
            .bind(answer.trash_id)
            .fetch_one(&direct)
            .await
            .expect("trash row");
    assert_eq!(deleted_by.as_deref(), Some("actor"));

    let result = items_restore_body(&state, vec![answer.trash_id])
        .await
        .expect("restore");
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        serde_json::json!({ "restored": 1 })
    );
    assert_eq!(state.items.get(item.id).await.expect("restored"), item);
    assert_eq!(trash_count(&direct).await, 0);

    let entries = audit_rows_for(&state, "restore").await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let entry = &entries[0];
    assert_eq!(entry["actorUsername"], "actor");
    assert_eq!(entry["actorRole"], "editor");
    assert_eq!(entry["origin"], "tauri");
    assert_eq!(entry["result"], "ok");
    assert_eq!(entry["entityId"], item.id.to_string().as_str());
    let detail = entry["detail"].as_str().expect("detail");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(detail).unwrap(),
        serde_json::json!({ "count": 1, "ids": [item.id] })
    );
    assert!(!detail.contains("Secret"));

    // The same trash id again is gone: nothing changes, nothing is recorded.
    let again = items_restore_body(&state, vec![answer.trash_id]).await;
    assert!(
        matches!(&again, Err(BantoError::NotFound { resource, .. }) if resource == "trash"),
        "{again:?}"
    );
    assert_eq!(audit_rows_for(&state, "restore").await.len(), 1);
}

/// `items_bulk_delete` answers `trashIds` in the order of the request, and
/// restoring several rows is one entry without an `entity_id`.
#[tokio::test]
async fn items_bulk_delete_answers_trash_ids_that_restore_together() {
    let TrashState {
        state,
        direct,
        _dir,
    } = trash_app_state_as(Role::Editor).await;
    let a = seed_item(&state, "A").await;
    let b = seed_item(&state, "B").await;
    let before = items_total(&state).await;

    let result = items_bulk_delete_body(&state, bulk_ids(&[(b.id, Some(1)), (a.id, None)]))
        .await
        .expect("bulk delete");
    let trash_ids = result.trash_ids.clone().expect("trash ids");
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        serde_json::json!({ "deleted": 2, "trashIds": trash_ids })
    );
    assert_eq!(items_total(&state).await, before - 2);

    // Only the first trash id: the row the request named first comes back.
    items_restore_body(&state, vec![trash_ids[0]])
        .await
        .expect("restore b");
    assert_eq!(state.items.get(b.id).await.expect("b"), b);
    assert!(state.items.get(a.id).await.is_err());
    let again = items_bulk_delete_body(&state, bulk_ids(&[(b.id, Some(1))]))
        .await
        .expect("delete b again");
    let both = vec![again.trash_ids.expect("trash ids")[0], trash_ids[1]];
    items_restore_body(&state, both)
        .await
        .expect("restore both");
    assert_eq!(items_total(&state).await, before);
    assert_eq!(trash_count(&direct).await, 0);

    let entries = audit_rows_for(&state, "restore").await;
    assert_eq!(entries.len(), 2, "{entries:?}");
    let several = entries
        .iter()
        .find(|entry| entry["entityId"].is_null())
        .expect("the entry of the two rows");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(several["detail"].as_str().expect("detail"))
            .unwrap(),
        serde_json::json!({ "count": 2, "ids": [b.id, a.id] })
    );
}

/// `viewer` cannot restore (editor+): `Forbidden`, the copy stays in the
/// trash, and the refusal is one `denied` row - REST's `RoleGuard` twin.
#[tokio::test]
async fn viewer_cannot_restore_items() {
    let TrashState {
        state,
        direct,
        _dir,
    } = trash_app_state_as(Role::Viewer).await;
    let item = seed_item(&state, "Deleted").await;
    let trash_id = state
        .items
        .delete_as(item.id, None, Some("someone"))
        .await
        .expect("delete")
        .trash_id
        .expect("a trash id");

    let err = items_restore_body(&state, vec![trash_id])
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden));
    assert!(state.items.get(item.id).await.is_err());
    assert_eq!(trash_count(&direct).await, 1);
    let denied = audit_rows_for(&state, "denied").await;
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0]["actorUsername"], "actor");
    assert_eq!(denied[0]["origin"], "tauri");
    assert_eq!(denied[0]["result"], "denied");
    assert!(audit_rows_for(&state, "restore").await.is_empty());
}

/// A restore that cannot go through (one id not in the trash, a row in the
/// way, nothing asked) restores nothing and records nothing.
#[tokio::test]
async fn a_refused_items_restore_changes_nothing_and_is_not_audited() {
    let TrashState {
        state,
        direct,
        _dir,
    } = trash_app_state_as(Role::Editor).await;
    let a = seed_item(&state, "A").await;
    let b = seed_item(&state, "B").await;
    let deleted = items_bulk_delete_body(&state, bulk_ids(&[(a.id, None), (b.id, None)]))
        .await
        .expect("bulk delete");
    let trash_ids = deleted.trash_ids.expect("trash ids");
    let total = items_total(&state).await;

    let missing = items_restore_body(&state, vec![trash_ids[0], i64::MAX]).await;
    assert!(
        matches!(missing, Err(BantoError::NotFound { .. })),
        "{missing:?}"
    );
    let empty = items_restore_body(&state, Vec::new()).await;
    assert!(matches!(empty, Err(BantoError::BadRequest(_))), "{empty:?}");
    sqlx::query(
        "INSERT INTO items (id, name, price, stock, updated_at) VALUES (?, 'squatter', 1, 1, '2026-12-30')",
    )
    .bind(b.id)
    .execute(&direct)
    .await
    .expect("take the id");
    let taken = items_restore_body(&state, trash_ids.clone()).await;
    assert!(
        matches!(taken, Err(BantoError::Conflict { .. })),
        "{taken:?}"
    );

    assert_eq!(items_total(&state).await, total + 1, "only the squatter");
    assert_eq!(trash_count(&direct).await, 2);
    assert!(audit_rows_for(&state, "restore").await.is_empty());
}

/// Without the trash (the `app_state` of the other tests) the answers are the
/// old ones: nothing from a single delete, `{ deleted }` alone from a bulk.
#[tokio::test]
async fn items_delete_without_the_trash_answers_as_before() {
    let state = app_state_as(Role::Editor).await;
    let a = seed_item(&state, "A").await;
    let b = seed_item(&state, "B").await;

    let single = items_delete_body(&state, a.id, None).await.expect("delete");
    assert_eq!(
        serde_json::to_value(&single).unwrap(),
        serde_json::Value::Null
    );
    let bulk = items_bulk_delete_body(&state, bulk_ids(&[(b.id, None)]))
        .await
        .expect("bulk delete");
    assert_eq!(
        serde_json::to_value(&bulk).unwrap(),
        serde_json::json!({ "deleted": 1 })
    );
}

/// Issue #1351: the items commands with a body, for a session whose account
/// must change its password (the part of
/// `a_pending_password_change_is_refused_by_every_command_but_the_named_ones`
/// that goes away with the items).
#[tokio::test]
async fn a_pending_password_change_is_refused_by_the_items_commands() {
    let state = app_state().await;
    login_as_marked_admin(&state).await;
    let answers = vec![
        (
            "items_delete",
            items_delete_body(&state, 1, None).await.map(drop),
        ),
        (
            "items_bulk_delete",
            items_bulk_delete_body(&state, bulk_ids(&[(1, None)]))
                .await
                .map(drop),
        ),
        (
            "items_bulk_update",
            items_bulk_update_body(
                &state,
                bulk_update_request(&[(1, 1)], serde_json::json!({})),
            )
            .await
            .map(drop),
        ),
        (
            "items_import",
            items_import_body(&state, Vec::new()).await.map(drop),
        ),
        (
            "items_restore",
            items_restore_body(&state, vec![1]).await.map(drop),
        ),
    ];
    assert_eq!(
        assert_all_refused_for_the_pending_change(answers),
        ITEMS_COMMANDS_CALLED
    );
    assert_the_refusals_left_no_trace(&state, "newcomer").await;
}
// [scaffold:items] end

#[tokio::test]
async fn users_create_and_delete_record_values_via_tauri() {
    let state = admin_app_state().await;
    let created = users_create_body(
        &state,
        "target",
        "password123",
        "Target",
        Role::Editor,
        false,
    )
    .await
    .unwrap();
    users_delete_body(&state, created.id, None).await.unwrap();
    let rows = state.audit.list(ListParams::default()).await.unwrap().rows;
    for (action, before, after) in [
        (
            "create",
            serde_json::json!(null),
            serde_json::json!("Target"),
        ),
        (
            "delete",
            serde_json::json!("Target"),
            serde_json::json!(null),
        ),
    ] {
        let entry = rows
            .iter()
            .find(|r| {
                r.action == action
                    && r.resource == "users"
                    && r.entity_id.as_deref() == Some(created.id.to_string().as_str())
            })
            .unwrap();
        let detail: serde_json::Value =
            serde_json::from_str(entry.detail.as_deref().unwrap()).unwrap();
        assert_eq!(detail["username"], "target");
        assert!(detail["changes"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!({
                "field": "displayName", "before": before, "after": after
            })));
        assert!(!entry.detail.as_deref().unwrap().contains("password123"));
    }
}

/// Issue #651: [`users_update_body`] / [`users_delete_body`] with a stale
/// `version` answer a `Conflict`, change nothing and record nothing - the
/// same as REST (conventions section 1); the matching version applies.
#[tokio::test]
async fn users_update_and_delete_with_a_stale_version_conflict_without_audit() {
    let state = admin_app_state().await;
    let created = users_create_body(
        &state,
        "target",
        "password123",
        "Target",
        Role::Editor,
        false,
    )
    .await
    .unwrap();
    let updated = users_update_body(&state, created.id, "改", Role::Editor, Some(1), None)
        .await
        .unwrap();
    assert_eq!(updated.user.version, 2);

    let stale = users_update_body(&state, created.id, "遅", Role::Viewer, Some(1), None).await;
    assert!(
        matches!(stale, Err(BantoError::Conflict { .. })),
        "{stale:?}"
    );
    let stale = users_delete_body(&state, created.id, Some(1)).await;
    assert!(
        matches!(stale, Err(BantoError::Conflict { .. })),
        "{stale:?}"
    );

    let rows = state.audit.list(ListParams::default()).await.unwrap().rows;
    let mine = |action: &str| {
        rows.iter()
            .filter(|r| {
                r.action == action
                    && r.resource == "users"
                    && r.entity_id.as_deref() == Some(created.id.to_string().as_str())
            })
            .count()
    };
    assert_eq!((mine("update"), mine("delete")), (1, 0));

    users_delete_body(&state, created.id, Some(2))
        .await
        .expect("matching version deletes");
}

/// [`auth_config_apply_with_permissions_body`]'s normal (non-escape-hatch) path records a
/// `settings_change`/`settings` entry attributed to the admin, with an
/// `{authDisabled}` detail (M-review 2026-08 M-5).
#[tokio::test]
async fn auth_config_apply_is_recorded_as_settings_change() {
    let state = app_state().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));

    auth_config_apply_body(&state, true, "viewer")
        .await
        .expect("auth_config_apply should succeed");

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "settings_change" && r.resource == "settings")
        .unwrap_or_else(|| panic!("expected a settings_change entry, got {:?}", audit.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("manager"));
    assert_eq!(entry.actor_role.as_deref(), Some("admin"));
    assert_eq!(entry.entity_id, None);
    assert_eq!(entry.origin, "tauri");
    assert_eq!(entry.result, "ok");
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail present"))
            .expect("detail is json");
    assert_eq!(detail, serde_json::json!({ "authDisabled": true }));
}

/// ADR-0034 §5: there is no window without a session any more - with no
/// account at all, or with accounts, a session-less apply in login-required
/// mode is `Unauthorized`, and nothing is written.
#[tokio::test]
async fn auth_config_apply_without_a_session_is_unauthorized() {
    let state = app_state().await;
    for round in ["no account", "an administrator exists"] {
        let err = auth_config_apply_body(&state, true, "admin")
            .await
            .expect_err("a session-less apply must be rejected");
        assert!(matches!(err, BantoError::Unauthorized), "{round}: {err:?}");
        assert!(
            !state.settings.auth_config().await.unwrap().disabled,
            "{round}"
        );
        assert!(read_slot(&state).0.is_none(), "{round}");
        state
            .users
            .create_user("manager", "password123", "管理者", Role::Admin)
            .await
            .map(|_| ())
            .or_else(|err| {
                if round == "no account" {
                    Err(err)
                } else {
                    Ok(())
                }
            })
            .expect("create admin");
    }
}

/// ADR-0034 §5/§10: a new database starts with no account and no login. The
/// local session administers it, and creating an account from user
/// management is audited as the built-in `admin` (channel `local`).
#[tokio::test]
async fn a_new_database_needs_no_login_and_accounts_come_from_user_management() {
    let state = new_database_state().await;
    let answer = resolve_body(&state).await.expect("resolve");
    assert_eq!(answer.kind, Some("local"));
    let identity = answer.identity.expect("the local session");
    assert_eq!(identity.role, "admin");
    assert!(!state.users.has_admin().await.unwrap(), "no account yet");

    let created = users_create_body(&state, "owner", "password123", "Owner", Role::Admin, false)
        .await
        .expect("the local session creates the first administrator");
    assert_eq!(created.username, "owner");
    let rows = actor_rows(&state).await;
    let create = rows
        .iter()
        .find(|row| row.4 == "create")
        .unwrap_or_else(|| panic!("a create row: {rows:?}"));
    assert_eq!(
        (
            create.0.as_deref(),
            create.1,
            create.2.as_deref(),
            create.3.as_deref()
        ),
        (
            Some("admin"),
            Some(state.builtin_admin_id),
            Some("admin"),
            Some("local")
        )
    );

    // The account exists, but nobody logs in while the mode is on - on the
    // desktop or over the LAN.
    let login = login_body(&state, "owner".to_string(), "password123".to_string())
        .await
        .expect("login");
    assert!(!login.success);
    assert_eq!(login.error.as_deref(), Some(AUTH_DISABLED_LOGIN_MESSAGE));
    assert!(matches!(
        state
            .rest_auth
            .login_rate_limited(None, "owner", "password123", false)
            .await,
        banto_server::LoginOutcome::LoginDisabled
    ));
}

/// ADR-0034 §6/§10: login can be required only once an administrator account
/// exists. A refusal changes nothing - the settings, the local session and
/// the embedded server's mode stay; with an administrator the lock-down goes
/// through, ends the no-login session, and the account logs in.
#[tokio::test]
async fn requiring_login_needs_an_administrator_account() {
    let state = new_database_state().await;
    let before = read_slot(&state);

    let refuse = |label: &'static str| {
        let state = &state;
        let before = before.clone();
        async move {
            let err = auth_config_apply_body(state, false, "admin")
                .await
                .expect_err(label);
            match err {
                BantoError::Validation { field_errors } => {
                    assert_eq!(field_errors[0].field, "disabled", "{label}");
                    assert!(field_errors[0].message.contains("管理者"), "{label}");
                }
                other => panic!("{label}: expected Validation, got {other:?}"),
            }
            assert!(
                state.settings.auth_config().await.unwrap().disabled,
                "{label}"
            );
            assert_eq!(read_slot(state), before, "{label}: the session stays");
            assert_eq!(
                state.rest_auth.auth_mode(),
                AuthMode::NoLogin,
                "{label}: the LAN side stays in no-login mode"
            );
        }
    };
    refuse("no account at all").await;
    // The screen is told why (it disables the switch); the save decides again.
    assert!(
        !auth_settings_view(&state, state.settings.auth_config().await.unwrap())
            .await
            .unwrap()
            .has_admin_account
    );
    users_create_body(
        &state,
        "editor1",
        "password123",
        "Editor",
        Role::Editor,
        false,
    )
    .await
    .expect("create editor");
    refuse("an editor is not an administrator").await;
    assert_eq!(audit_action_count(&state, "settings_change").await, 0);

    users_create_body(&state, "owner", "password123", "Owner", Role::Admin, false)
        .await
        .expect("create admin");
    let config = auth_config_apply_body(&state, false, "admin")
        .await
        .expect("with an administrator the lock-down goes through");
    assert!(!config.disabled);
    assert!(!state.settings.auth_config().await.unwrap().disabled);
    assert_eq!(
        read_slot(&state),
        (None, before.1 + 1),
        "the no-login session ended"
    );
    assert_eq!(state.rest_auth.auth_mode(), AuthMode::LoginRequired);
    assert_unauthorized(
        require_role(&state, Role::Viewer, "settings").await,
        "the ended no-login session",
    );
    let login = login_body(&state, "owner".to_string(), "password123".to_string())
        .await
        .expect("login");
    assert!(login.success, "{:?}", login.error);
}

/// ADR-0034 §5: an unknown role for the no-login session is refused - never
/// turned into `admin` - and nothing is written.
#[tokio::test]
async fn auth_config_apply_refuses_an_unknown_role() {
    let state = app_state().await;
    start_in_no_login_mode(&state, Role::Viewer).await;
    let before = read_slot(&state);
    let err = auth_config_apply_body(&state, true, "root")
        .await
        .expect_err("an unknown role");
    assert!(matches!(err, BantoError::Validation { .. }), "{err:?}");
    assert_eq!(
        state.settings.auth_config().await.unwrap().disabled_role,
        Role::Viewer
    );
    assert_eq!(read_slot(&state), before);
    assert_eq!(audit_action_count(&state, "settings_change").await, 0);
}

/// [`autologin_enable_body`] records a `settings_change`/`settings` entry
/// with an `{autologinEnabled,username}` detail (M-review 2026-08 M-5).
/// Installs the in-memory keyring first so `keyring_store::set_password`
/// does not hit the OS secret service on a headless CI runner (the Linux
/// leg has no D-Bus/secret-service).
#[tokio::test]
async fn autologin_enable_is_recorded_as_settings_change() {
    keyring::set_default_credential_builder(keyring::mock::default_credential_builder());
    let state = app_state().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));

    autologin_enable_body(&state, "manager", "password123")
        .await
        .expect("autologin_enable should succeed");

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "settings_change" && r.resource == "settings")
        .unwrap_or_else(|| panic!("expected a settings_change entry, got {:?}", audit.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("manager"));
    assert_eq!(entry.entity_id, None);
    assert_eq!(entry.result, "ok");
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail present"))
            .expect("detail is json");
    assert_eq!(
        detail,
        serde_json::json!({ "autologinEnabled": true, "username": "manager" })
    );
}

/// Makes `set_auth_config` fail (auth-disabled + LAN without viewer-public is
/// refused), leaving the autologin settings as they were.
async fn make_settings_save_fail(state: &AppState) {
    for (k, v) in [
        ("server.enabled", "true"),
        ("server.viewer_public", "false"),
        ("auth.disabled", "true"),
    ] {
        state.settings.set(k, v).await.expect("set");
    }
}

async fn admin_state_with_fake_keyring() -> AppState {
    keyring_store::fake::install();
    let state = app_state().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    state
}

/// S2 D: a failed settings save must not leave the credential in the keyring.
#[tokio::test]
async fn autologin_enable_removes_the_credential_when_the_settings_save_fails() {
    let state = admin_state_with_fake_keyring().await;
    make_settings_save_fail(&state).await;

    let err = autologin_enable_body(&state, "manager", "password123")
        .await
        .expect_err("the save must fail");
    assert!(format!("{err}").contains("LAN"), "{err}");
    assert_eq!(keyring_store::fake::stored("manager"), None);
    assert!(
        !state
            .settings
            .auth_config()
            .await
            .unwrap()
            .autologin_enabled
    );
}

/// S2 D: when the take-back itself fails, the error says so (and names the
/// account to clean up by hand).
#[tokio::test]
async fn autologin_enable_reports_a_failed_take_back() {
    let state = admin_state_with_fake_keyring().await;
    make_settings_save_fail(&state).await;
    keyring_store::fake::fail_delete(true);

    let err = autologin_enable_body(&state, "manager", "password123")
        .await
        .expect_err("the save must fail");
    let msg = format!("{err}");
    assert!(
        msg.contains("LAN") && msg.contains("取り消しにも失敗"),
        "{msg}"
    );
    assert!(msg.contains("manager"), "{msg}");
}

/// S2 D: switching the account removes the previous account's credential.
#[tokio::test]
async fn autologin_enable_for_another_account_removes_the_previous_credential() {
    let state = admin_state_with_fake_keyring().await;
    state
        .users
        .create_user("second", "password456", "二人目", Role::Admin)
        .await
        .expect("create second");

    autologin_enable_body(&state, "manager", "password123")
        .await
        .expect("enable manager");
    assert!(keyring_store::fake::stored("manager").is_some());
    autologin_enable_body(&state, "second", "password456")
        .await
        .expect("enable second");

    assert_eq!(keyring_store::fake::stored("manager"), None);
    assert_eq!(
        keyring_store::fake::stored("second").as_deref(),
        Some("password456")
    );
}

/// Review of #924: the previous account's credential is deleted while the
/// auth-config lock is still held (a concurrent switch back must not have its
/// fresh entry deleted by this call).
#[tokio::test]
async fn autologin_enable_deletes_the_previous_credential_under_the_lock() {
    let state = admin_state_with_fake_keyring().await;
    state
        .users
        .create_user("second", "password456", "二人目", Role::Admin)
        .await
        .expect("create second");
    autologin_enable_body(&state, "manager", "password123")
        .await
        .expect("enable manager");

    let lock_addr = &state.auth_config_lock as *const AsyncMutex<()> as usize;
    let held = std::rc::Rc::new(std::cell::Cell::new(None));
    let seen = held.clone();
    keyring_store::fake::on_delete(move || {
        // SAFETY: `state` outlives the call below, which runs the hook.
        let lock = unsafe { &*(lock_addr as *const AsyncMutex<()>) };
        seen.set(Some(lock.try_lock().is_err()));
    });
    autologin_enable_body(&state, "second", "password456")
        .await
        .expect("enable second");
    assert_eq!(held.get(), Some(true), "delete must run under the lock");
}

/// Review of #924: names differing only in case may share one OS keyring
/// entry (Windows), so switching between them is refused before the keyring is
/// written: the saved settings and their credential stay usable.
#[tokio::test]
async fn autologin_enable_refuses_a_case_only_switch_and_keeps_the_old_setup() {
    keyring_store::fake::install_case_insensitive();
    let state = app_state().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    state
        .users
        .create_user("Manager", "other-pass-1", "別人", Role::Admin)
        .await
        .expect("create case variant");
    // The previous setup: `Manager` with its own password in the shared entry.
    let mut config = state.settings.auth_config().await.unwrap();
    config.autologin_enabled = true;
    config.autologin_username = Some("Manager".to_string());
    state.settings.set_auth_config(&config).await.unwrap();
    keyring_store::set_password("Manager", "other-pass-1").unwrap();
    keyring_store::fake::on_delete(|| panic!("must not delete anything"));

    let err = autologin_enable_body(&state, "manager", "password123")
        .await
        .expect_err("a case-only switch");
    assert!(matches!(err, BantoError::Validation { .. }), "{err:?}");
    let config = state.settings.auth_config().await.unwrap();
    assert!(config.autologin_enabled);
    assert_eq!(config.autologin_username.as_deref(), Some("Manager"));
    assert_eq!(
        keyring_store::get_password("Manager").unwrap(),
        "other-pass-1"
    );
}

/// The case comparison is Unicode-aware (not ASCII only).
#[tokio::test]
async fn autologin_enable_refuses_a_non_ascii_case_only_switch() {
    keyring_store::fake::install_case_insensitive();
    let state = app_state().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    state
        .users
        .create_user("ÉCOLE", "password123", "学校", Role::Admin)
        .await
        .expect("create");
    let mut config = state.settings.auth_config().await.unwrap();
    config.autologin_enabled = true;
    config.autologin_username = Some("école".to_string());
    state.settings.set_auth_config(&config).await.unwrap();

    let err = autologin_enable_body(&state, "ÉCOLE", "password123")
        .await
        .expect_err("a case-only switch");
    assert!(matches!(err, BantoError::Validation { .. }), "{err:?}");
    assert_eq!(keyring_store::fake::stored("école"), None);
}

/// Windows compares names with uppercase folding: `σ` and `ς` differ when
/// lowercased but are both `Σ`, so they are refused too.
#[tokio::test]
async fn autologin_enable_refuses_a_sigma_variant_switch() {
    keyring_store::fake::install_case_insensitive();
    let state = app_state().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    state
        .users
        .create_user("ας", "password123", "シグマ", Role::Admin)
        .await
        .expect("create");
    let mut config = state.settings.auth_config().await.unwrap();
    config.autologin_enabled = true;
    config.autologin_username = Some("ασ".to_string());
    state.settings.set_auth_config(&config).await.unwrap();
    keyring_store::set_password("ασ", "old-value").unwrap();

    let err = autologin_enable_body(&state, "ας", "password123")
        .await
        .expect_err("a sigma variant");
    assert!(matches!(err, BantoError::Validation { .. }), "{err:?}");
    assert_eq!(keyring_store::get_password("ασ").unwrap(), "old-value");
}

/// Re-enabling the same (exactly equal) name just refreshes the entry.
#[tokio::test]
async fn autologin_enable_for_the_same_account_keeps_the_entry() {
    let state = admin_state_with_fake_keyring().await;
    autologin_enable_body(&state, "manager", "password123")
        .await
        .expect("first");
    keyring_store::fake::on_delete(|| panic!("must not delete the same entry"));
    autologin_enable_body(&state, "manager", "password123")
        .await
        .expect("second");
    assert!(keyring_store::fake::stored("manager").is_some());
}

/// [`autologin_disable_body`] records a `settings_change`/`settings` entry
/// with an `{autologinEnabled:false}` detail (M-review 2026-08 M-5). No
/// keyring is touched: with `autologin_username` unset the delete is
/// skipped.
#[tokio::test]
async fn autologin_disable_is_recorded_as_settings_change() {
    let state = app_state().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));

    autologin_disable_body(&state)
        .await
        .expect("autologin_disable should succeed");

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "settings_change" && r.resource == "settings")
        .unwrap_or_else(|| panic!("expected a settings_change entry, got {:?}", audit.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("manager"));
    assert_eq!(entry.entity_id, None);
    assert_eq!(entry.result, "ok");
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail present"))
            .expect("detail is json");
    assert_eq!(detail, serde_json::json!({ "autologinEnabled": false }));
}

// --- M20: attachments command tests -----------------------------------
// scaffold.mjs (`removeAttachmentsFromLibRs`) cuts this whole block for
// the minimal/standard presets, exactly as it removes the attachments
// commands themselves. These tests reference ONLY `attachments_*_body`
// (also removed by scaffold), so nothing survives the cut - keep it that
// way if you add more here.

/// [`attachments_upload_body`] records a `create`/`attachments` entry with
/// the `{fileName,sizeBytes,parentResource,parentId}` detail (M-review
/// 2026-08 M-5). Uses a real temp attachments dir so the upload can write.
#[tokio::test]
async fn attachments_upload_is_recorded_as_create() {
    let (state, _dir) = app_state_with_tempdir().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));

    let meta = attachments_upload_body(
        &state,
        "items".to_string(),
        "1".to_string(),
        "note.txt".to_string(),
        b"hello attachment".to_vec(),
    )
    .await
    .expect("upload should succeed");

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "create" && r.resource == "attachments")
        .unwrap_or_else(|| panic!("expected a create/attachments entry, got {:?}", audit.rows));
    assert_eq!(entry.actor_username.as_deref(), Some("editor"));
    assert_eq!(
        entry.entity_id.as_deref(),
        Some(meta.id.to_string().as_str())
    );
    assert_eq!(entry.origin, "tauri");
    assert_eq!(entry.result, "ok");
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail present"))
            .expect("detail is json");
    assert_eq!(
        detail,
        serde_json::json!({
            "fileName": "note.txt",
            "sizeBytes": 16,
            "parentResource": "items",
            "parentId": "1"
        })
    );
}

#[tokio::test]
async fn attachments_upload_rejects_untrusted_or_missing_parent() {
    let (state, dir) = app_state_with_tempdir().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));
    for (resource, resource_id) in [
        ("users", "1"),
        ("items", "999999"),
        ("items", "bad"),
        ("items", "01"),
    ] {
        let result = attachments_upload_body(
            &state,
            resource.to_string(),
            resource_id.to_string(),
            "note.txt".to_string(),
            b"hello".to_vec(),
        )
        .await;
        if resource == "items" && resource_id == "999999" {
            assert!(
                matches!(result, Err(BantoError::NotFound { .. })),
                "{resource}/{resource_id}"
            );
        } else {
            assert!(
                matches!(result, Err(BantoError::BadRequest(_))),
                "{resource}/{resource_id}"
            );
        }
    }
    let audit = state.audit.list(ListParams::default()).await.unwrap();
    assert!(audit
        .rows
        .iter()
        .all(|row| !(row.resource == "attachments" && row.action == "create")));
    let attachment_dir = dir.path().join("attachments");
    assert!(
        !attachment_dir.exists() || std::fs::read_dir(attachment_dir).unwrap().next().is_none(),
        "rejected uploads must not write an attachment body"
    );
}

/// Issue #285: a failed `has_thumbnail` flag update (injected with a SQLite
/// trigger) must not fail the upload - the body is stored, so the command
/// still records the success audit entry and broadcasts the change event.
#[tokio::test]
async fn attachments_upload_survives_a_thumbnail_flag_update_failure() {
    let (state, dir) = app_state_with_tempdir().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));
    // A second connection to the same DB file; the trigger lives in the file.
    let injector = sqlx::SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new()
            .filename(dir.path().join("admin-template.sqlite3")),
    )
    .await
    .expect("connect injector");
    sqlx::query(
        "CREATE TRIGGER fail_thumb BEFORE UPDATE OF has_thumbnail ON attachments              BEGIN SELECT RAISE(ABORT, 'injected'); END",
    )
    .execute(&injector)
    .await
    .expect("create trigger");
    let mut rx = state.events.subscribe();

    // 1x1 PNG: decodable, so a thumbnail is generated before the flag
    // update is attempted.
    let png: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x64,
        0x60, 0xF8, 0xCF, 0x50, 0x0F, 0x00, 0x02, 0x87, 0x01, 0x80, 0xEB, 0x47, 0xBA, 0x92, 0x00,
        0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let meta = attachments_upload_body(
        &state,
        "items".to_string(),
        "1".to_string(),
        "p.png".to_string(),
        png,
    )
    .await
    .expect("upload must succeed despite the flag update failing");
    assert_eq!(meta.mime, "image/png");
    assert!(!meta.has_thumbnail);

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    assert!(
        audit
            .rows
            .iter()
            .any(|r| r.action == "create" && r.resource == "attachments" && r.result == "ok"),
        "expected a successful create entry, got {:?}",
        audit.rows
    );
    let event = rx.try_recv().expect("upload should emit an event");
    assert!(
        matches!(event, ServerEvent::ResourceChanged { resource } if resource == "attachments")
    );
}

/// [`attachments_delete_body`] records a `delete`/`attachments` entry with
/// the deleted meta's detail (M-review 2026-08 M-5). Seeds one attachment
/// via [`attachments_upload_body`] (transitively exercising its happy
/// path).
#[tokio::test]
async fn attachments_delete_is_recorded_as_delete() {
    let (state, _dir) = app_state_with_tempdir().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));
    let meta = attachments_upload_body(
        &state,
        "items".to_string(),
        "1".to_string(),
        "note.txt".to_string(),
        b"hello attachment".to_vec(),
    )
    .await
    .expect("seed upload");

    attachments_delete_body(&state, meta.id)
        .await
        .expect("delete should succeed");

    let audit = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list");
    let entry = audit
        .rows
        .iter()
        .find(|r| r.action == "delete" && r.resource == "attachments")
        .unwrap_or_else(|| panic!("expected a delete/attachments entry, got {:?}", audit.rows));
    assert_eq!(
        entry.entity_id.as_deref(),
        Some(meta.id.to_string().as_str())
    );
    assert_eq!(entry.result, "ok");
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail present"))
            .expect("detail is json");
    assert_eq!(
        detail,
        serde_json::json!({
            "fileName": "note.txt",
            "sizeBytes": 16,
            "parentResource": "items",
            "parentId": "1"
        })
    );
    let history = state
        .audit
        .list(ListParams {
            filters: vec![
                banto_core::FilterState {
                    field: "recordResource".into(),
                    op: banto_core::FilterOp::Eq,
                    value: serde_json::json!("items"),
                },
                banto_core::FilterState {
                    field: "recordId".into(),
                    op: banto_core::FilterOp::Eq,
                    value: serde_json::json!("1"),
                },
            ],
            ..Default::default()
        })
        .await
        .expect("parent record history");
    assert_eq!(
        history
            .rows
            .iter()
            .filter(|row| row.resource == "attachments")
            .count(),
        2
    );
}
/// Issue #793 S2, the Tauri side of REST's
/// `an_attachment_upload_is_refused_when_its_editor_is_demoted_while_the_upload_is_open`:
/// a command receives the file bytes BEFORE [`require_role`] runs, so its
/// decision is already "as of when the bytes are in" - there is no open
/// upload to wait on, and nothing to decide twice. An editor demoted before
/// the command runs gets nothing stored and nothing audited as created; the
/// role change ended its session (Issue #204), so the answer is
/// `Unauthorized`, as on REST.
#[tokio::test]
async fn attachments_upload_decides_on_the_account_as_it_is_when_the_bytes_are_in() {
    let (state, dir) = app_state_with_tempdir().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    let editor_id = editor.id;
    state.set_session_for_test(Some(DesktopSession::Account(editor)));

    state
        .users
        .update_user(editor_id, "編集者", Role::Viewer)
        .await
        .expect("demote");

    let result = attachments_upload_body(
        &state,
        "items".to_string(),
        "1".to_string(),
        "note.txt".to_string(),
        b"hello attachment".to_vec(),
    )
    .await;
    assert!(
        matches!(result, Err(BantoError::Unauthorized)),
        "{result:?}"
    );

    let audit = state.audit.list(ListParams::default()).await.unwrap();
    assert!(
        audit
            .rows
            .iter()
            .all(|row| !(row.resource == "attachments" && row.action == "create")),
        "{:?}",
        audit.rows
    );
    let attachment_dir = dir.path().join("attachments");
    assert!(
        !attachment_dir.exists() || std::fs::read_dir(attachment_dir).unwrap().next().is_none(),
        "a refused upload must not write an attachment body"
    );
}

// Issue #1129: the parent rule on the read and delete commands.

fn refuse_the_first_item(
    _access: admin_template_core::attachment_wiring::AttachmentAccess,
    resource: &str,
    resource_id: &str,
) -> bool {
    resource == "items" && resource_id == "1"
}

/// An [`AppState`] signed in as `editor`, with a PNG attachment (so a
/// thumbnail exists) on item `1` and one on a second item. Returns the two
/// attachment ids and the second item's id.
async fn state_with_two_attached_items() -> (AppState, tempfile::TempDir, i64, i64, String) {
    let (state, dir) = app_state_with_tempdir().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));
    let other_item = seed_item(&state, "another parent").await.id.to_string();
    assert_ne!(other_item, "1");
    let png: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x10,
        0x50, 0x30, 0xF8, 0x0F, 0x00, 0x02, 0x04, 0x01, 0x60, 0x52, 0xE2, 0xA9, 0x61, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let mut ids = Vec::new();
    for resource_id in ["1", other_item.as_str()] {
        let meta = attachments_upload_body(
            &state,
            "items".to_string(),
            resource_id.to_string(),
            "p.png".to_string(),
            png.clone(),
        )
        .await
        .expect("seed upload");
        assert!(meta.has_thumbnail);
        ids.push(meta.id);
    }
    (state, dir, ids[0], ids[1], other_item)
}

/// The template's hooks allow everything: the three read bodies serve an
/// attachment of any parent, as the commands did before the guards existed.
#[tokio::test]
async fn attachments_read_commands_serve_every_parent_by_default() {
    let (state, _dir, first, second, other_item) = state_with_two_attached_items().await;
    assert_eq!(
        attachments_list_body(&state, "items", "1")
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        attachments_list_body(&state, "items", &other_item)
            .await
            .unwrap()
            .len(),
        1
    );
    for id in [first, second] {
        attachments_read_body_body(&state, id).await.expect("body");
        attachments_read_thumbnail_body(&state, id)
            .await
            .expect("thumbnail");
    }
}

/// When the parent rule refuses a read (injected - see
/// `attachment_wiring::with_attachment_refusal_for_tests`), the list is empty
/// and body / thumbnail are the `NotFound` of an id that does not exist; the
/// other parent is served as before. The REST twin is
/// `read_routes_hide_attachments_whose_parent_the_rule_refuses`.
#[tokio::test]
async fn attachments_read_commands_hide_what_the_parent_rule_refuses() {
    let (state, _dir, hidden, visible, other_item) = state_with_two_attached_items().await;
    admin_template_core::attachment_wiring::with_attachment_refusal_for_tests(
        refuse_the_first_item,
        async {
            assert!(attachments_list_body(&state, "items", "1")
                .await
                .unwrap()
                .is_empty());
            let body = attachments_read_body_body(&state, hidden).await;
            let thumbnail = attachments_read_thumbnail_body(&state, hidden).await;
            for result in [body, thumbnail] {
                assert!(
                    matches!(&result, Err(BantoError::NotFound { resource, id })
                        if resource == "attachments" && *id == hidden.to_string()),
                    "{result:?}"
                );
            }
            // The same value a missing id gets.
            let missing = attachments_read_body_body(&state, 999_999).await;
            assert!(
                matches!(&missing, Err(BantoError::NotFound { resource, id })
                    if resource == "attachments" && id == "999999"),
                "{missing:?}"
            );

            assert_eq!(
                attachments_list_body(&state, "items", &other_item)
                    .await
                    .unwrap()
                    .len(),
                1
            );
            attachments_read_body_body(&state, visible)
                .await
                .expect("another parent's body");
            attachments_read_thumbnail_body(&state, visible)
                .await
                .expect("another parent's thumbnail");
        },
    )
    .await;
}

/// When the parent rule refuses a delete, [`attachments_delete_body`] answers
/// `NotFound`, deletes nothing and records one `denied` row with the shared
/// detail. The REST twin is
/// `delete_route_refuses_an_attachment_whose_parent_the_rule_refuses`.
#[tokio::test]
async fn attachments_delete_refused_by_the_parent_rule_is_denied_and_not_found() {
    let (state, _dir, guarded, other, _other_item) = state_with_two_attached_items().await;
    admin_template_core::attachment_wiring::with_attachment_refusal_for_tests(
        refuse_the_first_item,
        async {
            let refused = attachments_delete_body(&state, guarded).await;
            assert!(
                matches!(&refused, Err(BantoError::NotFound { resource, id })
                    if resource == "attachments" && *id == guarded.to_string()),
                "{refused:?}"
            );
            attachments_delete_body(&state, other)
                .await
                .expect("another parent's attachment is deleted");
        },
    )
    .await;

    attachments_read_body_body(&state, guarded)
        .await
        .expect("the refused delete removed nothing");

    let audit = state.audit.list(ListParams::default()).await.unwrap();
    let denied: Vec<_> = audit
        .rows
        .iter()
        .filter(|r| r.resource == "attachments" && r.action == "denied")
        .collect();
    assert_eq!(denied.len(), 1, "{:?}", audit.rows);
    assert_eq!(denied[0].actor_username.as_deref(), Some("editor"));
    assert_eq!(denied[0].origin, "tauri");
    assert_eq!(denied[0].result, "denied");
    let detail: serde_json::Value =
        serde_json::from_str(denied[0].detail.as_deref().expect("detail")).unwrap();
    assert_eq!(
        detail,
        serde_json::json!({ "attachmentId": guarded.to_string(), "reason": "parent" })
    );
    let deleted: Vec<_> = audit
        .rows
        .iter()
        .filter(|r| r.resource == "attachments" && r.action == "delete")
        .collect();
    assert_eq!(deleted.len(), 1, "only the allowed delete is recorded");
    assert_eq!(
        deleted[0].entity_id.as_deref(),
        Some(other.to_string().as_str())
    );
}

fn refuse_uploading_to_the_first_item(
    access: admin_template_core::attachment_wiring::AttachmentAccess,
    resource: &str,
    resource_id: &str,
) -> bool {
    access == admin_template_core::attachment_wiring::AttachmentAccess::Upload
        && resource == "items"
        && resource_id == "1"
}

/// When the parent rule refuses an upload, [`attachments_upload_body`] by the
/// same `editor` answers the `NotFound` of a parent that does not exist,
/// stores nothing and records one `denied` row with the shared detail (no
/// `create` row); another parent takes the upload, and so does the refused
/// one once nothing is injected (the template's hook allows everything). The
/// REST twin is `upload_route_refuses_a_parent_the_rule_refuses`.
#[tokio::test]
async fn attachments_upload_refused_by_the_parent_rule_is_denied_and_not_found() {
    let (state, dir) = app_state_with_tempdir().await;
    let editor = state
        .users
        .create_user("editor", "password123", "編集者", Role::Editor)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(editor)));
    let other_item = seed_item(&state, "another parent").await.id.to_string();
    assert_ne!(other_item, "1");
    let upload = |resource_id: String| {
        attachments_upload_body(
            &state,
            "items".to_string(),
            resource_id,
            "note.txt".to_string(),
            b"hello attachment".to_vec(),
        )
    };

    let allowed = admin_template_core::attachment_wiring::with_attachment_refusal_for_tests(
        refuse_uploading_to_the_first_item,
        async {
            let refused = upload("1".to_string()).await;
            assert!(
                matches!(&refused, Err(BantoError::NotFound { resource, id })
                    if resource == "items" && id == "1"),
                "{refused:?}"
            );
            // The same answer as a parent that does not exist.
            let missing = upload("999999".to_string()).await;
            assert!(
                matches!(&missing, Err(BantoError::NotFound { resource, id })
                    if resource == "items" && id == "999999"),
                "{missing:?}"
            );
            let attachment_dir = dir.path().join("attachments");
            assert!(
                !attachment_dir.exists()
                    || std::fs::read_dir(attachment_dir).unwrap().next().is_none(),
                "a refused upload must not write an attachment body"
            );
            upload(other_item.clone())
                .await
                .expect("another parent takes the upload")
        },
    )
    .await;

    assert!(
        attachments_list_body(&state, "items", "1")
            .await
            .unwrap()
            .is_empty(),
        "the refused upload stored nothing"
    );

    let audit = state.audit.list(ListParams::default()).await.unwrap();
    let denied: Vec<_> = audit
        .rows
        .iter()
        .filter(|r| r.resource == "attachments" && r.action == "denied")
        .collect();
    assert_eq!(denied.len(), 1, "{:?}", audit.rows);
    assert_eq!(denied[0].actor_username.as_deref(), Some("editor"));
    assert_eq!(denied[0].origin, "tauri");
    assert_eq!(denied[0].result, "denied");
    let detail: serde_json::Value =
        serde_json::from_str(denied[0].detail.as_deref().expect("detail")).unwrap();
    assert_eq!(
        detail,
        serde_json::json!({ "resource": "items", "resourceId": "1", "reason": "parent" })
    );
    let created: Vec<_> = audit
        .rows
        .iter()
        .filter(|r| r.resource == "attachments" && r.action == "create")
        .collect();
    assert_eq!(created.len(), 1, "only the allowed upload is recorded");
    assert_eq!(
        created[0].entity_id.as_deref(),
        Some(allowed.id.to_string().as_str())
    );

    upload("1".to_string())
        .await
        .expect("template default: the same editor attaches to item 1");
}

/// Issue #1140: the caller the parent rules judge carries the per-user
/// permissions of the session the guard authorized - read in the same
/// authorization as the role floor ([`require_role_with_permissions`]), which
/// stays the floor whatever the session holds. The REST twin is
/// `attachment_caller_carries_the_permissions_of_the_request`.
#[tokio::test]
async fn attachment_caller_carries_the_permissions_of_the_authorized_session() {
    let (state, op) = permission_app_state().await;
    let operate = perm("equipment.operate");

    // The admin holds none.
    let (admin, held) = require_role_with_permissions(&state, Role::Viewer, "attachments")
        .await
        .unwrap();
    assert!(attachment_caller(&admin, &held).permissions.is_empty());

    users_update_body(
        &state,
        op.id,
        "Op",
        Role::Viewer,
        Some(1),
        Some(&["equipment.operate".to_string()]),
    )
    .await
    .unwrap();
    desktop_login(&state, "op").await;
    let (viewer, held) = require_role_with_permissions(&state, Role::Viewer, "attachments")
        .await
        .unwrap();
    let caller = attachment_caller(&viewer, &held);
    assert_eq!(caller.username, "op");
    assert_eq!(caller.role, Role::Viewer);
    assert!(caller.permissions.has(&operate));

    // A permission does not lift the role floor: refused and recorded.
    let denied_before = audit_action_count(&state, "denied").await;
    assert!(matches!(
        require_role_with_permissions(&state, Role::Editor, "attachments").await,
        Err(BantoError::Forbidden)
    ));
    assert_eq!(
        audit_action_count(&state, "denied").await,
        denied_before + 1
    );

    // No session: `Unauthorized`.
    state.set_session_for_test(None);
    assert!(matches!(
        require_role_with_permissions(&state, Role::Viewer, "attachments").await,
        Err(BantoError::Unauthorized)
    ));
}

/// Issue #1351: the attachment commands with a body, for a session whose
/// account must change its password (the part of
/// `a_pending_password_change_is_refused_by_every_command_but_the_named_ones`
/// that goes away with the attachments).
#[tokio::test]
async fn a_pending_password_change_is_refused_by_the_attachment_commands() {
    let state = &app_state().await;
    login_as_marked_admin(state).await;
    let answers = vec![
        (
            "attachments_list",
            attachments_list_body(state, "items", "1").await.map(drop),
        ),
        (
            "attachments_read_thumbnail",
            attachments_read_thumbnail_body(state, 1).await.map(drop),
        ),
        (
            "attachments_read_body",
            attachments_read_body_body(state, 1).await.map(drop),
        ),
        (
            "attachments_upload",
            attachments_upload_body(
                state,
                "items".to_string(),
                "1".to_string(),
                "a.png".to_string(),
                Vec::new(),
            )
            .await
            .map(drop),
        ),
        (
            "attachments_delete",
            attachments_delete_body(state, 1).await,
        ),
    ];
    assert_eq!(
        assert_all_refused_for_the_pending_change(answers),
        ATTACHMENTS_COMMANDS_CALLED
    );
    assert_the_refusals_left_no_trace(state, "newcomer").await;
}

/// The audit rows about attachments: `(action, result)`.
async fn attachment_audit(state: &AppState) -> Vec<(String, String)> {
    let rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.into_iter()
        .filter(|row| row.resource == "attachments")
        .map(|row| (row.action, row.result))
        .collect()
}

fn same_error<T: std::fmt::Debug>(result: Result<T, BantoError>, expected: BantoError) {
    let actual = result.expect_err("an error");
    assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
}

/// Issue #1361 (design §7), the Tauri twin of REST's
/// `rest_attachments_of_an_item_in_the_trash_answer_like_missing_ones_until_restored`:
/// while an item is in the trash (also while it is being purged) its
/// attachments are not listed, not readable (body, thumbnail) and not
/// deletable - each answered like an attachment that does not exist, with
/// nothing in the audit log - and restoring the item brings them back.
#[tokio::test]
async fn attachments_of_an_item_in_the_trash_answer_like_missing_ones_until_restored() {
    use admin_template_core::attachment_wiring::attachment_not_found;
    let TrashState {
        state,
        direct,
        _dir,
    } = trash_app_state_as(Role::Editor).await;
    let gone = seed_item(&state, "Gone").await.id;
    let stays = seed_item(&state, "Stays").await.id;
    // A 1x1 PNG: an attachment with a thumbnail.
    let png: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x10,
        0x50, 0x30, 0xF8, 0x0F, 0x00, 0x02, 0x04, 0x01, 0x60, 0x52, 0xE2, 0xA9, 0x61, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let mut ids = Vec::new();
    for item in [gone, stays] {
        let meta = attachments_upload_body(
            &state,
            "items".to_string(),
            item.to_string(),
            "p.png".to_string(),
            png.clone(),
        )
        .await
        .expect("upload");
        assert!(meta.has_thumbnail);
        ids.push(meta.id);
    }
    let (picture, other) = (ids[0], ids[1]);
    let audit_before = attachment_audit(&state).await;
    assert_eq!(audit_before.len(), 2, "{audit_before:?}");
    let stored = || async {
        sqlx::query_scalar::<_, i64>("SELECT id FROM attachments ORDER BY id")
            .fetch_all(&direct)
            .await
            .expect("attachment rows")
    };

    let trash_id = items_delete_body(&state, gone, None)
        .await
        .expect("delete")
        .expect("a trash id")
        .trash_id;
    for purging in [false, true] {
        if purging {
            // Restore, delete again and mark the row for the purge: being
            // purged counts as in the trash.
            let again = items_delete_body(&state, gone, None)
                .await
                .expect("delete again")
                .expect("a trash id")
                .trash_id;
            // (What `TrashService::begin_purge` writes; this crate does not
            // depend on `banto-admin-services` directly.)
            sqlx::query(
                "UPDATE trash SET purging_at = '2026-12-30T00:00:00Z', snapshot = '', \
                 title = '', deleted_by = NULL WHERE id = ?",
            )
            .bind(again)
            .execute(&direct)
            .await
            .expect("mark for the purge");
        }
        assert!(attachments_list_body(&state, "items", &gone.to_string())
            .await
            .expect("list")
            .is_empty());
        same_error(
            attachments_read_body_body(&state, picture).await,
            attachment_not_found(picture),
        );
        same_error(
            attachments_read_thumbnail_body(&state, picture).await,
            attachment_not_found(picture),
        );
        same_error(
            attachments_delete_body(&state, picture).await,
            attachment_not_found(picture),
        );
        // Kept, and nothing recorded: neither a `delete` nor a `denied`.
        assert_eq!(stored().await, [picture, other], "purging: {purging}");
        assert_eq!(attachment_audit(&state).await, audit_before);
        // The other item's attachment is not affected.
        assert_eq!(
            attachments_list_body(&state, "items", &stays.to_string())
                .await
                .expect("list")
                .len(),
            1
        );
        attachments_read_body_body(&state, other)
            .await
            .expect("the other body");

        if !purging {
            // Restored: listed and readable again.
            items_restore_body(&state, vec![trash_id])
                .await
                .expect("restore");
            let listed = attachments_list_body(&state, "items", &gone.to_string())
                .await
                .expect("list");
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].id, picture);
            assert_eq!(
                attachments_read_body_body(&state, picture)
                    .await
                    .expect("body"),
                png
            );
            attachments_read_thumbnail_body(&state, picture)
                .await
                .expect("thumbnail");
        }
    }
}

/// Issue #1361 (design §7), the Tauri twin of REST's
/// `rest_an_upload_is_taken_back_when_its_item_goes_to_the_trash_meanwhile`:
/// the parent is looked at again once the file is stored. Gone meanwhile, the
/// answer is the one of a parent that does not exist, with no row, no file,
/// no `create` and no `denied`.
#[tokio::test]
async fn an_upload_is_taken_back_when_its_item_goes_to_the_trash_meanwhile() {
    use admin_template_core::attachment_wiring::{
        attachment_parent_not_found, with_before_upload_recheck_for_tests, BeforeUploadRecheck,
    };
    let TrashState {
        state,
        direct,
        _dir,
    } = trash_app_state_as(Role::Editor).await;
    let item = seed_item(&state, "Racing").await.id;
    let items = state.items.clone();
    let interrupt: BeforeUploadRecheck = std::sync::Arc::new(move |meta| {
        let items = items.clone();
        Box::pin(async move {
            items
                .delete_as(meta.resource_id.parse().unwrap(), None, Some("someone"))
                .await
                .expect("delete to the trash");
        })
    });
    let answer = with_before_upload_recheck_for_tests(
        interrupt,
        attachments_upload_body(
            &state,
            "items".to_string(),
            item.to_string(),
            "a.txt".to_string(),
            b"racing".to_vec(),
        ),
    )
    .await;
    assert_eq!(trash_count(&direct).await, 1, "the interruption ran");
    same_error(
        answer,
        attachment_parent_not_found("items", &item.to_string()),
    );
    // The same answer as an upload to an item that never existed.
    same_error(
        attachments_upload_body(
            &state,
            "items".to_string(),
            "987654".to_string(),
            "a.txt".to_string(),
            b"racing".to_vec(),
        )
        .await,
        attachment_parent_not_found("items", "987654"),
    );
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attachments")
        .fetch_one(&direct)
        .await
        .expect("count");
    assert_eq!(rows, 0);
    assert_eq!(attachment_audit(&state).await, []);
}
// --- end M20 attachments command tests ---------------------------------

// --- Issue #204: session revocation across transports and processes ----
//
// Two (or three) `AppState`s over ONE on-disk DB, each with its own pool,
// stand for separate app processes. One of them also serves the REST
// account routes (a real TCP server, driven with plain HTTP/1.1 so this
// crate needs no HTTP client dependency).

use banto_server::routes::{extra_auth_router, users_router};
use banto_server::{auth_routes, start, GrantRegistry, GrantSpec, LoginOutcome};

const REVOCATION_PASSWORD: &str = "password123";

#[derive(Clone, Copy, Debug)]
enum AccountChange {
    Delete,
    Demote,
    /// Issue #1351.
    Disable,
    PasswordChange,
    PasswordReset,
}

const ALL_CHANGES: [AccountChange; 5] = [
    AccountChange::Delete,
    AccountChange::Demote,
    AccountChange::Disable,
    AccountChange::PasswordChange,
    AccountChange::PasswordReset,
];

/// `operator` (admin), `bystander` (editor, never affected) and `target`
/// (admin, the account changed; its id is returned), in the DB behind
/// `state`.
async fn seed_revocation_accounts(state: &AppState) -> i64 {
    state
        .users
        .create_user("operator", REVOCATION_PASSWORD, "操作者", Role::Admin)
        .await
        .expect("create admin");
    state
        .users
        .create_user("bystander", REVOCATION_PASSWORD, "無関係", Role::Editor)
        .await
        .expect("create bystander");
    state
        .users
        .create_user("target", REVOCATION_PASSWORD, "対象", Role::Admin)
        .await
        .expect("create target")
        .id
}

/// The webview session `auth_login` establishes (same verify + store).
async fn desktop_login(state: &AppState, username: &str) {
    let user = state
        .users
        .verify(username, REVOCATION_PASSWORD)
        .await
        .unwrap()
        .expect("valid credentials");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
}

/// A LAN session on `state`'s embedded-server auth state.
async fn rest_token(state: &AppState, username: &str, remember: bool) -> String {
    match state
        .rest_auth
        .login_rate_limited(None, username, REVOCATION_PASSWORD, remember)
        .await
    {
        LoginOutcome::Success(token) => token,
        other => panic!("REST login of {username} failed: {other:?}"),
    }
}

/// The account routes of the embedded server, on an OS-picked port.
async fn serve_account_routes(state: &AppState) -> RunningServer {
    let router = users_router(
        state.users.clone(),
        state.audit.clone(),
        state.rest_auth.clone(),
    )
    .merge(extra_auth_router(
        state.users.clone(),
        state.rest_auth.clone(),
        state.audit.clone(),
        {
            let mut grants = GrantRegistry::new();
            grants
                .register(GrantSpec::public_viewer(state.settings.clone()))
                .unwrap();
            std::sync::Arc::new(grants)
        },
        None,
    ))
    .merge(auth_routes(state.rest_auth.clone()));
    start(
        ServerConfig {
            bind: "127.0.0.1".to_string(),
            port: 0,
        },
        router,
    )
    .await
    .expect("start test server")
}

/// One HTTP/1.1 request; returns (status, raw body).
async fn http(
    server: &RunningServer,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> (u16, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let addr = server.local_addr();
    let body = body.map(|value| value.to_string()).unwrap_or_default();
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\
         X-Banto-Client: banto\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n",
        body.len()
    );
    if let Some(token) = token {
        request.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(&body);
    let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
    stream.write_all(request.as_bytes()).await.expect("write");
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await.expect("read");
    let text = String::from_utf8_lossy(&response).into_owned();
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("malformed response: {text}"));
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, body)| body.to_string())
        .unwrap_or_default();
    (status, body)
}

async fn rest_session_is_live(server: &RunningServer, token: &str) -> bool {
    let (status, body) = http(server, "GET", "/api/auth/check", Some(token), None).await;
    assert_eq!(status, 200, "check: {body}");
    body.contains("true")
}

fn assert_unauthorized<T: std::fmt::Debug>(result: Result<T, BantoError>, what: &str) {
    match result {
        Err(BantoError::Unauthorized) => {}
        other => panic!("{what}: expected Unauthorized, got {other:?}"),
    }
}

/// The target's desktop session in `state` must be gone: guarded
/// commands refuse it (the issue's scenario: creating an admin), and the
/// cached session is cleared.
async fn assert_desktop_session_ended(state: &AppState, change: AccountChange) {
    assert_unauthorized(
        users_create_body(
            state,
            "intruder",
            REVOCATION_PASSWORD,
            "侵入者",
            Role::Admin,
            false,
        )
        .await,
        &format!("{change:?}: users_create from the old desktop session"),
    );
    assert_unauthorized(
        require_role(state, Role::Viewer, "items").await,
        &format!("{change:?}: any role from the old desktop session"),
    );
    assert!(
        state
            .auth
            .lock()
            .expect("auth mutex poisoned")
            .session
            .is_none(),
        "{change:?}: the ended desktop session must be cleared"
    );
    assert!(state
        .users
        .get_by_username("intruder")
        .await
        .unwrap()
        .is_none());
}

/// The target's LAN sessions (regular + Remember me) must be refused.
async fn assert_lan_sessions_ended(
    server: &RunningServer,
    tokens: [&str; 2],
    change: AccountChange,
) {
    for (label, token) in ["regular", "remember-me"].into_iter().zip(tokens) {
        let intruder = serde_json::json!({
            "username": format!("intruder-{label}"),
            "password": REVOCATION_PASSWORD,
            "displayName": "侵入者",
            "role": "admin",
        });
        let (status, _) = http(server, "POST", "/api/users", Some(token), Some(intruder)).await;
        assert_eq!(status, 401, "{change:?}: the {label} LAN session");
        assert!(
            !rest_session_is_live(server, token).await,
            "{change:?}: the {label} LAN session must report logged out"
        );
    }
}

/// A change made from a DESKTOP (Tauri command bodies) ends the
/// account's desktop session in another process and its LAN sessions.
#[tokio::test]
async fn desktop_changes_end_the_accounts_other_desktop_and_lan_sessions() {
    for change in ALL_CHANGES {
        let dir = tempfile::tempdir().expect("tempdir");
        let operator_desktop = app_state_in(&dir).await;
        let target_desktop = app_state_in(&dir).await;
        let target_id = seed_revocation_accounts(&operator_desktop).await;
        desktop_login(&operator_desktop, "operator").await;
        desktop_login(&target_desktop, "target").await;
        let server = serve_account_routes(&operator_desktop).await;
        let target_regular = rest_token(&operator_desktop, "target", false).await;
        let target_remembered = rest_token(&operator_desktop, "target", true).await;
        let bystander = rest_token(&operator_desktop, "bystander", true).await;
        assert!(require_role(&target_desktop, Role::Admin, "users")
            .await
            .is_ok());
        assert!(rest_session_is_live(&server, &target_remembered).await);

        let self_service_desktop = match change {
            AccountChange::Delete => {
                users_delete_body(&operator_desktop, target_id, None)
                    .await
                    .unwrap();
                None
            }
            AccountChange::Demote => {
                users_update_body(
                    &operator_desktop,
                    target_id,
                    "対象",
                    Role::Viewer,
                    None,
                    None,
                )
                .await
                .unwrap();
                None
            }
            AccountChange::Disable => {
                users_set_disabled_body(&operator_desktop, target_id, true, None)
                    .await
                    .unwrap();
                None
            }
            AccountChange::PasswordReset => {
                users_reset_password_body(&operator_desktop, target_id, "resetpassword1", false)
                    .await
                    .unwrap();
                None
            }
            AccountChange::PasswordChange => {
                // The target changes it from a THIRD desktop process.
                let own = app_state_in(&dir).await;
                desktop_login(&own, "target").await;
                change_own_password(&own, REVOCATION_PASSWORD, "newpassword1")
                    .await
                    .unwrap();
                Some(own)
            }
        };

        assert_desktop_session_ended(&target_desktop, change).await;
        assert_lan_sessions_ended(&server, [&target_regular, &target_remembered], change).await;
        assert!(
            require_role(&operator_desktop, Role::Admin, "users")
                .await
                .is_ok(),
            "{change:?}: the operator's desktop session must survive"
        );
        assert!(
            rest_session_is_live(&server, &bystander).await,
            "{change:?}: the bystander's LAN session must survive"
        );
        if let Some(own) = self_service_desktop {
            assert!(
                require_role(&own, Role::Admin, "users").await.is_ok(),
                "{change:?}: the desktop that changed the password keeps its session"
            );
        }
        server.stop().await;
    }
}

/// A change made over REST (the embedded LAN server) ends the account's
/// desktop session - in another process - and its other LAN sessions.
#[tokio::test]
async fn lan_changes_end_the_accounts_desktop_and_other_lan_sessions() {
    for change in ALL_CHANGES {
        let dir = tempfile::tempdir().expect("tempdir");
        let host = app_state_in(&dir).await;
        let target_desktop = app_state_in(&dir).await;
        let target_id = seed_revocation_accounts(&host).await;
        desktop_login(&host, "bystander").await;
        desktop_login(&target_desktop, "target").await;
        let server = serve_account_routes(&host).await;
        let operator = rest_token(&host, "operator", false).await;
        let target_regular = rest_token(&host, "target", false).await;
        let target_remembered = rest_token(&host, "target", true).await;

        let survivor = match change {
            AccountChange::Delete => {
                let path = format!("/api/users/{target_id}");
                let (status, _) = http(&server, "DELETE", &path, Some(&operator), None).await;
                assert_eq!(status, 204);
                None
            }
            AccountChange::Demote => {
                let path = format!("/api/users/{target_id}");
                let body = serde_json::json!({ "displayName": "対象", "role": "viewer" });
                let (status, _) = http(&server, "PUT", &path, Some(&operator), Some(body)).await;
                assert_eq!(status, 200);
                None
            }
            AccountChange::Disable => {
                let path = format!("/api/users/{target_id}/disabled");
                let body = serde_json::json!({ "disabled": true });
                let (status, _) = http(&server, "PUT", &path, Some(&operator), Some(body)).await;
                assert_eq!(status, 200);
                None
            }
            AccountChange::PasswordReset => {
                let path = format!("/api/users/{target_id}/reset-password");
                let body = serde_json::json!({ "newPassword": "resetpassword1" });
                let (status, _) = http(&server, "POST", &path, Some(&operator), Some(body)).await;
                assert_eq!(status, 200);
                None
            }
            AccountChange::PasswordChange => {
                let device = rest_token(&host, "target", false).await;
                let body = serde_json::json!({
                    "currentPassword": REVOCATION_PASSWORD,
                    "newPassword": "newpassword1",
                });
                let (status, _) = http(
                    &server,
                    "POST",
                    "/api/auth/change-password",
                    Some(&device),
                    Some(body),
                )
                .await;
                assert_eq!(status, 200);
                Some(device)
            }
        };

        assert_desktop_session_ended(&target_desktop, change).await;
        assert_lan_sessions_ended(&server, [&target_regular, &target_remembered], change).await;
        assert!(
            require_role(&host, Role::Viewer, "items").await.is_ok(),
            "{change:?}: the bystander's desktop session must survive"
        );
        assert!(
            rest_session_is_live(&server, &operator).await,
            "{change:?}: the operator's LAN session must survive"
        );
        if let Some(device) = survivor {
            assert!(
                rest_session_is_live(&server, &device).await,
                "{change:?}: the LAN session that changed the password keeps working"
            );
        }
        server.stop().await;
    }
}

/// The `users` / `auth` audit rows of `state` with `action`, oldest first.
async fn account_audit_rows(state: &AppState, action: &str) -> Vec<serde_json::Value> {
    let mut rows: Vec<serde_json::Value> = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows
        .iter()
        .filter(|r| r.action == action && (r.resource == "users" || r.resource == "auth"))
        .map(|r| serde_json::to_value(r).expect("audit row"))
        .collect();
    rows.sort_by_key(|row| row["id"].as_i64());
    rows
}

/// The parsed `detail` of an audit row (a JSON string on the wire).
fn detail_of(row: &serde_json::Value) -> serde_json::Value {
    match row["detail"].as_str() {
        Some(raw) => serde_json::from_str(raw).expect("detail is JSON"),
        None => serde_json::Value::Null,
    }
}

/// Issue #1351: `users_set_disabled` - the admin floor (`Forbidden` + one
/// `denied` row), the refusals, the same row and audit rows as REST's
/// `PUT /api/users/{id}/disabled`, and enabling.
#[tokio::test]
async fn users_set_disabled_guards_answers_and_audits_like_rest() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    let bystander_desktop = app_state_in(&dir).await;
    let target_id = seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    desktop_login(&bystander_desktop, "bystander").await;
    let operator_id = operator_desktop
        .users
        .get_by_username("operator")
        .await
        .unwrap()
        .unwrap()
        .id;

    // An editor: Forbidden, one `denied` row, nothing changed.
    let err = users_set_disabled_body(&bystander_desktop, target_id, true, None)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden), "{err:?}");
    let denied = account_audit_rows(&operator_desktop, "denied").await;
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0]["actorUsername"], "bystander");
    assert_eq!(denied[0]["resource"], "users");
    assert_eq!(denied[0]["origin"], "tauri");
    assert_eq!(denied[0]["result"], "denied");
    // Nobody logged in: Unauthorized.
    let nobody = app_state_in(&dir).await;
    assert_unauthorized(
        users_set_disabled_body(&nobody, target_id, true, None).await,
        "no session",
    );
    // Oneself (the acting id is the session's, not an argument), a stale
    // version and a missing id.
    let err = users_set_disabled_body(&operator_desktop, operator_id, true, None)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, BantoError::Other(m) if m == "自分自身を無効にすることはできません"),
        "{err:?}"
    );
    let err = users_set_disabled_body(&operator_desktop, target_id, true, Some(99))
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Conflict { .. }), "{err:?}");
    let err = users_set_disabled_body(&operator_desktop, 9999, true, None)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::NotFound { .. }), "{err:?}");
    assert!(account_audit_rows(&operator_desktop, "disable")
        .await
        .is_empty());

    // Disable, then the same request over REST's twin shape.
    let disabled = users_set_disabled_body(&operator_desktop, target_id, true, Some(1))
        .await
        .unwrap();
    let wire = serde_json::to_value(&disabled).unwrap();
    let stamp = wire["disabledAt"].as_str().expect("disabledAt").to_string();
    assert_eq!(wire["id"], target_id);
    assert_eq!(wire["version"], 2);
    assert_eq!(wire["permissions"], serde_json::json!([]));
    // Again: nothing changes, nothing more is recorded.
    let again = users_set_disabled_body(&operator_desktop, target_id, true, None)
        .await
        .unwrap();
    assert_eq!(serde_json::to_value(&again).unwrap(), wire);
    let listed = users_list_body(&operator_desktop).await.unwrap();
    let row = listed.iter().find(|u| u.user.id == target_id).unwrap();
    assert_eq!(row.user.disabled_at.as_deref(), Some(stamp.as_str()));

    let enabled = users_set_disabled_body(&operator_desktop, target_id, false, Some(2))
        .await
        .unwrap();
    assert_eq!(enabled.user.disabled_at, None);
    assert_eq!(enabled.user.version, 3);

    let disable = account_audit_rows(&operator_desktop, "disable").await;
    let enable = account_audit_rows(&operator_desktop, "enable").await;
    assert_eq!((disable.len(), enable.len()), (1, 1));
    for (row, before, after) in [
        (
            &disable[0],
            serde_json::Value::Null,
            serde_json::json!(stamp),
        ),
        (
            &enable[0],
            serde_json::json!(stamp),
            serde_json::Value::Null,
        ),
    ] {
        assert_eq!(row["actorUsername"], "operator");
        assert_eq!(row["resource"], "users");
        assert_eq!(row["entityId"], target_id.to_string());
        assert_eq!(row["origin"], "tauri");
        assert_eq!(row["result"], "ok");
        assert_eq!(
            detail_of(row),
            serde_json::json!({
                "username": "target",
                "role": "admin",
                "changes": [{ "field": "disabledAt", "before": before, "after": after }],
            })
        );
    }

    // The last administrator that can log in cannot be disabled.
    users_set_disabled_body(&operator_desktop, target_id, true, None)
        .await
        .unwrap();
    let target_desktop = app_state_in(&dir).await;
    assert!(login_body(
        &target_desktop,
        "target".to_string(),
        REVOCATION_PASSWORD.to_string()
    )
    .await
    .is_ok_and(|result| !result.success));
    users_update_body(
        &operator_desktop,
        operator_id,
        "操作者",
        Role::Editor,
        None,
        None,
    )
    .await
    .expect_err("the disabled administrator does not count");
}

/// Issue #1351: a disabled account cannot log in - desktop login, LAN login
/// and the stored autologin credential - and each answer is the one of a
/// wrong password; only the audit row carries `reason: account_disabled`.
#[tokio::test]
async fn a_disabled_account_is_refused_like_a_wrong_password_and_audited_with_the_reason() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    let target_desktop = app_state_in(&dir).await;
    let target_id = seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    let server = serve_account_routes(&operator_desktop).await;
    users_set_disabled_body(&operator_desktop, target_id, true, None)
        .await
        .unwrap();

    // Desktop: the same `LoginResult` for the right and for a wrong password.
    let attempt = |password: &'static str| {
        let state = &target_desktop;
        async move {
            let result = login_body(state, "target".to_string(), password.to_string())
                .await
                .expect("login_body");
            serde_json::to_value(&result).expect("LoginResult")
        }
    };
    let right_password = attempt(REVOCATION_PASSWORD).await;
    let wrong_password = attempt("wrong-password").await;
    assert_eq!(right_password, wrong_password);
    assert_eq!(right_password["success"], false);
    assert_unauthorized(
        require_role(&target_desktop, Role::Viewer, "items").await,
        "no session was installed",
    );

    // LAN: the same status and body.
    let lan = |password: &'static str| {
        let server = &server;
        async move {
            let body = serde_json::json!({ "username": "target", "password": password });
            http(server, "POST", "/api/auth/login", None, Some(body)).await
        }
    };
    let right_password = lan(REVOCATION_PASSWORD).await;
    let wrong_password = lan("wrong-password").await;
    assert_eq!(right_password, wrong_password);
    assert!(
        right_password.1.contains("\"success\":false"),
        "{right_password:?}"
    );

    // Autologin cannot be registered for it, and a stored credential's
    // refusal says why in its audit detail.
    autologin_enable_body(&operator_desktop, "target", REVOCATION_PASSWORD)
        .await
        .expect_err("a disabled account cannot be registered for autologin");
    assert_eq!(
        autologin_failed_detail(&LoginCheck::AccountDisabled),
        serde_json::json!({ "via": "autologin", "reason": "account_disabled" })
    );
    assert_eq!(
        autologin_failed_detail(&LoginCheck::Rejected),
        serde_json::json!({ "via": "autologin" })
    );

    // The audit rows: per origin, one with the reason (the right password)
    // and one without (the wrong one). No `login` row for the target.
    let failed = account_audit_rows(&operator_desktop, "login_failed").await;
    for origin in ["tauri", "rest"] {
        let details: Vec<serde_json::Value> = failed
            .iter()
            .filter(|row| row["origin"] == origin && row["actorUsername"] == "target")
            .map(detail_of)
            .collect();
        assert_eq!(
            details,
            vec![
                serde_json::json!({ "reason": "account_disabled" }),
                serde_json::Value::Null
            ],
            "{origin}: {failed:?}"
        );
    }
    assert!(account_audit_rows(&operator_desktop, "login")
        .await
        .iter()
        .all(|row| row["actorUsername"] != "target"));
    server.stop().await;
}

/// Issue #1351, the second guard: an account disabled WITHOUT its epoch
/// advancing (a restore, a direct edit) still loses its desktop and LAN
/// sessions - the re-read of the account does not find it.
#[tokio::test]
async fn an_account_disabled_without_an_epoch_change_loses_its_sessions() {
    let dir = tempfile::tempdir().expect("tempdir");
    let host = app_state_in(&dir).await;
    let target_desktop = app_state_in(&dir).await;
    seed_revocation_accounts(&host).await;
    desktop_login(&target_desktop, "target").await;
    let server = serve_account_routes(&host).await;
    let regular = rest_token(&host, "target", false).await;
    let remembered = rest_token(&host, "target", true).await;
    assert!(rest_session_is_live(&server, &remembered).await);

    let direct = admin_template_core::db::init_db(&dir.path().join("admin-template.sqlite3"))
        .await
        .expect("open the same database");
    sqlx::query("UPDATE users SET disabled_at = datetime('now') WHERE username = 'target'")
        .execute(direct.as_sqlite().expect("sqlite"))
        .await
        .expect("disable directly");

    assert_desktop_session_ended(&target_desktop, AccountChange::Disable).await;
    assert_lan_sessions_ended(&server, [&regular, &remembered], AccountChange::Disable).await;
    server.stop().await;
}

/// A display-name edit is not a revocation, and the desktop session
/// picks up the new name from the DB (not the login-time copy).
#[tokio::test]
async fn desktop_session_follows_a_display_name_edit_without_ending() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    let target_desktop = app_state_in(&dir).await;
    let target_id = seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    desktop_login(&target_desktop, "target").await;

    users_update_body(
        &operator_desktop,
        target_id,
        "対象（改名）",
        Role::Admin,
        None,
        None,
    )
    .await
    .unwrap();

    let current = require_role(&target_desktop, Role::Admin, "users")
        .await
        .expect("the session survives");
    assert_eq!(current.display_name, "対象（改名）");
}

/// Review of #230: a check whose read was in flight while this session's
/// own password change committed and re-bound it must not report it as
/// ended. The read is "held" by running `current_session`'s two halves
/// with the change in between: snapshot (epoch 0) -> change + re-bind
/// (epoch 1) -> read (epoch 1) -> settle.
#[tokio::test]
async fn a_desktop_session_rebound_while_its_check_was_in_flight_stays_valid() {
    let dir = tempfile::tempdir().expect("tempdir");
    let changer = app_state_in(&dir).await;
    let other = app_state_in(&dir).await;
    seed_revocation_accounts(&changer).await;
    desktop_login(&changer, "target").await;
    desktop_login(&other, "target").await;
    let snapshot = |state: &AppState| {
        let (session, seq) = read_slot(state);
        (session.expect("a session"), seq)
    };
    let (changer_before, changer_seq) = snapshot(&changer);
    let (other_before, other_seq) = snapshot(&other);

    change_own_password(&changer, REVOCATION_PASSWORD, "newpassword1")
        .await
        .expect("password change");

    // Issue #260: the re-bind advanced the slot's `seq`, so the settle
    // writes nothing and reports `Stale`; the ordinary commands'
    // `current_session` still takes the re-bound session as valid.
    let fresh = read_session_source(&changer, &changer_before)
        .await
        .unwrap()
        .fresh;
    match settle_session(&changer, &changer_before, fresh, changer_seq) {
        Settled::Stale {
            valid_now: Some(DesktopSession::Account(user)),
            ..
        } => assert_eq!(user.auth_epoch, 1),
        other => panic!("the re-bound session must stay valid, got {other:?}"),
    }
    assert!(require_role(&changer, Role::Admin, "users").await.is_ok());

    // The same interleaving for a session that was NOT re-bound: the
    // store's new epoch is not adopted on its behalf.
    let fresh = read_session_source(&other, &other_before)
        .await
        .unwrap()
        .fresh;
    assert!(matches!(
        settle_session(&other, &other_before, fresh, other_seq),
        Settled::Settled { session: None, .. }
    ));
    assert!(other
        .auth
        .lock()
        .expect("auth mutex poisoned")
        .session
        .is_none());
}

/// Re-creating a deleted account under the same username (a new row id,
/// epoch 0 again) must not revive the old account's desktop session.
#[tokio::test]
async fn a_recreated_account_does_not_inherit_the_old_desktop_session() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    let target_desktop = app_state_in(&dir).await;
    let target_id = seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    desktop_login(&target_desktop, "target").await;

    users_delete_body(&operator_desktop, target_id, None)
        .await
        .unwrap();
    users_create_body(
        &operator_desktop,
        "target",
        REVOCATION_PASSWORD,
        "別人",
        Role::Admin,
        false,
    )
    .await
    .unwrap();

    assert_unauthorized(
        require_role(&target_desktop, Role::Viewer, "items").await,
        "the old session of a re-created username",
    );
}

/// The synthetic auth-disabled session has no `users` row: it works with no
/// accounts at all, and is checked against the mode instead.
#[tokio::test]
async fn the_auth_disabled_local_session_lives_only_while_the_mode_is_on() {
    let state = app_state().await;
    // The stored key itself: this test is about the session following the
    // mode, with no accounts at all (requiring login through the app needs an
    // administrator, ADR-0034 §6).
    let enable = |disabled: bool| {
        let settings = state.settings.clone();
        async move {
            settings
                .set("auth.disabled", if disabled { "true" } else { "false" })
                .await
                .unwrap();
        }
    };
    enable(true).await;
    state.set_session_for_test(Some(DesktopSession::AuthDisabledLocal(UserIdentity {
        id: LOCAL_SESSION_ID,
        username: "local".to_string(),
        display_name: "ローカルユーザー".to_string(),
        role: Role::Admin,
        auth_epoch: 0,
        account_uid: None,
    })));
    assert!(require_role(&state, Role::Admin, "settings").await.is_ok());

    // ...but only while auth-disabled mode is on: turning it off ends
    // the synthetic session on the next command.
    enable(false).await;
    assert_unauthorized(
        require_role(&state, Role::Viewer, "settings").await,
        "the local session after auth-disabled mode was turned off",
    );
    assert!(state
        .auth
        .lock()
        .expect("auth mutex poisoned")
        .session
        .is_none());
}

/// A `users` row that happens to have the synthetic session's display id
/// (0) is still an account: validated, and revoked when it changes.
#[tokio::test]
async fn an_account_with_id_zero_is_still_revalidated() {
    let state = app_state().await;
    seed_revocation_accounts(&state).await;
    let mut user = state
        .users
        .verify("target", REVOCATION_PASSWORD)
        .await
        .unwrap()
        .unwrap();
    user.id = LOCAL_SESSION_ID;
    state.set_session_for_test(Some(DesktopSession::Account(user)));
    assert_unauthorized(
        require_role(&state, Role::Viewer, "items").await,
        "an account session whose id does not match its row",
    );
}

// --- Issue #260: the session slot's seq and compare-and-set ------------
//
// docs/design/session-controller-design.md §4.3/§8.3: the command BODIES are
// driven with their slow `.await` (verify / auth-mode
// read) held at an injected gate, so the completion order is fixed by
// the test, not by the scheduler.

use tokio::sync::oneshot;

const SLOT_PASSWORD: &str = "password123";

/// The test's end of a one-shot gate: `entered` resolves once the held
/// command reached the injected `.await`; sending on `release` lets it
/// continue.
struct Hold {
    entered: oneshot::Receiver<()>,
    release: oneshot::Sender<()>,
}

type GateSlot = Arc<Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>>;

fn gate() -> (GateSlot, Hold) {
    let (entered_tx, entered_rx) = oneshot::channel();
    let (release_tx, release_rx) = oneshot::channel();
    (
        Arc::new(Mutex::new(Some((entered_tx, release_rx)))),
        Hold {
            entered: entered_rx,
            release: release_tx,
        },
    )
}

/// The FIRST caller through `gate` stops here until released; later
/// callers pass straight through.
async fn pass_gate(gate: &GateSlot) {
    let taken = gate.lock().expect("gate mutex").take();
    if let Some((entered, release)) = taken {
        let _ = entered.send(());
        let _ = release.await;
    }
}

/// Hold the first `auth_login` verification of `state`.
fn hold_verify(state: &mut AppState) -> Hold {
    let (slot, hold) = gate();
    let users = state.users.clone();
    state.auth_io.verify = Arc::new(move |username, password| {
        let slot = slot.clone();
        let users = users.clone();
        Box::pin(async move {
            pass_gate(&slot).await;
            users.verify_login(&username, &password).await
        })
    });
    hold
}

/// Hold the first `auth_logout` auth-mode read of `state`.
fn hold_auth_mode(state: &mut AppState) -> Hold {
    let (slot, hold) = gate();
    let settings = state.settings.clone();
    state.auth_io.auth_mode = Arc::new(move || {
        let slot = slot.clone();
        let settings = settings.clone();
        Box::pin(async move {
            pass_gate(&slot).await;
            settings.auth_config().await
        })
    });
    hold
}

/// Hold the `nth` (1-based) auth-mode read of `state` - whichever command
/// makes it - either before the settings read (`after_read: false`, the
/// held read sees what is stored when it is released) or after it
/// (`true`, the held command carries the value read BEFORE the hold).
fn hold_auth_mode_call(state: &mut AppState, nth: usize, after_read: bool) -> Hold {
    let (slot, hold) = gate();
    let settings = state.settings.clone();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    state.auth_io.auth_mode = Arc::new(move || {
        let (slot, settings, calls) = (slot.clone(), settings.clone(), calls.clone());
        Box::pin(async move {
            let this = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            if this != nth {
                return settings.auth_config().await;
            }
            if after_read {
                let config = settings.auth_config().await;
                pass_gate(&slot).await;
                config
            } else {
                pass_gate(&slot).await;
                settings.auth_config().await
            }
        })
    });
    hold
}

fn is_local(session: &Option<DesktopSession>) -> bool {
    matches!(session, Some(DesktopSession::AuthDisabledLocal(user)) if user.username == "local")
}

async fn audit_action_count(state: &AppState, action: &str) -> usize {
    state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows
        .iter()
        .filter(|row| row.action == action)
        .count()
}

/// Poll `$fut` until the command reaches its gate (it must not finish
/// first).
macro_rules! run_until_held {
    ($fut:expr, $hold:expr) => {{
        tokio::select! {
            biased;
            out = &mut $fut => panic!("finished before reaching the gate: {out:?}"),
            _ = &mut $hold.entered => {}
        }
    }};
}

fn is_account(session: &Option<DesktopSession>, username: &str) -> bool {
    matches!(session, Some(DesktopSession::Account(user)) if user.username == username)
}

/// S-16: a login whose verification is overtaken by a completed logout
/// must not revive a session (design §1.3 order 1).
#[tokio::test]
async fn s16_a_slow_login_does_not_undo_a_completed_logout() {
    let mut state = app_state().await;
    state
        .users
        .create_user("b", SLOT_PASSWORD, "B", Role::Admin)
        .await
        .unwrap();
    let mut hold = hold_verify(&mut state);

    let login = login_body(&state, "b".to_string(), SLOT_PASSWORD.to_string());
    tokio::pin!(login);
    run_until_held!(login, hold);

    let logout = logout_body(&state).await.expect("logout");
    assert_eq!(logout.seq, 1, "a logout of no session still advances seq");
    hold.release.send(()).unwrap();
    let result = login.await.expect("login");

    assert!(!result.success);
    assert!(result.superseded);
    assert_eq!(result.seq, 1);
    assert_eq!(read_slot(&state), (None, 1));
    assert_eq!(audit_action_count(&state, "login").await, 1, "verified");
    assert_eq!(audit_action_count(&state, "logout").await, 0);
}

/// S-16 (wiring): the login must compare against the seq read BEFORE its
/// first `.await` - any seq advance while it is held makes it superseded.
#[tokio::test]
async fn s16_login_reads_seq_before_its_first_await() {
    let mut state = app_state().await;
    state
        .users
        .create_user("b", SLOT_PASSWORD, "B", Role::Admin)
        .await
        .unwrap();
    let mut hold = hold_verify(&mut state);

    let login = login_body(&state, "b".to_string(), SLOT_PASSWORD.to_string());
    tokio::pin!(login);
    run_until_held!(login, hold);

    let (_, seq) = read_slot(&state);
    assert_eq!(cas_session(&state, seq, None), (true, seq + 1));
    hold.release.send(()).unwrap();
    let result = login.await.expect("login");

    assert!(result.superseded);
    assert_eq!(read_slot(&state), (None, seq + 1));
}

/// S-16 (control): the same login with nothing in between installs the
/// session and advances seq; a failed login leaves the slot alone.
#[tokio::test]
async fn s16_an_uncontested_login_installs_and_advances_seq() {
    let state = app_state().await;
    state
        .users
        .create_user("b", SLOT_PASSWORD, "B", Role::Admin)
        .await
        .unwrap();

    let result = login_body(&state, "b".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");

    assert!(result.success);
    assert!(!result.superseded);
    assert_eq!(result.seq, 1);
    let (session, seq) = read_slot(&state);
    assert_eq!(seq, 1);
    assert!(is_account(&session, "b"));

    let failed = login_body(&state, "b".to_string(), "wrong-password".to_string())
        .await
        .expect("login");
    assert!(!failed.success);
    assert!(!failed.superseded);
    assert_eq!(failed.seq, 1, "a failed login does not touch the slot");
}

/// Issue #1351: a desktop login that succeeds records the account's last
/// login (`last_login_at` of the users list), moving no version and no
/// epoch; a wrong password records nothing; and a login whose write fails is
/// still a login.
#[tokio::test]
async fn a_desktop_login_records_the_last_login_and_survives_a_failed_write() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = app_state_in(&dir).await;
    for name in ["b", "c"] {
        state
            .users
            .create_user(name, SLOT_PASSWORD, name, Role::Admin)
            .await
            .unwrap();
    }
    let last_login = |name: &'static str| {
        let users = state.users.clone();
        async move {
            users
                .list_users()
                .await
                .unwrap()
                .into_iter()
                .find(|user| user.username == name)
                .unwrap()
        }
    };
    let before = last_login("b").await;
    assert_eq!(before.last_login_at, None);

    let failed = login_body(&state, "b".to_string(), "wrong-password".to_string())
        .await
        .expect("login");
    assert!(!failed.success);
    assert_eq!(last_login("b").await.last_login_at, None);

    let result = login_body(&state, "b".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");
    assert!(result.success);
    let after = last_login("b").await;
    assert!(after.last_login_at.is_some());
    assert_eq!(after.version, before.version);
    // The session the login installed is the account's (its epoch is the one
    // the login verified), and the other account is untouched.
    require_role(&state, Role::Admin, "users")
        .await
        .expect("the session is live");
    assert_eq!(last_login("c").await.last_login_at, None);
    // The list the screen reads carries it as `lastLoginAt`.
    let listed = serde_json::to_value(users_list_body(&state).await.unwrap()).unwrap();
    let row = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|user| user["username"] == "b")
        .unwrap();
    assert_eq!(
        row["lastLoginAt"],
        serde_json::json!(after.last_login_at.clone().unwrap())
    );

    // A write that fails: the login still succeeds and installs the session.
    logout_body(&state).await.expect("logout");
    // A second handle on the same DB file; the trigger lives in the file.
    let direct = admin_template_core::db::init_db(&dir.path().join("admin-template.sqlite3"))
        .await
        .expect("open the same database");
    sqlx::query(
        "CREATE TRIGGER refuse_last_login BEFORE UPDATE OF last_login_at ON users \
         BEGIN SELECT RAISE(ABORT, 'last_login_at is read-only here'); END",
    )
    .execute(direct.as_sqlite().expect("sqlite"))
    .await
    .expect("create trigger");
    let c_id = last_login("c").await.id;
    state.users.record_login(c_id).await.unwrap_err();
    let result = login_body(&state, "c".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");
    assert!(result.success);
    let (session, _) = read_slot(&state);
    assert!(is_account(&session, "c"));
    assert_eq!(last_login("c").await.last_login_at, None);
}

/// S-17: a logout whose settings read is overtaken by a completed login
/// must not clear that login's session, and records no `logout`.
#[tokio::test]
async fn s17_a_slow_logout_does_not_clear_a_later_login() {
    let mut state = app_state().await;
    state
        .users
        .create_user("b", SLOT_PASSWORD, "B", Role::Admin)
        .await
        .unwrap();
    let mut hold = hold_auth_mode(&mut state);

    let logout = logout_body(&state);
    tokio::pin!(logout);
    run_until_held!(logout, hold);

    let login = login_body(&state, "b".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");
    assert!(login.success);
    hold.release.send(()).unwrap();
    let result = logout.await.expect("logout");

    assert_eq!(
        result.seq, login.seq,
        "the overtaken logout changes nothing"
    );
    let (session, seq) = read_slot(&state);
    assert_eq!(seq, login.seq);
    assert!(is_account(&session, "b"));
    assert_eq!(audit_action_count(&state, "logout").await, 0);
}

/// S-17 (wiring): the logout compares against the seq read before its
/// first `.await` - a re-bind while it is held (even to the same
/// account) keeps the session.
#[tokio::test]
async fn s17_logout_reads_seq_before_its_first_await() {
    let mut state = app_state().await;
    let a = state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Admin)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(a.clone())));
    let mut hold = hold_auth_mode(&mut state);

    let logout = logout_body(&state);
    tokio::pin!(logout);
    run_until_held!(logout, hold);

    let (_, seq) = read_slot(&state);
    let rebound = Some(DesktopSession::Account(a));
    assert_eq!(cas_session(&state, seq, rebound.clone()), (true, seq + 1));
    hold.release.send(()).unwrap();
    let result = logout.await.expect("logout");

    assert_eq!(result.seq, seq + 1);
    assert_eq!(read_slot(&state), (rebound, seq + 1));
}

/// S-17 (control): an uncontested logout clears, advances seq, and is
/// audited.
#[tokio::test]
async fn s17_an_uncontested_logout_clears_and_advances_seq() {
    let state = app_state().await;
    let a = state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Admin)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(a)));

    let result = logout_body(&state).await.expect("logout");

    assert_eq!(result.seq, 2);
    assert_eq!(read_slot(&state), (None, 2));
    assert_eq!(audit_action_count(&state, "logout").await, 1);
}

/// S-54: re-resolving the same session - including after a display-name
/// edit (a refresh of the same binding) - never advances seq.
#[tokio::test]
async fn s54_resolving_the_same_session_does_not_advance_seq() {
    let state = app_state().await;
    let a = state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Admin)
        .await
        .unwrap();
    let login = login_body(&state, "a".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");

    for _ in 0..3 {
        let answer = resolve_body(&state).await.expect("resolve");
        assert!(!answer.stale);
        assert_eq!((answer.checked, answer.current), (login.seq, login.seq));
        assert_eq!(answer.kind, Some("account"));
        assert_eq!(answer.identity.expect("active").name, "A");
    }

    state
        .users
        .update_user(a.id, "A（改名）", Role::Admin)
        .await
        .unwrap();
    let answer = resolve_body(&state).await.expect("resolve");
    assert!(!answer.stale);
    assert_eq!((answer.checked, answer.current), (login.seq, login.seq));
    assert_eq!(answer.identity.expect("still active").name, "A（改名）");
    assert_eq!(read_slot(&state).1, login.seq);
}

/// S-64: a role change advances `auth_epoch` (ADR-0014), so the next
/// resolve reports no session and advances seq (the clear) - unlike the
/// display-name refresh of S-54.
#[tokio::test]
async fn s64_a_role_change_resolves_to_none_and_advances_seq() {
    let state = app_state().await;
    state
        .users
        .create_user("owner", SLOT_PASSWORD, "オーナー", Role::Admin)
        .await
        .unwrap();
    let a = state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Editor)
        .await
        .unwrap();
    let login = login_body(&state, "a".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");
    assert!(resolve_body(&state).await.unwrap().identity.is_some());

    state
        .users
        .update_user(a.id, "A", Role::Viewer)
        .await
        .unwrap();
    let answer = resolve_body(&state).await.expect("resolve");

    assert!(!answer.stale);
    assert!(answer.identity.is_none(), "not the new role's session");
    assert_eq!(answer.kind, None);
    assert_eq!(answer.checked, login.seq);
    assert_eq!(answer.current, login.seq + 1, "this call cleared it");
    assert_eq!(read_slot(&state), (None, login.seq + 1));
}

/// S-77 (Rust half): a settle whose slot was re-bound after its entry
/// read writes nothing and reports `Stale`; `auth_resolve` of no session
/// answers `checked == current`.
#[tokio::test]
async fn s77_a_settle_overtaken_by_a_rebind_writes_nothing() {
    let state = app_state().await;
    let empty = resolve_body(&state).await.expect("resolve");
    assert!(empty.identity.is_none() && !empty.stale);
    assert_eq!((empty.checked, empty.current), (0, 0));

    let a = state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Admin)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(a)));
    let (cached, seq_at_entry) = read_slot(&state);
    let cached = cached.unwrap();
    let fresh = read_session_source(&state, &cached).await.unwrap().fresh;
    // Another command re-binds the slot while the read was "in flight".
    assert!(cas_session(&state, seq_at_entry, None).0);

    assert!(matches!(
        settle_session(&state, &cached, fresh, seq_at_entry),
        Settled::Stale {
            valid_now: None,
            ..
        }
    ));
    assert_eq!(read_slot(&state), (None, seq_at_entry + 1));
}

/// S-47 / S-67: auth-disabled mode's synthetic session resolves as
/// `kind: "local"` with the mode's CURRENT role, and its logout is a
/// no-op that does not advance seq.
#[tokio::test]
async fn s47_s67_the_auth_disabled_session_resolves_local_and_logout_keeps_seq() {
    let state = app_state().await;
    let set_mode = |role: Role| {
        let settings = state.settings.clone();
        async move {
            let config = settings.auth_config().await.unwrap();
            settings
                .set_auth_config(&AuthSettings {
                    disabled: true,
                    disabled_role: role,
                    ..config
                })
                .await
                .unwrap();
        }
    };
    set_mode(Role::Viewer).await;
    state.set_session_for_test(Some(DesktopSession::AuthDisabledLocal(UserIdentity {
        id: LOCAL_SESSION_ID,
        username: "local".to_string(),
        display_name: "ローカルユーザー".to_string(),
        role: Role::Viewer,
        auth_epoch: 0,
        account_uid: None,
    })));
    let (_, seq) = read_slot(&state);

    let answer = resolve_body(&state).await.expect("resolve");
    assert_eq!(answer.kind, Some("local"));
    assert_eq!(answer.identity.expect("active").role, "viewer");
    set_mode(Role::Editor).await;
    let answer = resolve_body(&state).await.expect("resolve");
    assert_eq!(answer.kind, Some("local"));
    assert_eq!(answer.identity.expect("active").role, "editor");
    assert_eq!((answer.checked, answer.current), (seq, seq));

    let logout = logout_body(&state).await.expect("logout");
    assert_eq!(logout.seq, seq, "S-67: the no-op does not advance seq");
    assert!(read_slot(&state).0.is_some());
}

/// S-68: a self-service password change re-binds the session and
/// advances seq; the result carries the new seq.
#[tokio::test]
async fn s68_change_password_rebinds_and_advances_seq() {
    let state = app_state().await;
    state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Admin)
        .await
        .unwrap();
    let login = login_body(&state, "a".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");

    let result = change_own_password(&state, SLOT_PASSWORD, "newpassword1")
        .await
        .expect("change password");

    assert_eq!(result.seq, login.seq + 1);
    let (session, seq) = read_slot(&state);
    assert_eq!(seq, result.seq);
    assert!(matches!(session, Some(DesktopSession::Account(ref u)) if u.auth_epoch == 1));
    let answer = resolve_body(&state).await.expect("resolve");
    assert_eq!((answer.checked, answer.current), (result.seq, result.seq));
    assert!(answer.identity.is_some());
}

/// Poll `$fut` (which must not finish) until `$cond` holds. The session
/// DB runs on its own worker thread, so between polls this sleeps the
/// test thread briefly to let that I/O complete.
macro_rules! drive_until {
    ($fut:expr, $cond:expr) => {{
        let mut reached = false;
        for _ in 0..5_000 {
            if $cond {
                reached = true;
                break;
            }
            tokio::select! {
                biased;
                out = &mut $fut => panic!("finished early: {out:?}"),
                _ = tokio::task::yield_now() => {}
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(reached, "the condition never held");
    }};
}

/// Poll `$fut` for a while and assert it is still pending (waiting on
/// `auth_config_lock`).
macro_rules! assert_stays_pending {
    ($fut:expr) => {{
        for _ in 0..30 {
            tokio::select! {
                biased;
                out = &mut $fut => panic!("expected to wait, but finished: {out:?}"),
                _ = tokio::task::yield_now() => {}
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }};
}

/// Hold the first `auth_config_apply` of `state` right AFTER its settings
/// save (the apply still holds `auth_config_lock`).
fn hold_after_save(state: &mut AppState) -> Hold {
    let (slot, hold) = gate();
    let settings = state.settings.clone();
    state.auth_io.save_auth_config = Arc::new(move |config, permissions| {
        let (slot, settings) = (slot.clone(), settings.clone());
        Box::pin(async move {
            settings
                .set_auth_config_and_disabled_permissions(&config, permissions.as_deref())
                .await?;
            pass_gate(&slot).await;
            Ok(())
        })
    });
    hold
}

/// Auth-mode reads for a logout that races an `apply(true)`: the FIRST
/// read returns what is stored (`disabled = false`) and then stores
/// `disabled = true` - an apply(true) that completed right after it -
/// and the SECOND read (the logout's post-clear re-read, under
/// `auth_config_lock`) is held before reading. Later reads pass.
fn mode_turned_on_after_first_read_and_reread_held(state: &mut AppState) -> Hold {
    let (slot, hold) = gate();
    let settings = state.settings.clone();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    state.auth_io.auth_mode = Arc::new(move || {
        let (slot, settings, calls) = (slot.clone(), settings.clone(), calls.clone());
        Box::pin(async move {
            match calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
                0 => {
                    let config = settings.auth_config().await?;
                    settings
                        .set_auth_config(&AuthSettings {
                            disabled: true,
                            ..config.clone()
                        })
                        .await?;
                    Ok(config)
                }
                1 => {
                    pass_gate(&slot).await;
                    settings.auth_config().await
                }
                _ => settings.auth_config().await,
            }
        })
    });
    hold
}

/// S-67 / PR #264 review P1 (ii), updated by the owner review of #266
/// P1: a logout reads the OLD `disabled = false` and is held;
/// `auth_config_apply` then switches the mode on while A's session is
/// still there - and re-binds it to the synthetic session right away
/// (`seq` + 1). The logout resumes: its compare-and-set no longer holds,
/// so it changes nothing. Disabled mode never ends with no session, nor
/// with A's.
#[tokio::test]
async fn s67_a_logout_that_read_the_old_mode_is_overtaken_by_the_apply_rebind() {
    let mut state = app_state().await;
    state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Admin)
        .await
        .unwrap();
    let login = login_body(&state, "a".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");
    assert!(login.success);
    // Call 1 = the logout's first mode read (held AFTER reading false).
    let mut hold = hold_auth_mode_call(&mut state, 1, true);

    let logout = logout_body(&state);
    tokio::pin!(logout);
    run_until_held!(logout, hold);

    let config = auth_config_apply_body(&state, true, "editor")
        .await
        .expect("apply");
    assert!(config.disabled);
    assert!(
        is_local(&read_slot(&state).0),
        "the apply re-bound A's session"
    );
    hold.release.send(()).unwrap();
    let result = logout.await.expect("logout");

    let (session, seq) = read_slot(&state);
    let Some(DesktopSession::AuthDisabledLocal(local)) = session else {
        panic!("expected the synthetic session: {session:?}")
    };
    assert_eq!(local.role, Role::Editor);
    assert_eq!(local.id, LOCAL_SESSION_ID);
    assert_eq!(
        seq,
        login.seq + 1,
        "the rebind only; the logout wrote nothing"
    );
    assert_eq!(result.seq, seq, "the logout reports the final seq");
    assert_eq!(
        audit_action_count(&state, "logout").await,
        1,
        "A's session end by the rebind (reason auth_disabled), none by the logout"
    );
    assert_eq!(
        audit_action_count(&state, "login").await,
        2,
        "A's login + one synthetic login"
    );
}

/// The audit rows for `action` (any order), as `(actor, detail)`.
async fn audit_rows(state: &AppState, action: &str) -> Vec<(Option<String>, Option<String>)> {
    state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows
        .into_iter()
        .filter(|row| row.action == action)
        .map(|row| (row.actor_username, row.detail))
        .collect()
}

/// S-94 (owner review of #266 P1, design §5.3): an admin signed in with an
/// account turns auth-disabled mode on from the settings screen. The
/// apply re-binds the slot to the synthetic session with the new role in
/// the same step as the save (`seq` + 1), and records the account's
/// session end (`logout`, reason `auth_disabled`) and the synthetic
/// `login`. `auth_resolve` then answers `kind: "local"` with that role -
/// `auth.disabled == true` never goes with an account session.
#[tokio::test]
async fn s94_config_apply_true_rebinds_an_account_session_to_local() {
    let state = app_state().await;
    state
        .users
        .create_user("manager", SLOT_PASSWORD, "Admin", Role::Admin)
        .await
        .unwrap();
    let login = login_body(&state, "manager".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");
    assert!(login.success);
    assert!(is_account(&read_slot(&state).0, "manager"));

    let config = auth_config_apply_body(&state, true, "viewer")
        .await
        .expect("apply");
    assert!(config.disabled);

    let (session, seq) = read_slot(&state);
    let Some(DesktopSession::AuthDisabledLocal(local)) = session else {
        panic!("expected the synthetic session: {session:?}")
    };
    assert_eq!(local.role, Role::Viewer);
    assert_eq!(seq, login.seq + 1, "Account -> Local advances seq once");

    let logouts = audit_rows(&state, "logout").await;
    assert_eq!(logouts.len(), 1);
    assert_eq!(logouts[0].0.as_deref(), Some("manager"));
    let detail: serde_json::Value =
        serde_json::from_str(logouts[0].1.as_deref().expect("detail")).unwrap();
    assert_eq!(detail, serde_json::json!({ "reason": "auth_disabled" }));
    let logins = audit_rows(&state, "login").await;
    assert_eq!(logins.len(), 2, "the admin's login + the synthetic login");
    assert!(
        logins
            .iter()
            .any(|(actor, detail)| actor.as_deref() == Some("admin")
                && detail
                    .as_deref()
                    .is_some_and(|d| d.contains("auth_disabled"))),
        "{logins:?}"
    );
    assert_eq!(audit_action_count(&state, "settings_change").await, 1);

    let answer = resolve_body(&state).await.expect("resolve");
    assert_eq!(answer.kind, Some("local"));
    assert_eq!(answer.identity.expect("active").role, "viewer");
    assert_eq!((answer.checked, answer.current), (seq, seq));
}

/// S-94/S-96: applying `disabled = true` again while the synthetic
/// session is already there: with the same role nothing is written and
/// `seq` does not move; with another role the role is written and `seq`
/// advances (an authorization-context change, re-review of #266 P1). No
/// session audit either way (the apply's `settings_change` records it).
#[tokio::test]
async fn s96_config_apply_true_again_keeps_seq_for_the_same_role_and_advances_it_for_another() {
    let state = app_state().await;
    start_in_no_login_mode(&state, Role::Admin).await;
    let (session, seq) = read_slot(&state);
    assert!(is_local(&session));
    let logins = audit_action_count(&state, "login").await;

    auth_config_apply_body(&state, true, "admin")
        .await
        .expect("same apply");
    assert_eq!(
        read_slot(&state),
        (session, seq),
        "same role: nothing written"
    );

    auth_config_apply_body(&state, true, "editor")
        .await
        .expect("role change");
    let (session, seq_after) = read_slot(&state);
    assert_eq!(seq_after, seq + 1, "another role: seq advances");
    let Some(DesktopSession::AuthDisabledLocal(local)) = session else {
        panic!("{session:?}")
    };
    assert_eq!(local.role, Role::Editor);
    assert_eq!(audit_action_count(&state, "login").await, logins);
    assert_eq!(audit_action_count(&state, "logout").await, 0);
    // The two applies above (the mode itself came with the first launch).
    assert_eq!(audit_action_count(&state, "settings_change").await, 2);
}

/// S-96 (re-review of #266 P1): an `auth_resolve` of Local(admin) reads
/// the slot and the store (role admin) and is held; the role is changed
/// to viewer meanwhile; the held resolve then settles. The role change
/// advanced `seq`, so the settle is `Stale` and writes nothing - it does
/// not put admin back over viewer - and the next resolve answers viewer.
/// The steps are `resolve_body`'s own, run one by one (as in S-77).
#[tokio::test]
async fn s96_a_resolve_that_read_the_old_local_role_does_not_write_it_back() {
    let state = app_state().await;
    start_in_no_login_mode(&state, Role::Admin).await;

    // The old resolve: slot and store read (admin), then held.
    let (cached, seq_at_entry) = read_slot(&state);
    let cached = cached.expect("Local(admin)");
    let fresh = read_session_source(&state, &cached).await.unwrap().fresh;
    assert!(matches!(
        &fresh,
        Some(DesktopSession::AuthDisabledLocal(local)) if local.role == Role::Admin
    ));

    auth_config_apply_body(&state, true, "viewer")
        .await
        .expect("role change");
    assert_eq!(read_slot(&state).1, seq_at_entry + 1);

    assert!(matches!(
        settle_session(&state, &cached, fresh, seq_at_entry),
        Settled::Stale { .. }
    ));
    let Some(DesktopSession::AuthDisabledLocal(local)) = read_slot(&state).0 else {
        panic!("expected Local")
    };
    assert_eq!(local.role, Role::Viewer, "admin was not written back");

    let answer = resolve_body(&state).await.expect("resolve");
    assert!(!answer.stale);
    assert_eq!(answer.kind, Some("local"));
    assert_eq!(answer.identity.expect("active").role, "viewer");
}

#[tokio::test]
async fn login_notice_tauri_admin_write_and_viewer_denial() {
    let state = app_state().await;
    state
        .users
        .create_user("manager", SLOT_PASSWORD, "Admin", Role::Admin)
        .await
        .unwrap();
    state
        .users
        .create_user("viewer", SLOT_PASSWORD, "Viewer", Role::Viewer)
        .await
        .unwrap();
    let viewer = state
        .users
        .get_by_username("viewer")
        .await
        .unwrap()
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(viewer)));
    assert!(matches!(
        login_notice_set_body(&state, "denied").await,
        Err(BantoError::Forbidden)
    ));
    assert_eq!(state.settings.login_notice().await.unwrap(), "");

    let admin = state
        .users
        .get_by_username("manager")
        .await
        .unwrap()
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(admin.clone())));
    assert_eq!(
        login_notice_set_body(&state, "  Service tonight  ")
            .await
            .unwrap(),
        "Service tonight"
    );
    assert_eq!(
        state.settings.login_notice().await.unwrap(),
        "Service tonight"
    );
    let rows = state.audit.list(ListParams::default()).await.unwrap().rows;
    let success = rows
        .iter()
        .find(|row| {
            row.resource == "settings" && row.action == "settings_change" && row.result == "ok"
        })
        .unwrap();
    let detail: serde_json::Value =
        serde_json::from_str(success.detail.as_deref().unwrap()).unwrap();
    assert_eq!(detail, serde_json::json!({ "key": "login.notice" }));
    assert!(rows
        .iter()
        .any(|row| row.resource == "settings" && row.result == "denied"));
}

/// S-103 (freshness audit of #266, P2-2): the generic `settings_set`
/// refuses the `auth.` keys (only `auth_config_apply` / `autologin_*`
/// write them, with the session re-bind); other keys still work.
#[tokio::test]
async fn s103_settings_set_refuses_auth_keys() {
    let state = app_state().await;
    state
        .users
        .create_user("manager", SLOT_PASSWORD, "Admin", Role::Admin)
        .await
        .unwrap();
    let admin = state
        .users
        .get_by_username("manager")
        .await
        .unwrap()
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(admin.clone())));
    let admin = Caller::of(&state, &DesktopSession::Account(admin));
    let before = read_slot(&state);
    for key in [
        "auth.disabled",
        "auth.disabled_role",
        "auth.autologin.enabled",
    ] {
        let result = settings_set_body(&state, &admin, key.to_string(), "true".to_string()).await;
        assert!(
            matches!(result, Err(BantoError::BadRequest(_))),
            "{key}: {result:?}"
        );
    }
    assert!(!state.settings.auth_config().await.unwrap().disabled);
    assert_eq!(read_slot(&state), before);
    settings_set_body(
        &state,
        &admin,
        "audit.retention_days".to_string(),
        "30".to_string(),
    )
    .await
    .expect("a non-auth key");
}

/// Replace `auth_config_apply`'s save with one that stores only
/// `auth.disabled` and then fails (a save interrupted part-way).
fn save_fails_after_the_mode(state: &mut AppState) {
    let settings = state.settings.clone();
    state.auth_io.save_auth_config = Arc::new(move |config, _permissions| {
        let settings = settings.clone();
        Box::pin(async move {
            settings
                .set(
                    "auth.disabled",
                    if config.disabled { "true" } else { "false" },
                )
                .await?;
            Err(BantoError::Storage("disk full (test)".to_string()))
        })
    });
}

/// S-104 (freshness audit of #266, P2-3): a save that stored the mode and
/// then failed still leaves the session following what is stored -
/// apply(true) over an account session re-binds it to Local; apply(false)
/// over Local ends it - and the error is reported.
#[tokio::test]
async fn s104_a_save_failing_part_way_still_rebinds_the_session_to_what_is_stored() {
    let mut state = app_state().await;
    state
        .users
        .create_user("manager", SLOT_PASSWORD, "Admin", Role::Admin)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(
        state
            .users
            .get_by_username("manager")
            .await
            .unwrap()
            .unwrap(),
    )));
    save_fails_after_the_mode(&mut state);
    let (_, seq) = read_slot(&state);

    let result = auth_config_apply_body(&state, true, "admin").await;
    assert!(matches!(result, Err(BantoError::Storage(_))), "{result:?}");
    assert!(state.settings.auth_config().await.unwrap().disabled);
    let (session, seq_on) = read_slot(&state);
    assert!(is_local(&session), "follows disabled = true: {session:?}");
    assert_eq!(seq_on, seq + 1);

    let result = auth_config_apply_body(&state, false, "admin").await;
    assert!(result.is_err());
    assert!(!state.settings.auth_config().await.unwrap().disabled);
    assert_eq!(
        read_slot(&state),
        (None, seq_on + 1),
        "follows disabled = false"
    );
}

/// S-102 (freshness audit of #266, P3-2): a check that read Local(admin)
/// and is overtaken by apply(true, viewer) reports, for the ordinary
/// commands, the slot's CURRENT session (viewer) - not its older read.
#[tokio::test]
async fn s102_a_stale_settle_reports_the_slot_value_not_the_older_read() {
    let state = app_state().await;
    start_in_no_login_mode(&state, Role::Admin).await;
    let (cached, seq_at_entry) = read_slot(&state);
    let cached = cached.expect("Local(admin)");
    let fresh = read_session_source(&state, &cached).await.unwrap().fresh;

    auth_config_apply_body(&state, true, "viewer")
        .await
        .expect("role change");

    let Settled::Stale {
        valid_now: Some(DesktopSession::AuthDisabledLocal(local)),
        seq_now,
    } = settle_session(&state, &cached, fresh, seq_at_entry)
    else {
        panic!("expected Stale with the current Local session")
    };
    assert_eq!(local.role, Role::Viewer);
    // The session and the `seq` are one snapshot of the slot (Codex review of
    // PR #862): the `seq` of the write that put THIS session there.
    assert_eq!(seq_now, read_slot(&state).1);
    assert!(seq_now > seq_at_entry);
}

/// Hardening (freshness audit of #266, P2-2): `false -> true` advances
/// `seq` even if the slot somehow already holds Local with that role.
#[tokio::test]
async fn s98_turning_the_mode_on_always_advances_seq() {
    let state = app_state().await;
    state.set_session_for_test(Some(DesktopSession::AuthDisabledLocal(local_identity(
        Role::Admin,
    ))));
    let (_, seq) = read_slot(&state);
    // The step an apply runs right after its save (the command itself needs
    // an administrator's session in login-required mode, which this slot is
    // not).
    let previous = state.settings.auth_config().await.unwrap();
    assert!(!previous.disabled);
    let saved = AuthSettings {
        disabled: true,
        ..previous.clone()
    };
    state.settings.set_auth_config(&saved).await.expect("save");
    apply_mode_to_session(&state, &previous, &saved, false);
    assert_eq!(read_slot(&state).1, seq + 1);
}

/// S-98 (re-review of #266 P1): between `auth_config_apply`'s save and
/// its rebind, another `auth_resolve` (B) reads the new role from the
/// store and refreshes the slot to it - without advancing `seq` (a
/// settle's refresh never does, I-23). The rebind then finds the new role
/// already there, but the role DID change in this apply (decided from
/// the settings before the save), so it still advances `seq`. An even
/// older resolve (A) that had read the old role therefore settles
/// `Stale` and does not write admin back.
#[tokio::test]
async fn s98_a_role_change_advances_seq_even_if_a_settle_refreshed_the_slot_first() {
    let mut state = app_state().await;
    // Local(admin): the mode on with role admin, and its synthetic session.
    let config = state.settings.auth_config().await.unwrap();
    state
        .settings
        .set_auth_config(&AuthSettings {
            disabled: true,
            disabled_role: Role::Admin,
            ..config
        })
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::AuthDisabledLocal(local_identity(
        Role::Admin,
    ))));
    let mut hold = hold_after_save(&mut state);

    // Resolve A: slot and store read (admin), then held.
    let (cached_a, seq_n) = read_slot(&state);
    let cached_a = cached_a.expect("Local(admin)");
    let fresh_a = read_session_source(&state, &cached_a).await.unwrap().fresh;

    // apply(true, viewer): held after its save, before its rebind.
    let apply = auth_config_apply_body(&state, true, "viewer");
    tokio::pin!(apply);
    run_until_held!(apply, hold);

    // Resolve B runs whole: it reads viewer from the store and refreshes.
    let b = resolve_body(&state).await.expect("resolve B");
    assert_eq!(b.identity.expect("active").role, "viewer");
    assert_eq!((b.checked, b.current), (seq_n, seq_n), "a refresh: no seq");
    assert_eq!(read_slot(&state).1, seq_n);

    hold.release.send(()).unwrap();
    apply.await.expect("apply");
    assert_eq!(
        read_slot(&state).1,
        seq_n + 1,
        "the role change advanced seq anyway"
    );

    assert!(matches!(
        settle_session(&state, &cached_a, fresh_a, seq_n),
        Settled::Stale { .. }
    ));
    let Some(DesktopSession::AuthDisabledLocal(local)) = read_slot(&state).0 else {
        panic!("expected Local")
    };
    assert_eq!(local.role, Role::Viewer, "admin was not written back");
}

/// S-99 (re-review of #266 P1): an `auth_resolve` that read Local(admin)
/// and `disabled = true` is held; `auth_config_apply(false)` then ends the
/// synthetic session in the same step as its save (`None`, `seq` + 1) and
/// records its end (`logout`, reason `auth_enabled`). The held resolve
/// settles `Stale` (it does not confirm `local` under `disabled = false`),
/// and the next resolve answers `none`.
#[tokio::test]
async fn s99_config_apply_false_ends_local_at_once_and_an_old_resolve_is_stale() {
    let state = app_state().await;
    start_in_no_login_mode(&state, Role::Admin).await;
    // Requiring login needs an administrator account (ADR-0034 §6).
    state
        .users
        .create_user("manager", SLOT_PASSWORD, "Admin", Role::Admin)
        .await
        .unwrap();
    let (cached, seq_n) = read_slot(&state);
    let cached = cached.expect("Local(admin)");
    let fresh = read_session_source(&state, &cached).await.unwrap().fresh;
    assert!(fresh.is_some(), "read while the mode was on");

    auth_config_apply_body(&state, false, "admin")
        .await
        .expect("disable");
    assert_eq!(read_slot(&state), (None, seq_n + 1));
    let logouts = audit_rows(&state, "logout").await;
    assert_eq!(logouts.len(), 1);
    assert_eq!(logouts[0].0.as_deref(), Some("admin"));
    let detail: serde_json::Value =
        serde_json::from_str(logouts[0].1.as_deref().expect("detail")).unwrap();
    assert_eq!(detail, serde_json::json!({ "reason": "auth_enabled" }));

    assert!(matches!(
        settle_session(&state, &cached, fresh, seq_n),
        Settled::Stale { .. }
    ));
    assert_eq!(read_slot(&state), (None, seq_n + 1));
    let answer = resolve_body(&state).await.expect("resolve");
    assert!(answer.identity.is_none());
    assert!(!answer.stale);
    assert_eq!((answer.checked, answer.current), (seq_n + 1, seq_n + 1));
}

/// S-99: re-saving `disabled = false` (the mode already off) touches
/// nothing: `seq` unchanged, no session audit.
#[tokio::test]
async fn s99_config_apply_false_again_is_a_no_op_for_the_session() {
    let state = app_state().await;
    state
        .users
        .create_user("manager", SLOT_PASSWORD, "Admin", Role::Admin)
        .await
        .unwrap();
    let login = login_body(&state, "manager".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");
    assert!(login.success);
    let before = read_slot(&state);

    auth_config_apply_body(&state, false, "admin")
        .await
        .expect("re-save false");
    assert_eq!(read_slot(&state), before);
    assert!(is_account(&before.0, "manager"));
    assert_eq!(audit_action_count(&state, "logout").await, 0);
}

/// S-94/S-95: a login starts (reads `seq = N`) and is held in its
/// password check; the mode is switched on meanwhile (the admin's account
/// session re-bound to Local, `seq = N + 1`); the login then completes.
/// Its install checks the mode under `auth_config_lock` and refuses - no
/// account session in auth-disabled mode (and its compare-and-set would
/// not hold either). The synthetic session stays; `seq` does not move.
#[tokio::test]
async fn s95_a_login_whose_check_was_overtaken_by_apply_true_is_refused() {
    let mut state = app_state().await;
    state
        .users
        .create_user("manager", SLOT_PASSWORD, "Admin", Role::Admin)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(
        state
            .users
            .get_by_username("manager")
            .await
            .unwrap()
            .unwrap(),
    )));
    let (_, seq_before) = read_slot(&state);
    let mut hold = hold_verify(&mut state);

    let login = login_body(&state, "manager".to_string(), SLOT_PASSWORD.to_string());
    tokio::pin!(login);
    run_until_held!(login, hold);

    auth_config_apply_body(&state, true, "viewer")
        .await
        .expect("apply");
    assert_eq!(read_slot(&state).1, seq_before + 1);
    hold.release.send(()).unwrap();
    let result = login.await.expect("login");

    assert!(!result.success);
    assert!(!result.superseded, "refused by the mode, not a lost race");
    assert_eq!(result.error.as_deref(), Some(AUTH_DISABLED_LOGIN_MESSAGE));
    let (session, seq) = read_slot(&state);
    assert!(
        is_local(&session),
        "Local is not turned back into the account: {session:?}"
    );
    assert_eq!(seq, seq_before + 1);
    assert_eq!(result.seq, seq);
}

/// S-95: `auth_login` while auth-disabled mode is on is refused before the
/// password check: the slot stays Local, `seq` does not move, and nothing
/// is recorded (no credential was checked).
#[tokio::test]
async fn s95_login_in_auth_disabled_mode_is_refused_before_the_check() {
    let state = app_state().await;
    state
        .users
        .create_user("manager", SLOT_PASSWORD, "Admin", Role::Admin)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(
        state
            .users
            .get_by_username("manager")
            .await
            .unwrap()
            .unwrap(),
    )));
    auth_config_apply_body(&state, true, "editor")
        .await
        .expect("apply");
    let before = read_slot(&state);
    let logins = audit_action_count(&state, "login").await;

    let result = login_body(&state, "manager".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");

    assert!(!result.success);
    assert!(!result.superseded);
    assert_eq!(result.error.as_deref(), Some(AUTH_DISABLED_LOGIN_MESSAGE));
    assert_eq!(result.seq, before.1);
    assert_eq!(read_slot(&state), before);
    assert!(is_local(&before.0));
    assert_eq!(audit_action_count(&state, "login").await, logins);
    assert_eq!(audit_action_count(&state, "login_failed").await, 0);
}

/// PR #264 review P1 / re-review P2: a logout whose first read saw
/// `disabled = false` (and after which the mode was switched on) clears
/// A and re-reads the mode under `auth_config_lock`; an
/// `auth_config_apply(true)` started meanwhile waits for that lock. The
/// logout installs the synthetic session, and the apply - seeing it -
/// does not install again: one `seq` step, one synthetic `login`.
#[tokio::test]
async fn s67_config_apply_and_logout_install_local_only_once() {
    let mut state = app_state().await;
    state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Admin)
        .await
        .unwrap();
    let login = login_body(&state, "a".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");
    let mut hold = mode_turned_on_after_first_read_and_reread_held(&mut state);

    let logout = logout_body(&state);
    tokio::pin!(logout);
    run_until_held!(logout, hold);
    assert_eq!(read_slot(&state), (None, login.seq + 1), "A is cleared");

    let apply = auth_config_apply_body(&state, true, "admin");
    tokio::pin!(apply);
    assert_stays_pending!(apply);
    hold.release.send(()).unwrap();
    let result = logout.await.expect("logout");
    assert!(is_local(&read_slot(&state).0), "the logout installed");
    assert_eq!(result.seq, login.seq + 2);
    apply.await.expect("apply");

    let (session, seq) = read_slot(&state);
    assert!(is_local(&session), "{session:?}");
    assert_eq!(seq, login.seq + 2, "installed once");
    assert_eq!(
        audit_action_count(&state, "login").await,
        2,
        "A's login + one synthetic login"
    );
}

/// PR #264 re-review P2 (a): `apply(true)` has saved and is still inside
/// its decision (held after the save, `auth_config_lock` held) when an
/// `apply(false)` starts. The second apply waits for the first to finish
/// - it cannot save `false` between the first one's save and its install
/// - so the install is based on the value still stored, and the final
/// `disabled = false` is saved after it. Since S-99 that `apply(false)`
/// ends the local session itself, in the same step as its save.
#[tokio::test]
async fn config_apply_true_then_false_are_serialized_by_the_auth_config_lock() {
    let mut state = app_state().await;
    // The administrator whose session applies (and whose account lets login
    // be required again, ADR-0034 §6). Its session is slot write 1.
    let manager = state
        .users
        .create_user("manager", SLOT_PASSWORD, "Admin", Role::Admin)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(manager)));
    let mut hold = hold_after_save(&mut state);

    let apply_on = auth_config_apply_body(&state, true, "admin");
    tokio::pin!(apply_on);
    run_until_held!(apply_on, hold);

    let apply_off = auth_config_apply_body(&state, false, "admin");
    tokio::pin!(apply_off);
    assert_stays_pending!(apply_off);
    assert!(
        state.settings.auth_config().await.unwrap().disabled,
        "apply(false) is waiting: it has not saved"
    );
    assert!(is_account(&read_slot(&state).0, "manager"));
    assert_eq!(read_slot(&state).1, 1);

    hold.release.send(()).unwrap();
    apply_on.await.expect("apply(true)");
    assert!(
        is_local(&read_slot(&state).0),
        "installed under disabled = true"
    );
    let config = apply_off.await.expect("apply(false)");

    assert!(!config.disabled);
    assert!(!state.settings.auth_config().await.unwrap().disabled);
    assert_eq!(read_slot(&state), (None, 3), "apply(false) ended it (S-99)");
    let answer = resolve_body(&state).await.expect("resolve");
    assert!(answer.identity.is_none());
    assert_eq!((answer.checked, answer.current), (3, 3));
    assert!(current_session(&state).await.unwrap().is_none());
}

/// #294 review: `server_apply`'s save waits for `auth_config_lock`, and
/// re-validates against the auth settings stored by then, so an
/// auth-disabled save that won the lock makes a LAN-on / viewer_public-off
/// save fail instead of producing the forbidden combination.
#[tokio::test]
async fn server_config_save_is_serialized_with_auth_config_and_revalidated() {
    let state = app_state().await;
    let config = ServerSettings {
        enabled: true,
        bind: "127.0.0.1".to_string(),
        port: 9123,
        viewer_public: false,
    };
    let before = state.settings.server_config().await.unwrap();

    let guard = state.auth_config_lock.lock().await;
    let save = save_server_config_locked(&state, &config);
    tokio::pin!(save);
    assert_stays_pending!(save);
    assert_eq!(
        state.settings.server_config().await.unwrap(),
        before,
        "the save waits for auth_config_lock"
    );
    state
        .settings
        .set_auth_config(&AuthSettings {
            disabled: true,
            ..AuthSettings::default()
        })
        .await
        .unwrap();
    drop(guard);
    assert!(save.await.is_err(), "re-validated after the lock");
    assert_eq!(state.settings.server_config().await.unwrap(), before);
}

/// PR #264 re-review P2 (b): a logout's post-clear re-read sees
/// `disabled = true` and is held (under `auth_config_lock`); an
/// `apply(false)` started then waits for the logout's install to finish
/// before it saves. Final: `disabled = false`, and the local session the
/// logout installed under `true` is ended by that `apply(false)` (S-99).
#[tokio::test]
async fn s67_a_logout_reread_and_a_later_apply_false_are_serialized() {
    let mut state = app_state().await;
    state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Admin)
        .await
        .unwrap();
    let login = login_body(&state, "a".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");
    let mut hold = mode_turned_on_after_first_read_and_reread_held(&mut state);

    let logout = logout_body(&state);
    tokio::pin!(logout);
    run_until_held!(logout, hold);

    let apply_off = auth_config_apply_body(&state, false, "admin");
    tokio::pin!(apply_off);
    assert_stays_pending!(apply_off);
    assert!(
        state.settings.auth_config().await.unwrap().disabled,
        "apply(false) is waiting: it has not saved"
    );
    hold.release.send(()).unwrap();
    let result = logout.await.expect("logout");
    assert!(
        is_local(&read_slot(&state).0),
        "installed under disabled = true"
    );
    assert_eq!(result.seq, login.seq + 2);
    apply_off.await.expect("apply(false)");

    assert!(!state.settings.auth_config().await.unwrap().disabled);
    assert_eq!(
        read_slot(&state),
        (None, login.seq + 3),
        "apply(false) ended it (S-99)"
    );
    let answer = resolve_body(&state).await.expect("resolve");
    assert!(answer.identity.is_none());
    assert_eq!(answer.current, answer.checked);
}

/// PR #264 review P1: a logout whose re-read of the mode fails still
/// succeeds (the clear has happened) and installs nothing.
#[tokio::test]
async fn s67_a_logout_whose_mode_reread_fails_still_succeeds() {
    let mut state = app_state().await;
    let a = state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Admin)
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::Account(a)));
    let settings = state.settings.clone();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    state.auth_io.auth_mode = Arc::new(move || {
        let (settings, calls) = (settings.clone(), calls.clone());
        Box::pin(async move {
            if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                settings.auth_config().await
            } else {
                Err(BantoError::Storage("injected".to_string()))
            }
        })
    });

    let result = logout_body(&state).await.expect("logout still succeeds");

    assert_eq!(result.seq, 2);
    assert_eq!(read_slot(&state), (None, 2));
    assert_eq!(audit_action_count(&state, "logout").await, 1);
}

/// Supplementary (design §8.3, not order-fixing): login and logout
/// started together, both having read seq before either proceeds past
/// its injected `.await`, end in exactly one of the two consistent
/// states.
#[tokio::test]
async fn concurrent_login_and_logout_end_in_one_of_two_consistent_states() {
    for _ in 0..3 {
        let mut state = app_state().await;
        state
            .users
            .create_user("b", SLOT_PASSWORD, "B", Role::Admin)
            .await
            .unwrap();
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let (verify_barrier, users) = (barrier.clone(), state.users.clone());
        state.auth_io.verify = Arc::new(move |username, password| {
            let (barrier, users) = (verify_barrier.clone(), users.clone());
            Box::pin(async move {
                barrier.wait().await;
                users.verify_login(&username, &password).await
            })
        });
        let (mode_barrier, settings) = (barrier.clone(), state.settings.clone());
        // Only the logout's FIRST mode read meets the login at the
        // barrier - a logout that cleared re-reads the mode (PR #264
        // review P1), and that second read has no partner.
        let first_read = Arc::new(std::sync::atomic::AtomicBool::new(true));
        state.auth_io.auth_mode = Arc::new(move || {
            let (barrier, settings, first_read) =
                (mode_barrier.clone(), settings.clone(), first_read.clone());
            Box::pin(async move {
                if first_read.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    barrier.wait().await;
                }
                settings.auth_config().await
            })
        });

        let (login, logout) = tokio::join!(
            login_body(&state, "b".to_string(), SLOT_PASSWORD.to_string()),
            logout_body(&state)
        );
        let (login, logout) = (login.unwrap(), logout.unwrap());
        match read_slot(&state).0 {
            None => assert!(login.superseded, "logged out, so the login was superseded"),
            Some(_) => {
                assert!(login.success);
                assert_eq!(logout.seq, login.seq, "the logout was a no-op");
            }
        }
    }
}

/// S-55 (Rust half): a password change from a session that was revoked
/// meanwhile clears the slot (advancing `seq`) and THEN fails with
/// `Unauthorized` - the one error kind returned after a slot write, which
/// the TS provider therefore treats as "the revision may have changed".
#[tokio::test]
async fn s55_change_password_on_a_revoked_session_advances_seq_then_fails_unauthorized() {
    let state = app_state().await;
    state
        .users
        .create_user("owner", SLOT_PASSWORD, "オーナー", Role::Admin)
        .await
        .unwrap();
    let a = state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Editor)
        .await
        .unwrap();
    let login = login_body(&state, "a".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");
    state
        .users
        .update_user(a.id, "A", Role::Viewer)
        .await
        .unwrap();

    let result = change_own_password(&state, SLOT_PASSWORD, "newpassword1").await;

    assert!(
        matches!(result, Err(BantoError::Unauthorized)),
        "{result:?}"
    );
    assert_eq!(read_slot(&state), (None, login.seq + 1));
}

/// S-55 (Rust half): a wrong current password is a `Validation` error
/// returned without touching the slot.
#[tokio::test]
async fn s55_change_password_with_a_wrong_current_password_leaves_seq() {
    let state = app_state().await;
    state
        .users
        .create_user("a", SLOT_PASSWORD, "A", Role::Admin)
        .await
        .unwrap();
    let login = login_body(&state, "a".to_string(), SLOT_PASSWORD.to_string())
        .await
        .expect("login");

    let result = change_own_password(&state, "wrong-password", "newpassword1").await;

    assert!(
        matches!(result, Err(BantoError::Validation { .. })),
        "{result:?}"
    );
    assert_eq!(read_slot(&state).1, login.seq);
    assert!(read_slot(&state).0.is_some());
}

// ----- `server_apply_body` (#287 / #288 / #294 review) -----
//
// Everything runs on loopback with ports picked by `free_port` and released
// before use; ordering is made deterministic by port occupation and by
// holding `auth_config_lock`, never by sleeping.

/// A currently free loopback port (released again), in 25000-29999 and
/// never the same one twice in this process. Ports the OS picks
/// (`127.0.0.1:0`) can be handed out again to a test running in parallel
/// once released, so a test asserting "this port is free / answers" could
/// see another test's listener (Issue #459 review of the server tests).
/// [`occupy_port_outside_ephemeral_range`] stays below 25000.
fn free_port() -> u16 {
    static NEXT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
    let start = (std::process::id() % 1_000) as u16 * 5;
    for _ in 0..5_000 {
        let offset = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let port = 25_000 + (start + offset) % 5_000;
        if port_is_free(port) {
            return port;
        }
    }
    panic!("no free port in 25000-29999");
}

/// Whether something answers HTTP on `127.0.0.1:port` (any status).
async fn answers_http(port: u16) -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let Ok(mut stream) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await else {
        return false;
    };
    let request = format!(
        "GET /api/auth/check HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Connection: close\r\nX-Banto-Client: banto\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).await.is_err() {
        return false;
    }
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response).await;
    String::from_utf8_lossy(&response).starts_with("HTTP/1.1 ")
}

/// Whether `port` can be bound again, i.e. no listener holds it.
fn port_is_free(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// A state whose desktop session is the first (admin) account.
async fn admin_app_state() -> AppState {
    let state = app_state().await;
    let admin = state
        .users
        .create_user("manager", "password123", "管理者", Role::Admin)
        .await
        .expect("create admin");
    state.set_session_for_test(Some(DesktopSession::Account(admin)));
    state
}

/// Stop the server `server_apply_body` left running (if any).
async fn stop_running_server(state: &AppState) {
    let live = state.server.lock().await.live.take();
    if let Some(live) = live {
        live.server.stop().await;
    }
}

async fn apply(
    state: &AppState,
    enabled: bool,
    port: u16,
    viewer_public: bool,
) -> Result<ServerStatusResult, BantoError> {
    server_apply_body(state, enabled, "127.0.0.1".to_string(), port, viewer_public).await
}

async fn settings_change_entries(state: &AppState) -> Vec<(String, serde_json::Value)> {
    state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows
        .into_iter()
        .filter(|r| r.action == "settings_change" && r.resource == "settings")
        .map(|r| {
            let detail = r
                .detail
                .map(|d| serde_json::from_str(&d).expect("detail json"))
                .unwrap_or(serde_json::Value::Null);
            (r.result, detail)
        })
        .collect()
}

/// Normal apply: the server runs on the new port, the settings are
/// saved and the success is audited.
#[tokio::test]
async fn server_apply_starts_saves_and_audits() {
    let state = admin_app_state().await;
    let port = free_port();

    let status = apply(&state, true, port, false).await.expect("apply");

    assert!(status.running);
    assert_eq!(status.port, port);
    let saved = state.settings.server_config().await.unwrap();
    assert_eq!(
        (saved.enabled, saved.bind.as_str(), saved.port),
        (true, "127.0.0.1", port)
    );
    assert!(state.server.lock().await.live.is_some());
    assert!(answers_http(port).await);
    let entries = settings_change_entries(&state).await;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].0, "ok");
    assert_eq!(entries[0].1["port"], port);

    stop_running_server(&state).await;
}

/// #287: the new port is taken by someone else. The apply fails, the
/// saved settings stay on the old port, the old server is back and still
/// answers, and the failure is audited as `saved: false` /
/// `restoredPrevious: true`.
#[tokio::test]
async fn server_apply_port_in_use_restores_the_previous_server() {
    let state = admin_app_state().await;
    let port_a = free_port();
    apply(&state, true, port_a, false).await.expect("apply A");
    let occupied = std::net::TcpListener::bind("127.0.0.1:0").expect("occupy");
    let port_b = occupied.local_addr().unwrap().port();

    let result = apply(&state, true, port_b, false).await;

    assert!(result.is_err(), "{result:?}");
    assert_eq!(state.settings.server_config().await.unwrap().port, port_a);
    assert!(state.server.lock().await.live.is_some());
    assert!(answers_http(port_a).await, "old server must be restored");
    let entries = settings_change_entries(&state).await;
    let failed: Vec<_> = entries.iter().filter(|(r, _)| r == "failed").collect();
    assert_eq!(failed.len(), 1, "{entries:?}");
    assert_eq!(failed[0].1["saved"], false);
    assert_eq!(failed[0].1["restoredPrevious"], true);
    assert_eq!(failed[0].1["port"], port_b);

    drop(occupied);
    stop_running_server(&state).await;
}

// ----- `bind_saved_server_at_launch` (launch-time port fallback) -----

/// Occupy a loopback port in 20000-24899 whose next port is free. The
/// fallback binds the ports right behind the occupied one; doing that
/// next to an OS-picked port would take the port the OS hands out next
/// (Windows allocates them sequentially) and break a test running in
/// parallel. Both OS ephemeral ranges (Windows 49152+, Linux 32768+) are
/// well above this range, and it stays below `free_port()`'s 25000+ (with
/// room for the `PORT_FALLBACK_SPAN` ports behind it).
fn occupy_port_outside_ephemeral_range() -> std::net::TcpListener {
    let start = 20_000 + (std::process::id() % 900) as u16 * 5;
    for base in (start..24_900).step_by(7).chain((20_000..start).step_by(7)) {
        if let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", base)) {
            if port_is_free(base + 1) {
                return listener;
            }
        }
    }
    panic!("no free port pair in 20000-24899");
}

async fn save_enabled_server_config(state: &AppState, port: u16) -> ServerSettings {
    let saved = ServerSettings {
        enabled: true,
        bind: "127.0.0.1".to_string(),
        port,
        viewer_public: false,
    };
    state
        .settings
        .set_server_config(&saved)
        .await
        .expect("save server config");
    saved
}

/// The saved port is in use at launch: the server binds a port right
/// behind it, `server.port` is updated to that port, the change is audited
/// as a system `settings_change` (no actor), and the notice carries both
/// ports. A later `server_apply` clears the notice.
#[tokio::test]
async fn launch_with_saved_port_in_use_falls_back_saves_audits_and_reports() {
    let state = admin_app_state().await;
    let occupied = occupy_port_outside_ephemeral_range();
    let port = occupied.local_addr().unwrap().port();
    let saved = save_enabled_server_config(&state, port).await;

    let (bound, notice) = bind_saved_server_at_launch(&state.settings, &state.audit, &saved).await;

    let bound = bound.expect("a neighbouring port is bound");
    let chosen = bound.local_addr().port();
    assert_ne!(chosen, port);
    assert!(
        (port + 1..=port.saturating_add(banto_server::PORT_FALLBACK_SPAN)).contains(&chosen),
        "{chosen} must be right behind {port}"
    );
    assert_eq!(bound.local_addr().ip().to_string(), "127.0.0.1");
    assert_eq!(
        notice,
        Some(ServerPortNotice::Fallback {
            requested_port: port,
            port: chosen,
            saved: true,
        })
    );
    let stored = state.settings.server_config().await.unwrap();
    assert_eq!((stored.port, stored.bind.as_str()), (chosen, "127.0.0.1"));
    let rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    let entry = rows
        .iter()
        .find(|r| r.action == "settings_change")
        .expect("system settings_change entry");
    assert_eq!(entry.result, "ok");
    assert_eq!(entry.actor_username, None);
    let detail: serde_json::Value =
        serde_json::from_str(entry.detail.as_deref().expect("detail")).unwrap();
    assert_eq!(detail["previousPort"], port);
    assert_eq!(detail["port"], chosen);
    assert_eq!(detail["reason"], "portInUse");
    assert_eq!(detail["saved"], true);

    // Release the listener; the user's own apply clears the notice.
    drop(bound);
    state.server.lock().await.port_notice = notice;
    let status = apply(&state, true, free_port(), false)
        .await
        .expect("apply");
    assert_eq!(status.port_notice, None);
    assert_eq!(state.server.lock().await.port_notice, None);

    drop(occupied);
    stop_running_server(&state).await;
}

/// A free saved port is bound as-is: no notice, nothing saved or audited.
#[tokio::test]
async fn launch_with_saved_port_free_binds_it_without_a_notice() {
    let state = admin_app_state().await;
    let port = free_port();
    let saved = save_enabled_server_config(&state, port).await;

    let (bound, notice) = bind_saved_server_at_launch(&state.settings, &state.audit, &saved).await;

    assert_eq!(bound.expect("bound").local_addr().port(), port);
    assert_eq!(notice, None);
    assert!(settings_change_entries(&state).await.is_empty());
}

/// A failure other than "in use" (an address this machine does not have)
/// tries no other port and reports nothing.
#[tokio::test]
async fn launch_bind_failure_other_than_in_use_does_not_fall_back() {
    let state = admin_app_state().await;
    let saved = ServerSettings {
        enabled: true,
        bind: "192.0.2.1".to_string(),
        port: free_port(),
        viewer_public: false,
    };

    let (bound, notice) = bind_saved_server_at_launch(&state.settings, &state.audit, &saved).await;

    assert!(bound.is_none());
    assert_eq!(notice, None);
    assert!(settings_change_entries(&state).await.is_empty());
}

/// The notice reaches the frontend as codes + ports only (the text is
/// built from messages/{en,ja}.json there, conventions §13).
#[test]
fn server_port_notice_serializes_as_tagged_camel_case() {
    assert_eq!(
        serde_json::to_value(ServerPortNotice::Fallback {
            requested_port: 8721,
            port: 8722,
            saved: true,
        })
        .unwrap(),
        serde_json::json!({
            "kind": "fallback",
            "requestedPort": 8721,
            "port": 8722,
            "saved": true,
        })
    );
    assert_eq!(
        serde_json::to_value(ServerPortNotice::Exhausted {
            requested_port: 8721,
            last_port: 8740,
            all_in_use: false,
        })
        .unwrap(),
        serde_json::json!({
            "kind": "exhausted",
            "requestedPort": 8721,
            "lastPort": 8740,
            "allInUse": false,
        })
    );
}

/// #288: with `auth.disabled` stored, enabling the LAN server without
/// 閲覧公開 is refused BEFORE anything is stopped; with 閲覧公開 it works.
#[tokio::test]
async fn server_apply_refuses_lan_without_viewer_public_when_auth_disabled() {
    let state = admin_app_state().await;
    let port_a = free_port();
    // Running with 閲覧公開 ON makes disabling auth legal.
    apply(&state, true, port_a, true).await.expect("apply A");
    let mut auth = state.settings.auth_config().await.unwrap();
    auth.disabled = true;
    state.settings.set_auth_config(&auth).await.expect("auth");
    let before = state.settings.server_config().await.unwrap();

    let result = apply(&state, true, free_port(), false).await;

    assert!(result.is_err(), "{result:?}");
    assert!(
        state.server.lock().await.live.is_some(),
        "nothing was stopped"
    );
    assert!(answers_http(port_a).await);
    assert_eq!(state.settings.server_config().await.unwrap(), before);

    let status = apply(&state, true, port_a, true).await.expect("viewer ON");
    assert!(status.running);
    assert!(answers_http(port_a).await);

    stop_running_server(&state).await;
}

/// #294 review: an `auth.disabled = true` save that lands while the apply
/// is waiting for `auth_config_lock` (after its bind) is seen by the
/// apply's final validation. The apply fails, the stored `server.*` is
/// unchanged and the new port is released again.
#[tokio::test]
async fn server_apply_is_serialized_with_auth_config_writes() {
    let state = admin_app_state().await;
    let before = state.settings.server_config().await.unwrap();
    let port = free_port();
    let guard = state.auth_config_lock.lock().await;

    let applying = apply(&state, true, port, false);
    tokio::pin!(applying);
    // The listener is bound => the apply is at its save, which needs the
    // lock we hold.
    drive_until!(applying, !port_is_free(port));
    assert_stays_pending!(applying);
    assert_eq!(state.settings.server_config().await.unwrap(), before);

    let mut auth = state.settings.auth_config().await.unwrap();
    auth.disabled = true;
    state.settings.set_auth_config(&auth).await.expect("auth");
    drop(guard);
    let result = applying.await;

    assert!(result.is_err(), "{result:?}");
    assert_eq!(state.settings.server_config().await.unwrap(), before);
    assert!(state.server.lock().await.live.is_none());
    assert!(port_is_free(port), "the new listener must be released");
}

/// 閲覧公開 OFF on apply revokes the viewer-public grant tokens issued
/// before (ADR-0017: `revoke_grant_tokens` after the save).
#[tokio::test]
async fn server_apply_with_viewer_public_off_revokes_public_viewer_tokens() {
    let state = admin_app_state().await;
    let spec = GrantSpec::public_viewer(state.settings.clone());
    let token = state
        .rest_auth
        .issue_grant_token(&spec, state.rest_auth.grant_generation(&spec.kind))
        .expect("issued");
    assert!(state.rest_auth.verify(&token));

    apply(&state, true, free_port(), false)
        .await
        .expect("apply");

    assert!(!state.rest_auth.verify(&token));
    stop_running_server(&state).await;
}

/// `enabled = false` stops the running server (its port is released) and
/// saves `enabled = false`.
#[tokio::test]
async fn server_apply_disabled_stops_the_running_server() {
    let state = admin_app_state().await;
    let port = free_port();
    apply(&state, true, port, false).await.expect("start");
    assert!(answers_http(port).await);

    let status = apply(&state, false, port, false).await.expect("stop");

    assert!(!status.running);
    // Issue #459: stopped = no live listener, no URL/QR, no failure.
    assert_eq!(status.live, None);
    assert!(status.urls.is_empty() && status.qr_svgs.is_empty());
    assert_eq!(status.apply_failure, None);
    assert_eq!(status.generation, 2);
    assert!(state.server.lock().await.live.is_none());
    assert!(!state.settings.server_config().await.unwrap().enabled);
    assert!(port_is_free(port));
}

/// A non-admin is refused and nothing changes.
#[tokio::test]
async fn server_apply_is_admin_only() {
    let state = app_state().await;
    let viewer = state
        .users
        .create_user("viewer", "password123", "閲覧者", Role::Viewer)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(viewer)));
    let before = state.settings.server_config().await.unwrap();
    let port = free_port();

    let err = apply(&state, true, port, false).await.unwrap_err();

    assert!(matches!(err, BantoError::Forbidden), "{err:?}");
    assert_eq!(state.settings.server_config().await.unwrap(), before);
    assert!(state.server.lock().await.live.is_none());
    assert!(port_is_free(port));
    assert!(settings_change_entries(&state).await.is_empty());
}

// ----- Issue #459: `server.*` writes and the live status snapshot -----

/// The generic `settings_set` refuses every `server.` key (a bad request,
/// not audited - like the `auth.` refusal), the saved settings and the
/// live listener stay as they were, and `server_apply` still writes them.
#[tokio::test]
async fn settings_set_refuses_server_keys_but_server_apply_still_writes_them() {
    let state = admin_app_state().await;
    let actor = current_actor(&state).await;
    let port_a = free_port();
    apply(&state, true, port_a, false).await.expect("apply A");
    let before = state.settings.server_config().await.unwrap();
    let audited_before = settings_change_entries(&state).await.len();

    for (key, value) in [
        ("server.port", "1"),
        ("server.bind", "0.0.0.0"),
        ("server.enabled", "false"),
        ("server.viewer_public", "true"),
        ("server.future_key", "x"),
    ] {
        let result = settings_set_body(&state, &actor, key.to_string(), value.to_string()).await;
        assert!(
            matches!(result, Err(BantoError::BadRequest(_))),
            "{key}: {result:?}"
        );
    }

    assert_eq!(state.settings.server_config().await.unwrap(), before);
    assert_eq!(settings_change_entries(&state).await.len(), audited_before);
    let status = server_status_body(&state).await.expect("status");
    assert_eq!(status.port, port_a);
    assert_eq!(status.live.map(|live| live.port), Some(port_a));

    let port_b = free_port();
    let status = apply(&state, true, port_b, false).await.expect("apply B");
    assert_eq!(state.settings.server_config().await.unwrap().port, port_b);
    assert_eq!(status.live.map(|live| live.port), Some(port_b));
    assert!(answers_http(port_b).await);

    stop_running_server(&state).await;
}

/// The account of the admin session [`admin_app_state`] set up.
async fn current_actor(state: &AppState) -> Caller {
    require_role(state, Role::Admin, "settings")
        .await
        .expect("admin session")
}

/// Issue #219: the executable path (local information) and the platform
/// code reach only an admin - they ride on the admin-gated status, so
/// viewer / editor / no session get no status at all (see
/// [`server_status_is_admin_only`]) and an admin gets both.
#[tokio::test]
async fn server_status_reports_the_executable_path_only_to_an_admin() {
    let state = app_state().await;
    assert!(matches!(
        server_status_body(&state).await,
        Err(BantoError::Unauthorized)
    ));
    for (name, role) in [("viewer", Role::Viewer), ("editor", Role::Editor)] {
        let user = state
            .users
            .create_user(name, "password123", name, role)
            .await
            .expect("create_user");
        state.set_session_for_test(Some(DesktopSession::Account(user)));
        assert!(
            matches!(server_status_body(&state).await, Err(BantoError::Forbidden)),
            "{name}"
        );
    }

    let state = admin_app_state().await;
    let status = server_status_body(&state).await.expect("status");
    let expected = std::env::current_exe()
        .expect("current_exe")
        .into_os_string()
        .into_string()
        .ok();
    assert!(expected.is_some(), "the test binary path is UTF-8");
    assert_eq!(status.executable_path, expected);
    assert_eq!(status.platform, std::env::consts::OS);
    let value = serde_json::to_value(&status).unwrap();
    assert_eq!(value["executablePath"], serde_json::json!(expected));
    assert_eq!(value["platform"], std::env::consts::OS);
}

/// `server_status` keeps refusing viewer / editor / no session.
#[tokio::test]
async fn server_status_is_admin_only() {
    let state = app_state().await;
    assert!(matches!(
        server_status_body(&state).await,
        Err(BantoError::Unauthorized)
    ));
    for (name, role) in [("viewer", Role::Viewer), ("editor", Role::Editor)] {
        let user = state
            .users
            .create_user(name, "password123", name, role)
            .await
            .expect("create_user");
        state.set_session_for_test(Some(DesktopSession::Account(user)));
        let result = server_status_body(&state).await;
        assert!(
            matches!(result, Err(BantoError::Forbidden)),
            "{name}: {result:?}"
        );
    }
}

// ----- reach check (Issue #219 stage 1 / PR-C2, lan-reach-check-design) -----

/// The LAN address the tests pretend this PC's NIC has (TEST-NET-1), and
/// another device on the LAN (TEST-NET-3) - neither is this machine's, so
/// the outcome does not depend on the host the tests run on.
const REACH_LAN_HOST: &str = "192.0.2.10";
const REACH_PEER: &str = "203.0.113.7";

/// The live listener's real addresses plus the pretended NIC's.
fn reach_lan_addrs(bind: &str) -> Vec<std::net::Ipv4Addr> {
    let mut addrs = lan_addrs_for_bind(bind);
    addrs.push(REACH_LAN_HOST.parse().expect("ip"));
    addrs
}

/// An issuance whose "own addresses" are the pretended NIC's.
fn reach_issue(
    store: &ReachCheckState,
    generation: u64,
    target: ReachTarget,
) -> Result<ReachIssue, ReachIssueError> {
    store.issue_with_local_addrs(
        generation,
        target,
        vec![REACH_LAN_HOST.parse().expect("ip")],
    )
}

/// An issuance that must not run (refused before the store).
fn unreachable_reach_issue(
    _: &ReachCheckState,
    _: u64,
    _: ReachTarget,
) -> Result<ReachIssue, ReachIssueError> {
    panic!("the reach-check store must not be touched");
}

async fn issue_reach(state: &AppState) -> ReachCheckIssueResult {
    reach_check_issue_body(state, REACH_LAN_HOST, reach_lan_addrs, reach_issue)
        .await
        .expect("reach_check_issue")
}

/// `(generation, token)` of an `issued` answer (the token from the URL
/// fragment, the only place it is handed out).
fn issued_token(result: &ReachCheckIssueResult) -> (u64, String) {
    match result {
        ReachCheckIssueResult::Issued {
            generation, url, ..
        } => {
            let (_, token) = url.split_once("#t=").expect("token in the fragment");
            (*generation, token.to_string())
        }
        other => panic!("not issued: {other:?}"),
    }
}

/// `POST /api/reach-check` from [`REACH_PEER`] to the listener of
/// `generation` on `port`, through the issued URL's `Host`.
fn check_from_another_device(
    state: &AppState,
    generation: u64,
    port: u16,
    token: &str,
) -> banto_server::CheckOutcome {
    let peer = std::net::SocketAddr::new(REACH_PEER.parse().expect("ip"), 40_000);
    let host = format!("{REACH_LAN_HOST}:{port}");
    state
        .reach_check
        .check(Some(peer), generation, port, Some(&host), token)
}

/// `POST /api/reach-check` to the listener on `127.0.0.1:port` with the
/// given `Host`; the raw HTTP response.
async fn post_reach_check(port: u16, host: &str, token: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    let body = serde_json::json!({ "token": token }).to_string();
    let request = format!(
        "POST {} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\
         X-Banto-Client: banto\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        banto_server::reach_check::REACH_CHECK_PATH,
        body.len()
    );
    stream.write_all(request.as_bytes()).await.expect("write");
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response).await;
    String::from_utf8_lossy(&response).into_owned()
}

/// No session / viewer / editor are refused before the store is
/// touched: no token is made, nothing is read.
#[tokio::test]
async fn reach_check_commands_are_admin_only() {
    let state = app_state().await;
    assert!(matches!(
        reach_check_issue_body(
            &state,
            REACH_LAN_HOST,
            reach_lan_addrs,
            unreachable_reach_issue
        )
        .await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        reach_check_status_body(&state).await,
        Err(BantoError::Unauthorized)
    ));
    for (name, role) in [("viewer", Role::Viewer), ("editor", Role::Editor)] {
        let user = state
            .users
            .create_user(name, "password123", name, role)
            .await
            .expect("create_user");
        state.set_session_for_test(Some(DesktopSession::Account(user)));
        let issued = reach_check_issue_body(
            &state,
            REACH_LAN_HOST,
            reach_lan_addrs,
            unreachable_reach_issue,
        )
        .await;
        assert!(
            matches!(issued, Err(BantoError::Forbidden)),
            "{name}: {issued:?}"
        );
        let status = reach_check_status_body(&state).await;
        assert!(
            matches!(status, Err(BantoError::Forbidden)),
            "{name}: {status:?}"
        );
    }
    assert_eq!(state.reach_check.status().last_issue, None);
}

/// Nothing is issued while nothing serves, for a loopback-only or an
/// unsupported listener, or for a host that is not a live URL candidate
/// (loopback included) - each answers its code, the store is untouched.
#[tokio::test]
async fn reach_check_issue_refuses_without_a_lan_url_for_the_host() {
    fn no_urls(_: &str) -> Vec<std::net::Ipv4Addr> {
        Vec::new()
    }
    let state = admin_app_state().await;
    let refused = |reason| ReachCheckIssueResult::Refused {
        generation: 0,
        reason,
    };
    assert_eq!(
        reach_check_issue_body(
            &state,
            REACH_LAN_HOST,
            reach_lan_addrs,
            unreachable_reach_issue
        )
        .await
        .unwrap(),
        refused(ReachCheckRefusal::NotListening)
    );

    let port = free_port();
    let applied = apply(&state, true, port, false).await.expect("apply");
    let refused = |reason| ReachCheckIssueResult::Refused {
        generation: applied.generation,
        reason,
    };
    let cases: [(&str, LanAddrsFor, ReachCheckRefusal); 4] = [
        // The real candidates of a 127.0.0.1 listener: loopback only.
        (
            REACH_LAN_HOST,
            lan_addrs_for_bind,
            ReachCheckRefusal::LoopbackOnly,
        ),
        (REACH_LAN_HOST, no_urls, ReachCheckRefusal::UnsupportedBind),
        (
            "192.0.2.99",
            reach_lan_addrs,
            ReachCheckRefusal::UnknownHost,
        ),
        ("127.0.0.1", reach_lan_addrs, ReachCheckRefusal::UnknownHost),
    ];
    for (host, urls, reason) in cases {
        assert_eq!(
            reach_check_issue_body(&state, host, urls, unreachable_reach_issue)
                .await
                .unwrap(),
            refused(reason),
            "{host}"
        );
    }
    assert_eq!(state.reach_check.status().last_issue, None);

    stop_running_server(&state).await;
}

/// Issue -> another device posts the token -> `recorded`, and
/// `reach_check_status` shows the record for the live listener.
#[tokio::test]
async fn reach_check_issue_then_another_device_is_recorded() {
    let state = admin_app_state().await;
    let port = free_port();
    let applied = apply(&state, true, port, false).await.expect("apply");

    let issued = issue_reach(&state).await;
    let (generation, token) = issued_token(&issued);
    assert_eq!(generation, applied.generation);
    let ReachCheckIssueResult::Issued { url, qr_svg, .. } = &issued else {
        unreachable!();
    };
    assert_eq!(
        url,
        &format!("http://{REACH_LAN_HOST}:{port}/reach#t={token}")
    );
    assert!(qr_svg.starts_with("<?xml") || qr_svg.contains("<svg"));

    assert_eq!(
        check_from_another_device(&state, generation, port, &token),
        banto_server::CheckOutcome::Recorded
    );
    let status = reach_check_status_body(&state).await.expect("status");
    assert_eq!(status.generation, applied.generation);
    let last = status.last_issue.expect("last issue");
    assert_eq!(last.outcome, banto_server::ReachOutcome::Recorded);
    assert_eq!((last.host.as_str(), last.port), (REACH_LAN_HOST, port));
    assert_eq!(status.records.len(), 1);
    let record = &status.records[0];
    assert_eq!(record.peer_ip.to_string(), REACH_PEER);
    assert_eq!((record.host.as_str(), record.port), (REACH_LAN_HOST, port));
    assert_eq!(status.self_access_at_ms, None);

    stop_running_server(&state).await;
}

/// Design §3.5: `server_apply` changes the listener -> the issued token
/// is unusable (on the new listener and on the old one) and the last
/// issuance is gone (old results are not carried over).
#[tokio::test]
async fn server_apply_revokes_the_issued_reach_check_token() {
    let state = admin_app_state().await;
    let port_a = free_port();
    apply(&state, true, port_a, false).await.expect("apply A");
    let (generation_a, token) = issued_token(&issue_reach(&state).await);

    let port_b = free_port();
    let applied = apply(&state, true, port_b, false).await.expect("apply B");
    assert_eq!(applied.generation, generation_a + 1);

    let status = reach_check_status_body(&state).await.expect("status");
    assert_eq!(status.generation, applied.generation);
    assert_eq!(status.last_issue, None);
    for (generation, port) in [(applied.generation, port_b), (generation_a, port_a)] {
        assert_eq!(
            check_from_another_device(&state, generation, port, &token),
            banto_server::CheckOutcome::Unusable,
            "generation {generation}, port {port}"
        );
    }
    assert!(reach_check_status_body(&state)
        .await
        .expect("status")
        .records
        .is_empty());

    stop_running_server(&state).await;
}

/// Design review: an apply that fails and restores the previous listener
/// still starts a new generation - the old token is unusable, and a
/// token issued afterwards is checked by the RESTORED listener's router
/// (same generation as the store) and recorded on the old port.
#[tokio::test]
async fn reach_check_after_a_failed_apply_works_on_the_restored_listener() {
    let state = admin_app_state().await;
    let port_a = free_port();
    apply(&state, true, port_a, false).await.expect("apply A");
    let (generation_a, old_token) = issued_token(&issue_reach(&state).await);
    let port_b = free_port();
    let occupied = std::net::TcpListener::bind(("127.0.0.1", port_b)).expect("occupy");

    assert!(apply(&state, true, port_b, false).await.is_err());
    let server = server_status_body(&state).await.expect("server status");
    assert_eq!(server.live.as_ref().map(|live| live.port), Some(port_a));
    assert_eq!(server.generation, generation_a + 1);
    assert_eq!(
        check_from_another_device(&state, server.generation, port_a, &old_token),
        banto_server::CheckOutcome::Unusable
    );
    assert_eq!(
        reach_check_status_body(&state)
            .await
            .expect("status")
            .last_issue,
        None
    );

    let (generation, token) = issued_token(&issue_reach(&state).await);
    assert_eq!(generation, server.generation);
    // Through the restored listener itself: from this PC (loopback) the
    // router answers `selfAccess` only when its own generation and port
    // match the token's (a router left on the old generation would answer
    // `unusable`); a self access does not consume the token.
    let response = post_reach_check(port_a, &format!("{REACH_LAN_HOST}:{port_a}"), &token).await;
    assert!(response.contains("\"selfAccess\""), "{response}");
    assert_eq!(
        check_from_another_device(&state, generation, port_a, &token),
        banto_server::CheckOutcome::Recorded
    );
    let status = reach_check_status_body(&state).await.expect("status");
    assert_eq!(status.records.len(), 1);
    assert_eq!(status.records[0].port, port_a);

    drop(occupied);
    stop_running_server(&state).await;
}

/// Design §3.9: the token appears only in the issued URL's fragment - not
/// in the rest of the answer, its `Debug`, the status, or the audit log.
#[tokio::test]
async fn reach_check_answers_hold_the_token_only_in_the_url_fragment() {
    let state = admin_app_state().await;
    let port = free_port();
    apply(&state, true, port, false).await.expect("apply");
    let audit_before = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit")
        .total_count;

    let issued = issue_reach(&state).await;
    let (generation, token) = issued_token(&issued);
    let json = serde_json::to_string(&issued).expect("json");
    assert_eq!(json.matches(token.as_str()).count(), 1, "{json}");
    let value = serde_json::to_value(&issued).expect("json");
    assert_eq!(value["status"], "issued");
    let url = value["url"].as_str().expect("url");
    let (base, fragment) = url.split_once('#').expect("fragment");
    assert!(!base.contains(token.as_str()));
    assert_eq!(fragment, format!("t={token}"));
    for key in ["generation", "issueId", "qrSvg", "expiresInMs"] {
        assert!(value.get(key).is_some(), "{key}: {value}");
    }
    assert!(!format!("{issued:?}").contains(token.as_str()));

    check_from_another_device(&state, generation, port, &token);
    let status = serde_json::to_string(&reach_check_status_body(&state).await.expect("status"))
        .expect("json");
    assert!(!status.contains(token.as_str()), "{status}");
    // Neither the issuance nor the reach is audited (design D8).
    let entries = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit");
    assert_eq!(entries.total_count, audit_before);

    stop_running_server(&state).await;
}

/// The refusal codes and the issued shape are camelCase on the wire.
#[test]
fn reach_check_refusal_serializes_as_a_code() {
    let value = serde_json::to_value(ReachCheckIssueResult::Refused {
        generation: 4,
        reason: ReachCheckRefusal::LocalAddressesUnavailable,
    })
    .expect("json");
    assert_eq!(
        value,
        serde_json::json!({
            "status": "refused",
            "generation": 4,
            "reason": "localAddressesUnavailable",
        })
    );
}

/// A probe that must not run (the gate refused before the read).
fn unreachable_probe(
    _: &firewall_status::RuleNames,
) -> Result<String, firewall_status::UnknownReason> {
    panic!("the firewall must not be read");
}

/// Issue #219 PR-B: the firewall read is admin-only like `server_status`
/// - no session / viewer / editor are refused before anything is read
/// (no PowerShell runs for them).
#[tokio::test]
async fn firewall_rule_status_is_admin_only() {
    let state = app_state().await;
    assert!(matches!(
        firewall_rule_status_body(&state, "com.example.banto", unreachable_probe).await,
        Err(BantoError::Unauthorized)
    ));
    for (name, role) in [("viewer", Role::Viewer), ("editor", Role::Editor)] {
        let user = state
            .users
            .create_user(name, "password123", name, role)
            .await
            .expect("create_user");
        state.set_session_for_test(Some(DesktopSession::Account(user)));
        let result =
            firewall_rule_status_body(&state, "com.example.banto", unreachable_probe).await;
        assert!(
            matches!(result, Err(BantoError::Forbidden)),
            "{name}: {result:?}"
        );
    }
}

/// The probe gets the names derived from the app identifier, and the
/// result is compared with the live listener and executable of the same
/// snapshot (its `generation`), not the saved settings.
#[tokio::test]
async fn firewall_rule_status_compares_with_the_live_snapshot() {
    fn probe(names: &firewall_status::RuleNames) -> Result<String, firewall_status::UnknownReason> {
        assert_eq!(names.program, "com.example.banto.lan.tcp.program");
        assert_eq!(names.port, "com.example.banto.lan.tcp.port");
        assert_eq!(names.group, "com.example.banto");
        let rule = r#"{"s":"present","enabled":"True","direction":"Inbound","action":"Allow","protocol":"TCP","profile":"Private","program":"Any","localPort":["1"],"remoteAddress":["LocalSubnet"],"source":"PersistentStore","sourceType":"Local"}"#;
        Ok(format!(
            r#"{{"program":{{"local":{{"s":"missing"}},"effective":{{"s":"missing"}}}},"port":{{"local":{rule},"effective":{rule}}},"group":0}}"#
        ))
    }
    let state = admin_app_state().await;
    let port = free_port();
    let applied = apply(&state, true, port, false).await.expect("apply");
    // A saved value that disagrees with the live listener is not used.
    state
        .settings
        .set("server.port", &free_port().to_string())
        .await
        .unwrap();

    let status = firewall_rule_status_body(&state, "com.example.banto", probe)
        .await
        .expect("status");

    assert_eq!(status.generation, applied.generation);
    assert_eq!(status.expected.port, Some(port));
    assert_eq!(status.expected.executable_path, applied.executable_path);
    assert_eq!(status.program, firewall_status::FirewallRuleCheck::Missing);
    match &status.port {
        firewall_status::FirewallRuleCheck::Present { mismatches, .. } => {
            // The rule says port 1; the live port is another one.
            assert_eq!(mismatches, &vec![firewall_status::FirewallField::LocalPort]);
        }
        other => panic!("{other:?}"),
    }
    stop_running_server(&state).await;
}

/// An identifier outside Tauri's alphabet reads nothing and reports
/// `unknown`, never `missing`.
#[tokio::test]
async fn firewall_rule_status_refuses_an_invalid_identifier() {
    let state = admin_app_state().await;
    let status = firewall_rule_status_body(&state, "x'; calc; '", unreachable_probe)
        .await
        .expect("status");
    let unknown = firewall_status::FirewallRuleCheck::Unknown {
        reason: firewall_status::UnknownReason::InvalidIdentifier,
    };
    assert_eq!(status.program, unknown);
    assert_eq!(status.port, unknown);
    assert_eq!(status.expected.port, None);
}

// --- firewall_rule_change (Issue #219 stage 2, ADR-0021 E2) -----------

const FW_HELPER: &str = r"C:\Program Files\Banto Admin\admin-template-fw-elev.exe";

type FwCheck = fn() -> Result<admin_template_fw_elev::placement::Placement, &'static str>;
type FwLaunch = fn(&std::path::Path, &[&str]) -> Result<u32, elevated_launch::LaunchError>;

fn fw_placement_ok() -> Result<admin_template_fw_elev::placement::Placement, &'static str> {
    Ok(admin_template_fw_elev::placement::Placement {
        helper_exe: FW_HELPER.into(),
        main_exe: r"C:\Program Files\Banto Admin\admin-template.exe".into(),
    })
}

fn fw_placement_unreachable() -> Result<admin_template_fw_elev::placement::Placement, &'static str>
{
    panic!("the placement must not be checked");
}

fn fw_placement_reparse() -> Result<admin_template_fw_elev::placement::Placement, &'static str> {
    Err("reparsePoint")
}

fn fw_launch_unreachable(
    _: &std::path::Path,
    _: &[&str],
) -> Result<u32, elevated_launch::LaunchError> {
    panic!("the helper must not be started");
}

fn fw_probe_failed(
    _: &firewall_status::RuleNames,
) -> Result<String, firewall_status::UnknownReason> {
    Err(firewall_status::UnknownReason::QueryFailed)
}

fn fw_deps(check: FwCheck, launch: FwLaunch) -> FirewallChangeDeps {
    FirewallChangeDeps {
        check,
        launch,
        probe: fw_probe_failed,
    }
}

async fn fw_current_target(state: &AppState) -> firewall_change::FirewallChangeTarget {
    firewall_change::FirewallChangeTarget {
        executable_path: current_executable_path(),
        generation: state.server.lock().await.generation,
    }
}

async fn fw_change(
    state: &AppState,
    identifier: &str,
    operation: firewall_change::FirewallChangeOperation,
    target: &firewall_change::FirewallChangeTarget,
    check: FwCheck,
    launch: FwLaunch,
) -> Result<firewall_change::FirewallChangeResult, BantoError> {
    firewall_rule_change_body(state, identifier, operation, target, fw_deps(check, launch)).await
}

/// The `firewall_change` rows as `(resource, entity_id, result, detail)`.
async fn fw_audit_rows(
    state: &AppState,
) -> Vec<(String, Option<String>, String, serde_json::Value)> {
    state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows
        .into_iter()
        .filter(|row| row.action == "firewall_change")
        .map(|row| {
            let detail = row
                .detail
                .map(|d| serde_json::from_str(&d).expect("detail json"))
                .unwrap_or(serde_json::Value::Null);
            (row.resource, row.entity_id, row.result, detail)
        })
        .collect()
}

/// Decision 12: admin-only. No session is refused unaudited, a lower
/// role is refused with `denied` - and neither reaches the placement
/// check or the helper.
#[tokio::test]
async fn firewall_rule_change_is_admin_only() {
    let state = app_state().await;
    let target = fw_current_target(&state).await;
    let allow = firewall_change::FirewallChangeOperation::Allow;
    let id = admin_template_fw_elev::IDENTIFIER;
    assert!(matches!(
        fw_change(
            &state,
            id,
            allow,
            &target,
            fw_placement_unreachable,
            fw_launch_unreachable
        )
        .await,
        Err(BantoError::Unauthorized)
    ));
    for (name, role) in [("viewer", Role::Viewer), ("editor", Role::Editor)] {
        let user = state
            .users
            .create_user(name, "password123", name, role)
            .await
            .expect("create_user");
        state.set_session_for_test(Some(DesktopSession::Account(user)));
        let result = fw_change(
            &state,
            id,
            allow,
            &target,
            fw_placement_unreachable,
            fw_launch_unreachable,
        )
        .await;
        assert!(
            matches!(result, Err(BantoError::Forbidden)),
            "{name}: {result:?}"
        );
    }
    let denied: Vec<_> = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows
        .into_iter()
        .filter(|row| row.action == "denied")
        .map(|row| row.resource)
        .collect();
    assert_eq!(denied, vec!["firewall", "firewall"]);
    assert!(fw_audit_rows(&state).await.is_empty());
}

/// Decision 8: a refused placement starts nothing (no UAC prompt) and is
/// audited as a precondition failure with its code.
#[tokio::test]
async fn firewall_rule_change_refused_placement_starts_nothing() {
    let state = admin_app_state().await;
    let target = fw_current_target(&state).await;
    let result = fw_change(
        &state,
        admin_template_fw_elev::IDENTIFIER,
        firewall_change::FirewallChangeOperation::Allow,
        &target,
        fw_placement_reparse,
        fw_launch_unreachable,
    )
    .await
    .expect("result");
    assert_eq!(
        result.outcome,
        firewall_change::FirewallChangeOutcome::Precondition
    );
    assert_eq!(result.refusal, Some("reparsePoint"));
    assert_eq!(result.exit_code, None);
    assert!(!result.stale);
    assert_eq!(result.status.generation, target.generation);
    assert_eq!(
        fw_audit_rows(&state).await,
        vec![(
            "firewall".to_string(),
            Some(format!(
                "{}.lan.tcp.program",
                admin_template_fw_elev::IDENTIFIER
            )),
            "failed".to_string(),
            serde_json::json!({
                "operation": "allow",
                "outcome": "precondition",
                "stale": false,
                "refusal": "reparsePoint",
            }),
        )]
    );
}

/// An app identifier other than the helper's built-in one is refused
/// before the placement is even read.
#[tokio::test]
async fn firewall_rule_change_refuses_another_identifier() {
    let state = admin_app_state().await;
    let target = fw_current_target(&state).await;
    let result = fw_change(
        &state,
        "com.example.banto",
        firewall_change::FirewallChangeOperation::Remove,
        &target,
        fw_placement_unreachable,
        fw_launch_unreachable,
    )
    .await
    .expect("result");
    assert_eq!(
        result.outcome,
        firewall_change::FirewallChangeOutcome::Precondition
    );
    assert_eq!(result.refusal, Some("identifierMismatch"));
    assert_eq!(fw_audit_rows(&state).await.len(), 1);
}

/// Decision 13: a target other than the current one (another generation
/// or another exe path) starts nothing and asks to confirm again; nothing
/// was attempted, so nothing is audited.
#[tokio::test]
async fn firewall_rule_change_refuses_a_target_that_changed() {
    let state = admin_app_state().await;
    let current = fw_current_target(&state).await;
    for target in [
        firewall_change::FirewallChangeTarget {
            generation: current.generation + 1,
            ..current.clone()
        },
        firewall_change::FirewallChangeTarget {
            executable_path: Some(r"C:\elsewhere\admin-template.exe".into()),
            ..current.clone()
        },
    ] {
        let result = fw_change(
            &state,
            admin_template_fw_elev::IDENTIFIER,
            firewall_change::FirewallChangeOperation::Allow,
            &target,
            fw_placement_ok,
            fw_launch_unreachable,
        )
        .await
        .expect("result");
        assert_eq!(
            result.outcome,
            firewall_change::FirewallChangeOutcome::TargetChanged
        );
        // The fresh read the screen confirms again with.
        assert_eq!(result.status.generation, current.generation);
    }
    assert!(fw_audit_rows(&state).await.is_empty());
}

/// The checked helper is started with the operation as its only
/// argument; exit 0 is `done` (not "reachable"), audited `ok`, and the
/// answer carries the re-read.
#[tokio::test]
async fn firewall_rule_change_starts_the_checked_helper() {
    fn launch(exe: &std::path::Path, args: &[&str]) -> Result<u32, elevated_launch::LaunchError> {
        assert_eq!(exe, std::path::Path::new(FW_HELPER));
        assert_eq!(args, ["firewall-remove"]);
        Ok(0)
    }
    let state = admin_app_state().await;
    let target = fw_current_target(&state).await;
    let result = fw_change(
        &state,
        admin_template_fw_elev::IDENTIFIER,
        firewall_change::FirewallChangeOperation::Remove,
        &target,
        fw_placement_ok,
        launch,
    )
    .await
    .expect("result");
    assert_eq!(result.outcome, firewall_change::FirewallChangeOutcome::Done);
    assert_eq!(result.exit_code, Some(0));
    assert!(!result.stale);
    assert_eq!(
        result.status.program,
        firewall_status::FirewallRuleCheck::Unknown {
            reason: firewall_status::UnknownReason::QueryFailed
        }
    );
    let rows = fw_audit_rows(&state).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].2, "ok");
    assert_eq!(
        rows[0].3,
        serde_json::json!({
            "operation": "remove",
            "outcome": "done",
            "stale": false,
            "exitCode": 0,
        })
    );
}

/// A declined UAC prompt (`ERROR_CANCELLED`) is `cancelled`, audited as
/// failed; a helper's conflict (exit 4) likewise.
#[tokio::test]
async fn firewall_rule_change_records_cancel_and_failures() {
    fn cancelled(_: &std::path::Path, _: &[&str]) -> Result<u32, elevated_launch::LaunchError> {
        Err(elevated_launch::LaunchError::ShellExecute(
            elevated_launch::ERROR_CANCELLED,
        ))
    }
    fn conflict(_: &std::path::Path, _: &[&str]) -> Result<u32, elevated_launch::LaunchError> {
        Ok(4)
    }
    let state = admin_app_state().await;
    let target = fw_current_target(&state).await;
    for (launch, outcome) in [
        (
            cancelled as FwLaunch,
            firewall_change::FirewallChangeOutcome::Cancelled,
        ),
        (
            conflict as FwLaunch,
            firewall_change::FirewallChangeOutcome::Conflict,
        ),
    ] {
        let result = fw_change(
            &state,
            admin_template_fw_elev::IDENTIFIER,
            firewall_change::FirewallChangeOperation::Allow,
            &target,
            fw_placement_ok,
            launch,
        )
        .await
        .expect("result");
        assert_eq!(result.outcome, outcome);
    }
    let mut rows: Vec<_> = fw_audit_rows(&state)
        .await
        .into_iter()
        .map(|(_, _, result, detail)| {
            (result, detail["outcome"].clone(), detail["osError"].clone())
        })
        .collect();
    rows.sort_by_key(|row| row.1.to_string());
    assert_eq!(
        rows,
        vec![
            ("failed".to_string(), "cancelled".into(), 1223.into()),
            (
                "failed".to_string(),
                "conflict".into(),
                serde_json::Value::Null
            ),
        ]
    );
}

static FW_STALE_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FW_STALE_RELEASE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Decision 13: no lock is held while the helper runs (an apply can
/// advance the generation meanwhile), and a generation that moved makes
/// the result `stale`.
#[tokio::test]
async fn firewall_rule_change_marks_a_result_stale_when_the_generation_moved() {
    use std::sync::atomic::Ordering;
    fn launch(_: &std::path::Path, _: &[&str]) -> Result<u32, elevated_launch::LaunchError> {
        FW_STALE_STARTED.store(true, Ordering::SeqCst);
        while !FW_STALE_RELEASE.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        Ok(0)
    }
    let state = admin_app_state().await;
    let target = fw_current_target(&state).await;
    let change = fw_change(
        &state,
        admin_template_fw_elev::IDENTIFIER,
        firewall_change::FirewallChangeOperation::Allow,
        &target,
        fw_placement_ok,
        launch,
    );
    let bump = async {
        while !FW_STALE_STARTED.load(Ordering::SeqCst) {
            tokio::task::yield_now().await;
        }
        // Would never get the lock if the change held it while waiting.
        state.server.lock().await.generation += 1;
        FW_STALE_RELEASE.store(true, Ordering::SeqCst);
    };
    let (result, ()) = tokio::join!(change, bump);
    let result = result.expect("result");
    assert_eq!(result.outcome, firewall_change::FirewallChangeOutcome::Done);
    assert!(result.stale);
    assert_eq!(result.status.generation, target.generation + 1);
    let rows = fw_audit_rows(&state).await;
    assert_eq!(rows[0].3["stale"], true);
}

static FW_BUSY_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FW_BUSY_RELEASE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// An overlapping change in the same process starts nothing (no check, no
/// launch) and is not audited; once the first ends, the next goes through.
#[tokio::test]
async fn firewall_rule_change_answers_busy_while_another_change_runs() {
    use firewall_change::{FirewallChangeOperation::Allow, FirewallChangeOutcome};
    use std::sync::atomic::Ordering;
    fn launch(_: &std::path::Path, _: &[&str]) -> Result<u32, elevated_launch::LaunchError> {
        FW_BUSY_STARTED.store(true, Ordering::SeqCst);
        while !FW_BUSY_RELEASE.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        Ok(0)
    }
    let state = admin_app_state().await;
    let target = fw_current_target(&state).await;
    let id = admin_template_fw_elev::IDENTIFIER;
    let first = fw_change(&state, id, Allow, &target, fw_placement_ok, launch);
    let second = async {
        while !FW_BUSY_STARTED.load(Ordering::SeqCst) {
            tokio::task::yield_now().await;
        }
        let busy = fw_change(
            &state,
            id,
            Allow,
            &target,
            fw_placement_unreachable,
            fw_launch_unreachable,
        )
        .await;
        FW_BUSY_RELEASE.store(true, Ordering::SeqCst);
        busy
    };
    let (first, busy) = tokio::join!(first, second);
    assert_eq!(first.expect("first").outcome, FirewallChangeOutcome::Done);
    assert_eq!(busy.expect("busy").outcome, FirewallChangeOutcome::Busy);
    assert_eq!(fw_audit_rows(&state).await.len(), 1);

    let next = fw_change(&state, id, Allow, &target, fw_placement_ok, |_, _| Ok(0)).await;
    assert_eq!(next.expect("next").outcome, FirewallChangeOutcome::Done);
    assert_eq!(fw_audit_rows(&state).await.len(), 2);
}

/// Early returns (a refused check, a moved target) release the guard.
#[tokio::test]
async fn firewall_rule_change_releases_the_guard_on_early_returns() {
    use firewall_change::{FirewallChangeOperation::Allow, FirewallChangeOutcome};
    let state = admin_app_state().await;
    let target = fw_current_target(&state).await;
    let id = admin_template_fw_elev::IDENTIFIER;

    let refused = fw_change(
        &state,
        id,
        Allow,
        &target,
        fw_placement_reparse,
        fw_launch_unreachable,
    )
    .await;
    assert_eq!(
        refused.expect("refused").outcome,
        FirewallChangeOutcome::Precondition
    );

    let moved = firewall_change::FirewallChangeTarget {
        executable_path: target.executable_path.clone(),
        generation: target.generation + 1,
    };
    let changed = fw_change(
        &state,
        id,
        Allow,
        &moved,
        fw_placement_ok,
        fw_launch_unreachable,
    )
    .await;
    assert_eq!(
        changed.expect("changed").outcome,
        FirewallChangeOutcome::TargetChanged
    );

    let done = fw_change(&state, id, Allow, &target, fw_placement_ok, |_, _| Ok(0)).await;
    assert_eq!(done.expect("done").outcome, FirewallChangeOutcome::Done);
}

/// The status reports the listener that is serving (its `local_addr`),
/// apart from the saved settings: a saved value that disagrees with the
/// live listener does not leak into `live` / the URLs.
#[tokio::test]
async fn server_status_reports_the_live_listener_apart_from_the_saved_settings() {
    let state = admin_app_state().await;
    let port_a = free_port();
    let applied = apply(&state, true, port_a, false).await.expect("apply A");
    // Not reachable through IPC any more; stands for any disagreement
    // (e.g. a launch-time fallback whose save failed).
    let port_b = free_port();
    state
        .settings
        .set("server.port", &port_b.to_string())
        .await
        .unwrap();
    state.settings.set("server.bind", "0.0.0.0").await.unwrap();

    let status = server_status_body(&state).await.expect("status");

    assert!(status.running);
    assert_eq!((status.bind.as_str(), status.port), ("0.0.0.0", port_b));
    assert_eq!(
        status.live,
        Some(ServerListener {
            bind: "127.0.0.1".to_string(),
            port: port_a,
        })
    );
    assert_eq!(status.urls, vec![format!("http://127.0.0.1:{port_a}")]);
    assert_eq!(status.qr_svgs.len(), 1);
    assert_eq!(status.generation, applied.generation);

    stop_running_server(&state).await;
}

/// A status read that starts while an apply is in progress waits for the
/// whole apply (the apply holds `state.server` through its save) and then
/// reports the new settings with the new listener - never the old saved
/// values with the new listener or the other way round.
#[tokio::test]
async fn server_status_during_an_apply_sees_the_whole_apply() {
    let state = admin_app_state().await;
    let port_a = free_port();
    let first = apply(&state, true, port_a, false).await.expect("apply A");
    let port_b = free_port();
    let guard = state.auth_config_lock.lock().await;

    // B also turns 閲覧公開 on: a status that read the saved settings
    // before the apply's save would report it off with B's listener.
    let applying = apply(&state, true, port_b, true);
    tokio::pin!(applying);
    // B is bound (A already stopped): the apply waits at its save.
    drive_until!(applying, !port_is_free(port_b));
    let reading = server_status_body(&state);
    tokio::pin!(reading);
    assert_stays_pending!(reading);
    let saved = state.settings.server_config().await.unwrap();
    assert_eq!((saved.port, saved.viewer_public), (port_a, false));

    drop(guard);
    let (applied, read) = tokio::join!(applying, reading);
    let applied = applied.expect("apply B");
    let read = read.expect("status");

    assert_eq!((read.port, read.viewer_public), (port_b, true));
    assert_eq!(read.live.as_ref().map(|live| live.port), Some(port_b));
    assert_eq!(read.urls, vec![format!("http://127.0.0.1:{port_b}")]);
    assert_eq!(read.generation, first.generation + 1);
    assert_eq!(read.generation, applied.generation);

    stop_running_server(&state).await;
}

/// A port conflict on apply: the previous listener is back on its port,
/// and the status says so (`portInUse` / `restored`) until the next
/// successful apply clears it.
#[tokio::test]
async fn server_status_reports_a_port_conflict_and_the_restored_listener() {
    let state = admin_app_state().await;
    let port_a = free_port();
    apply(&state, true, port_a, false).await.expect("apply A");
    let port_b = free_port();
    let occupied = std::net::TcpListener::bind(("127.0.0.1", port_b)).expect("occupy");

    assert!(apply(&state, true, port_b, false).await.is_err());
    let status = server_status_body(&state).await.expect("status");

    assert!(status.running);
    assert_eq!(status.port, port_a, "nothing was saved");
    assert_eq!(status.live.as_ref().map(|live| live.port), Some(port_a));
    assert!(answers_http(port_a).await);
    assert_eq!(
        status.apply_failure,
        Some(ServerApplyFailure {
            enabled: true,
            bind: "127.0.0.1".to_string(),
            port: port_b,
            reason: ServerApplyFailureReason::PortInUse,
            previous: PreviousServerOutcome::Restored,
        })
    );
    assert_eq!(status.generation, 2);

    drop(occupied);
    let status = apply(&state, true, free_port(), false)
        .await
        .expect("apply C");
    assert_eq!(status.apply_failure, None);
    assert_eq!(status.generation, 3);

    stop_running_server(&state).await;
}

/// The apply fails after the old listener was stopped, and the old port
/// was taken in the meantime: nothing serves, the saved settings still
/// say enabled on the old port, and the status reports
/// `saveFailed` / `restoreFailed` (no URL to show).
#[tokio::test]
async fn server_status_reports_a_failed_restore() {
    let state = admin_app_state().await;
    let port_a = free_port();
    // 閲覧公開 ON makes disabling auth below legal while LAN is enabled.
    apply(&state, true, port_a, true).await.expect("apply A");
    let port_b = free_port();
    let guard = state.auth_config_lock.lock().await;

    let applying = apply(&state, true, port_b, false);
    tokio::pin!(applying);
    drive_until!(applying, !port_is_free(port_b));
    // A was stopped before B was bound; take it so the restore fails.
    let occupied = std::net::TcpListener::bind(("127.0.0.1", port_a)).expect("occupy A");
    // The final re-validation refuses LAN without 閲覧公開 once auth is
    // disabled, so the save fails.
    let mut auth = state.settings.auth_config().await.unwrap();
    auth.disabled = true;
    state.settings.set_auth_config(&auth).await.expect("auth");
    drop(guard);

    assert!(applying.await.is_err());
    let status = server_status_body(&state).await.expect("status");

    assert!(!status.running);
    assert_eq!(status.live, None);
    assert!(status.urls.is_empty());
    assert!(status.enabled);
    assert_eq!(status.port, port_a);
    assert_eq!(
        status
            .apply_failure
            .as_ref()
            .map(|f| (f.reason, f.previous)),
        Some((
            ServerApplyFailureReason::SaveFailed,
            PreviousServerOutcome::RestoreFailed
        ))
    );
    let entries = settings_change_entries(&state).await;
    let failed: Vec<_> = entries.iter().filter(|(r, _)| r == "failed").collect();
    assert_eq!(failed.len(), 1, "{entries:?}");
    assert_eq!(failed[0].1["restoredPrevious"], false);
    assert!(port_is_free(port_b), "the new listener was released");

    drop(occupied);
}

/// The new status fields reach the frontend as camelCase codes and values
/// only (conventions §13), matching `serverAdmin.ts::ServerStatus`.
#[test]
fn server_status_serializes_live_generation_and_apply_failure() {
    let slot = ServerSlot {
        live: None,
        generation: 3,
        port_notice: None,
        apply_failure: Some(ServerApplyFailure {
            enabled: true,
            bind: "127.0.0.1".to_string(),
            port: 8722,
            reason: ServerApplyFailureReason::PortInUse,
            previous: PreviousServerOutcome::RestoreFailed,
        }),
        leftover_writes: LeftoverWrites::default(),
        write_budget: WriteBudget::default(),
    };
    let value = serde_json::to_value(build_status(&ServerSettings::default(), &slot)).unwrap();
    assert_eq!(value["live"], serde_json::Value::Null);
    assert_eq!(value["running"], false);
    assert_eq!(value["urls"], serde_json::json!([]));
    assert_eq!(value["generation"], 3);
    // Issue #558: nothing serving, nothing connected.
    assert_eq!(value["sseConnections"], 0);
    assert_eq!(
        value["applyFailure"],
        serde_json::json!({
            "enabled": true,
            "bind": "127.0.0.1",
            "port": 8722,
            "reason": "portInUse",
            "previous": "restoreFailed",
        })
    );
    assert_eq!(
        serde_json::to_value(ServerListener {
            bind: "0.0.0.0".to_string(),
            port: 8721,
        })
        .unwrap(),
        serde_json::json!({ "bind": "0.0.0.0", "port": 8721 })
    );
    for (outcome, code) in [
        (PreviousServerOutcome::None, "none"),
        (PreviousServerOutcome::Restored, "restored"),
    ] {
        assert_eq!(serde_json::to_value(outcome).unwrap(), code);
    }
    for (reason, code) in [
        (ServerApplyFailureReason::BindFailed, "bindFailed"),
        (ServerApplyFailureReason::SaveFailed, "saveFailed"),
    ] {
        assert_eq!(serde_json::to_value(reason).unwrap(), code);
    }
}

// --- Issue #697: per-user permissions on the Tauri path -----------------

fn perm(raw: &str) -> PermissionKey {
    PermissionKey::parse(raw).unwrap()
}

/// [`admin_app_state`] whose `UsersService` registers two test
/// permissions (the template's catalog is empty), plus a viewer `op`.
async fn permission_app_state() -> (AppState, UserIdentity) {
    let mut state = admin_app_state().await;
    state.users = state.users.clone().with_permission_catalog(
        admin_template_core::users::PermissionCatalog::empty()
            .register("equipment.operate", "perm.operate", "perm.operate_desc")
            .unwrap()
            .register("alarm.ack", "perm.ack", "perm.ack_desc")
            .unwrap(),
    );
    let op = state
        .users
        .create_user("op", REVOCATION_PASSWORD, "Op", Role::Viewer)
        .await
        .unwrap();
    (state, op)
}

/// The Tauri twin of the REST test: `users_update` with `permissions`
/// grants and revokes in the same write (one version bump, one `update`
/// audit row with the `permissions` entry), rejects malformed /
/// unregistered keys as `validation` with nothing written, and the
/// target's NEXT command sees the change through [`require_permission`]
/// without a new login (read from the store per command). A refusal is
/// `Forbidden` + `denied` (detail `None`), whatever the role.
#[tokio::test]
async fn users_update_permissions_and_require_permission_on_the_tauri_path() {
    let (state, op) = permission_app_state().await;
    let operate = perm("equipment.operate");

    // The admin itself does not hold it.
    assert!(matches!(
        require_permission(&state, &operate, "equipment").await,
        Err(BantoError::Forbidden)
    ));

    let updated = users_update_body(
        &state,
        op.id,
        "Op",
        Role::Viewer,
        Some(1),
        Some(&["equipment.operate".to_string()]),
    )
    .await
    .unwrap();
    let wire = serde_json::to_value(&updated).unwrap();
    assert_eq!(wire["version"], 2);
    assert_eq!(
        wire["permissions"],
        serde_json::json!(["equipment.operate"])
    );
    assert_eq!(wire["username"], "op");

    for bad in ["Not A Key", "other.thing"] {
        let err = users_update_body(
            &state,
            op.id,
            "Renamed",
            Role::Viewer,
            Some(2),
            Some(&[bad.to_string()]),
        )
        .await
        .unwrap_err();
        match err {
            BantoError::Validation { field_errors } => {
                assert_eq!(field_errors[0].field, "permissions")
            }
            other => panic!("{bad}: expected Validation, got {other:?}"),
        }
    }

    // The list carries the permissions next to each row, like REST.
    let list = serde_json::to_value(users_list_body(&state).await.unwrap()).unwrap();
    let row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "op")
        .unwrap()
        .clone();
    assert_eq!(row["permissions"], serde_json::json!(["equipment.operate"]));

    // The viewer's own session: allowed now, and the identity shows it.
    desktop_login(&state, "op").await;
    let me = require_permission(&state, &operate, "equipment")
        .await
        .unwrap();
    assert_eq!(me.username, "op");
    let identity = auth_identity_body(&state).await.unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&identity).unwrap()["permissions"],
        serde_json::json!(["equipment.operate"])
    );
    let (_, held) = session_permissions(&state).await.unwrap().unwrap();
    assert!(held.has(&operate));
    // Unregistered key: never held.
    assert!(matches!(
        require_permission(&state, &perm("not.registered"), "equipment").await,
        Err(BantoError::Forbidden)
    ));

    // Revoked by the admin while the viewer's session lives on: the next
    // command is refused, the session itself stays.
    state
        .users
        .set_permissions(op.id, &[], None, "admin")
        .await
        .unwrap();
    assert!(matches!(
        require_permission(&state, &operate, "equipment").await,
        Err(BantoError::Forbidden)
    ));
    assert!(current_session(&state).await.unwrap().is_some());

    // No session: Unauthorized, not audited.
    state.set_session_for_test(None);
    assert!(matches!(
        require_permission(&state, &operate, "equipment").await,
        Err(BantoError::Unauthorized)
    ));

    let rows = state.audit.list(ListParams::default()).await.unwrap().rows;
    let denied: Vec<_> = rows
        .iter()
        .filter(|r| r.action == "denied" && r.resource == "equipment")
        .map(|r| {
            (
                r.actor_username.clone().unwrap(),
                r.origin.clone(),
                r.detail.clone(),
            )
        })
        .collect();
    assert_eq!(denied.len(), 3, "{denied:?}");
    assert!(denied
        .iter()
        .all(|(_, origin, detail)| origin == "tauri" && detail.is_none()));
    let updates: Vec<serde_json::Value> = rows
        .iter()
        .filter(|r| r.action == "update" && r.resource == "users")
        .map(|r| serde_json::from_str(r.detail.as_deref().unwrap()).unwrap())
        .collect();
    assert_eq!(updates.len(), 1, "the rejected updates left no row");
    assert!(updates[0]["changes"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!({
            "field": "permissions", "added": ["equipment.operate"], "removed": []
        })));
}

/// `permissions_catalog` is admin-only, like REST's `GET /api/permissions`;
/// the template's own catalog is empty.
#[tokio::test]
async fn permissions_catalog_is_admin_only() {
    assert!(admin_template_core::permission_catalog().is_empty());
    let (state, _op) = permission_app_state().await;
    let entries = permissions_catalog_body(&state).await.unwrap();
    assert_eq!(
        entries.iter().map(|e| e.key.as_str()).collect::<Vec<_>>(),
        ["equipment.operate", "alarm.ack"]
    );
    desktop_login(&state, "op").await;
    assert!(matches!(
        permissions_catalog_body(&state).await,
        Err(BantoError::Forbidden)
    ));
}

/// Auth-disabled mode (owner decision §8-4): no permission by default;
/// `auth.disabled_permissions` gives the synthetic session the registered
/// ones, read per command.
#[tokio::test]
async fn the_auth_disabled_session_holds_only_the_configured_permissions() {
    let (state, _op) = permission_app_state().await;
    state
        .settings
        .set_auth_config(&AuthSettings {
            disabled: true,
            disabled_role: Role::Viewer,
            ..AuthSettings::default()
        })
        .await
        .unwrap();
    state.set_session_for_test(Some(DesktopSession::AuthDisabledLocal(local_identity(
        Role::Viewer,
    ))));
    let ack = perm("alarm.ack");
    assert!(matches!(
        require_permission(&state, &ack, "alarm").await,
        Err(BantoError::Forbidden)
    ));
    state
        .settings
        .set_auth_disabled_permissions(&["alarm.ack".to_string()], state.users.permission_catalog())
        .await
        .unwrap();
    let me = require_permission(&state, &ack, "alarm").await.unwrap();
    assert_eq!(me.id, LOCAL_SESSION_ID);
    let identity = auth_identity_body(&state).await.unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&identity).unwrap()["permissions"],
        serde_json::json!(["alarm.ack"])
    );
}

/// Settings-change audit details of `state`, oldest first.
async fn settings_change_details(state: &AppState) -> Vec<serde_json::Value> {
    let rows = state.audit.list(ListParams::default()).await.unwrap().rows;
    rows.iter()
        .filter(|r| r.action == "settings_change" && r.resource == "settings")
        .map(|r| serde_json::from_str(r.detail.as_deref().unwrap()).unwrap())
        .collect()
}

/// Issue #697 PR-2b: `auth_config_apply` carries the auth-disabled mode's
/// permissions. They are saved with the role (one decision under
/// `auth_config_lock`), the answer carries them (`disabledPermissions`),
/// the synthetic session holds them on its next command, the audit
/// detail gets the `{ added, removed }` diff, and the slot's `seq`
/// advances (the webview re-reads the session's `permissions`).
#[tokio::test]
async fn auth_config_apply_saves_the_modes_permissions_with_a_diff_audit() {
    let (state, _op) = permission_app_state().await;
    let ack = perm("alarm.ack");

    let view = auth_config_apply_with_permissions_body(
        &state,
        true,
        "viewer",
        Some(&["alarm.ack".to_string()]),
    )
    .await
    .unwrap();
    let wire = serde_json::to_value(&view).unwrap();
    assert_eq!(wire["disabled"], true);
    assert_eq!(wire["disabledRole"], "viewer");
    assert_eq!(
        wire["disabledPermissions"],
        serde_json::json!(["alarm.ack"])
    );
    // The synthetic session (now installed) holds it.
    assert!(require_permission(&state, &ack, "alarm").await.is_ok());
    let seq_after_grant = read_slot(&state).1;

    // Omitted = unchanged (a client that does not know the field), and
    // the unchanged permissions do not advance `seq` on their own.
    let view = auth_config_apply_with_permissions_body(&state, true, "viewer", None)
        .await
        .unwrap();
    assert_eq!(view.disabled_permissions, ["alarm.ack"]);
    assert_eq!(read_slot(&state).1, seq_after_grant);
    // The same set again: no diff, no `seq` change.
    auth_config_apply_with_permissions_body(
        &state,
        true,
        "viewer",
        Some(&["alarm.ack".to_string()]),
    )
    .await
    .unwrap();
    assert_eq!(read_slot(&state).1, seq_after_grant);

    // Swap one for another: the mode and role stay, `seq` advances.
    auth_config_apply_with_permissions_body(
        &state,
        true,
        "viewer",
        Some(&["equipment.operate".to_string()]),
    )
    .await
    .unwrap();
    assert!(read_slot(&state).1 > seq_after_grant);
    assert!(matches!(
        require_permission(&state, &ack, "alarm").await,
        Err(BantoError::Forbidden)
    ));
    // Clearing is `Some([])`.
    let view = auth_config_apply_with_permissions_body(&state, true, "viewer", Some(&[]))
        .await
        .unwrap();
    assert!(view.disabled_permissions.is_empty());

    let details = settings_change_details(&state).await;
    assert_eq!(details.len(), 5, "{details:?}");
    assert_eq!(
        details[0],
        serde_json::json!({
            "authDisabled": true,
            "authDisabledPermissions": { "added": ["alarm.ack"], "removed": [] }
        })
    );
    // No change, no `authDisabledPermissions`.
    assert_eq!(details[1], serde_json::json!({ "authDisabled": true }));
    assert_eq!(details[2], serde_json::json!({ "authDisabled": true }));
    assert_eq!(
        details[3]["authDisabledPermissions"],
        serde_json::json!({ "added": ["equipment.operate"], "removed": ["alarm.ack"] })
    );
    assert_eq!(
        details[4]["authDisabledPermissions"],
        serde_json::json!({ "added": [], "removed": ["equipment.operate"] })
    );
}

/// PR #703 cross-review P1: mode, role and permissions are ONE save, and
/// the session is re-bound right after it with no `.await` in between.
/// While the apply is held right after that save: the store already has
/// the mode AND the permissions together (never one without the other),
/// the slot is still the old one (the rebind has not happened), and a
/// concurrent resolve settles against the stored state; once released the
/// session holds the permission and `seq` has advanced.
#[tokio::test]
async fn apply_with_permissions_is_one_save_then_rebinds_without_a_gap() {
    let (mut state, _op) = permission_app_state().await;
    let ack = perm("alarm.ack");
    let mut hold = hold_after_save(&mut state);
    let seq_before = read_slot(&state).1;

    let wanted = ["alarm.ack".to_string()];
    let apply = auth_config_apply_with_permissions_body(&state, true, "viewer", Some(&wanted));
    tokio::pin!(apply);
    run_until_held!(apply, hold);

    // One transaction: both are stored, or (before the save) neither.
    assert!(state.settings.auth_config().await.unwrap().disabled);
    assert_eq!(
        state
            .settings
            .auth_disabled_permissions()
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(read_slot(&state).1, seq_before, "not re-bound yet");

    hold.release.send(()).unwrap();
    let view = apply.await.expect("apply");
    assert_eq!(view.disabled_permissions, ["alarm.ack"]);
    assert!(read_slot(&state).1 > seq_before);
    assert!(is_local(&read_slot(&state).0));
    assert!(require_permission(&state, &ack, "alarm").await.is_ok());
}

/// PR #703 review (P2): the mode and the permissions are saved together,
/// so a failed save leaves the stored permissions as they were (the
/// injected save is the production one, made to fail).
#[tokio::test]
async fn failed_save_leaves_the_modes_permissions_unchanged() {
    let (mut state, _op) = permission_app_state().await;
    auth_config_apply_with_permissions_body(
        &state,
        true,
        "viewer",
        Some(&["alarm.ack".to_string()]),
    )
    .await
    .unwrap();
    state.auth_io.save_auth_config = Arc::new(|_config, _permissions| {
        Box::pin(async { Err(BantoError::Storage("disk full (test)".to_string())) })
    });
    let err = auth_config_apply_with_permissions_body(
        &state,
        true,
        "viewer",
        Some(&["equipment.operate".to_string()]),
    )
    .await
    .unwrap_err();
    assert!(matches!(err, BantoError::Storage(_)), "{err:?}");
    let stored = state.settings.auth_disabled_permissions().await.unwrap();
    assert_eq!(
        stored.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["alarm.ack"]
    );
}

/// An unregistered or malformed key is `validation` on `permissions`
/// with nothing written (mode, role, permissions, audit); a non-admin
/// account session is `Forbidden` before the catalog is consulted; the
/// template's empty catalog refuses any key but accepts `[]`.
#[tokio::test]
async fn auth_config_apply_refuses_unregistered_permissions_and_non_admins() {
    let (state, _op) = permission_app_state().await;
    for bad in ["nope.unknown", "Not A Key", ""] {
        let err = auth_config_apply_with_permissions_body(
            &state,
            true,
            "viewer",
            Some(&["alarm.ack".to_string(), bad.to_string()]),
        )
        .await
        .unwrap_err();
        match err {
            BantoError::Validation { field_errors } => {
                assert_eq!(field_errors[0].field, "permissions", "{bad}")
            }
            other => panic!("expected validation for {bad:?}, got {other:?}"),
        }
    }
    assert!(!state.settings.auth_config().await.unwrap().disabled);
    assert!(state
        .settings
        .auth_disabled_permissions()
        .await
        .unwrap()
        .is_empty());
    assert!(settings_change_details(&state).await.is_empty());

    // A viewer account (mode off) cannot, whatever it asks for.
    desktop_login(&state, "op").await;
    assert!(matches!(
        auth_config_apply_with_permissions_body(
            &state,
            false,
            "admin",
            Some(&["alarm.ack".to_string()])
        )
        .await,
        Err(BantoError::Forbidden)
    ));

    // The template: empty catalog.
    let state = admin_app_state().await;
    assert!(auth_config_apply_with_permissions_body(
        &state,
        true,
        "viewer",
        Some(&["alarm.ack".to_string()])
    )
    .await
    .is_err());
    let view = auth_config_apply_with_permissions_body(&state, true, "viewer", Some(&[]))
        .await
        .unwrap();
    assert!(view.disabled_permissions.is_empty());
}

/// The saved list is read back by `auth_config_get`'s view without the
/// keys the app no longer registers (they are not held, plan §4).
#[tokio::test]
async fn auth_disabled_permissions_view_hides_unregistered_leftovers() {
    let (state, _op) = permission_app_state().await;
    state
        .settings
        .set("auth.disabled_permissions", "alarm.ack,old.gone")
        .await
        .unwrap();
    assert_eq!(
        auth_disabled_permissions_view(&state).await.unwrap(),
        ["alarm.ack"]
    );
    let wire = serde_json::to_value(AuthSettingsView {
        settings: AuthSettings::default(),
        disabled_permissions: vec!["alarm.ack".to_string()],
        has_admin_account: true,
    })
    .unwrap();
    assert_eq!(wire["disabled"], false);
    assert_eq!(wire["hasAdminAccount"], true);
    assert_eq!(wire["disabledRole"], "admin");
    assert_eq!(
        wire["disabledPermissions"],
        serde_json::json!(["alarm.ack"])
    );
}
// [scaffold:line-items] begin
// --- quotes: the line-items sample (Issue #1360) ---
//
// The Tauri half of the two-path symmetry (conventions section 1); the REST
// half is in `core/src/rest/quotes/tests.rs`. The helpers are these tests'
// own: `app_state_as` goes away with the items screens (scaffold).

/// An `AppState` whose session is a fresh account of `role`.
async fn quotes_state_as(role: Role) -> AppState {
    let state = app_state().await;
    let user = state
        .users
        .create_user("actor", "password123", "Actor", role)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
    state
}

/// The payload as the frontend sends it (`values` of `quotes_create` /
/// `quotes_update`), with `patch`'s keys on top.
fn quotes_input(patch: serde_json::Value) -> admin_template_core::quotes::QuoteInput {
    let mut body = serde_json::json!({
        "title": "A 社 12 月分",
        "customer": "A 社",
        "issuedOn": "2031-02-03",
        "lines": [
            { "description": "部品 A", "quantity": 2, "unitPrice": 1500 },
            { "description": "送料", "quantity": 1, "unitPrice": 800 },
        ],
    });
    for (key, value) in patch.as_object().expect("patch") {
        body[key] = value.clone();
    }
    serde_json::from_value(body).expect("QuoteInput")
}

/// `(action, result, origin)` of every `quotes` audit entry, oldest first.
async fn quotes_audit_entries(state: &AppState) -> Vec<(String, String, String)> {
    quotes_audit_rows(state)
        .await
        .into_iter()
        .map(|row| (row.action, row.result, row.origin))
        .collect()
}

async fn quotes_audit_rows(state: &AppState) -> Vec<admin_template_core::audit::AuditLogEntry> {
    let mut rows = state
        .audit
        .list(banto_core::ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.sort_by_key(|row| row.id);
    rows.into_iter()
        .filter(|row| row.resource == "quotes")
        .collect()
}

/// The field a `Validation` names first.
fn quotes_refused_field(result: Result<impl std::fmt::Debug, BantoError>) -> String {
    match result {
        Err(BantoError::Validation { field_errors }) => field_errors[0].field.clone(),
        other => panic!("expected Validation, got {other:?}"),
    }
}

#[tokio::test]
async fn quotes_without_a_session_is_unauthorized_and_not_audited() {
    let state = app_state().await;
    let result = quotes_create_body(&state, quotes_input(serde_json::json!({}))).await;
    assert!(
        matches!(result, Err(BantoError::Unauthorized)),
        "{result:?}"
    );
    assert!(quotes_audit_entries(&state).await.is_empty());
}

#[tokio::test]
async fn quotes_viewer_writes_are_forbidden_and_recorded_as_denied() {
    let state = quotes_state_as(Role::Viewer).await;
    let seeded = state
        .resources
        .quotes
        .create(quotes_input(serde_json::json!({})))
        .await
        .expect("seed");

    let result = quotes_create_body(&state, quotes_input(serde_json::json!({}))).await;
    assert!(matches!(result, Err(BantoError::Forbidden)), "{result:?}");
    let result = quotes_update_body(
        &state,
        seeded.id,
        quotes_input(serde_json::json!({ "version": 1, "lines": [] })),
    )
    .await;
    assert!(matches!(result, Err(BantoError::Forbidden)), "{result:?}");
    let result = quotes_delete_body(&state, seeded.id, Some(1)).await;
    assert!(matches!(result, Err(BantoError::Forbidden)), "{result:?}");

    assert_eq!(
        state.resources.quotes.get(seeded.id).await.expect("get"),
        seeded,
        "the quote and its lines must remain"
    );
    let denied = (
        "denied".to_string(),
        "denied".to_string(),
        "tauri".to_string(),
    );
    assert_eq!(
        quotes_audit_entries(&state).await,
        vec![denied.clone(), denied.clone(), denied]
    );
}

/// An account that must change its password first is refused by every write
/// (conventions section 6), whatever its role, and nothing is audited. The
/// reads are checked from the source by
/// `a_pending_password_change_is_refused_by_every_command_but_the_named_ones`,
/// which looks for this test by its name.
#[tokio::test]
async fn a_pending_password_change_is_refused_by_the_quotes_commands() {
    let state = app_state().await;
    login_as_marked_admin(&state).await;
    let result = quotes_create_body(&state, quotes_input(serde_json::json!({}))).await;
    assert!(matches!(result, Err(BantoError::Forbidden)), "{result:?}");
    let result =
        quotes_update_body(&state, 1, quotes_input(serde_json::json!({ "version": 1 }))).await;
    assert!(matches!(result, Err(BantoError::Forbidden)), "{result:?}");
    let result = quotes_delete_body(&state, 1, Some(1)).await;
    assert!(matches!(result, Err(BantoError::Forbidden)), "{result:?}");
    assert!(quotes_audit_entries(&state).await.is_empty());
}

#[tokio::test]
async fn quotes_editor_saves_are_recorded_once_each_with_the_line_changes() {
    let state = quotes_state_as(Role::Editor).await;
    let created = quotes_create_body(&state, quotes_input(serde_json::json!({ "total": 1 })))
        .await
        .expect("create");
    assert_eq!((created.version, created.total), (1, 3800));
    let (part, shipping) = (created.lines[0].id, created.lines[1].id);

    // 送料 goes, 部品 A changes and moves down, one line is new.
    let updated = quotes_update_body(
        &state,
        created.id,
        quotes_input(serde_json::json!({
            "version": 1,
            "total": 1,
            "lines": [
                { "description": "値引き", "quantity": 1, "unitPrice": 0 },
                { "id": part, "description": "部品 A", "quantity": 3, "unitPrice": 1500 },
            ],
        })),
    )
    .await
    .expect("update");
    assert_eq!((updated.version, updated.total), (2, 4500));
    assert_eq!(updated.lines[1].id, part);
    let added = updated.lines[0].id;
    assert_eq!(
        state.resources.quotes.get(created.id).await.expect("get"),
        updated
    );
    quotes_delete_body(&state, created.id, Some(updated.version))
        .await
        .expect("delete");
    assert!(state.resources.quotes.get(created.id).await.is_err());

    let expected: Vec<(String, String, String)> = ["create", "update", "delete"]
        .into_iter()
        .map(|action| (action.to_string(), "ok".to_string(), "tauri".to_string()))
        .collect();
    assert_eq!(quotes_audit_entries(&state).await, expected);

    // The same detail as REST's (`quote_*_detail`): header changes, then the
    // lines by id.
    let rows = quotes_audit_rows(&state).await;
    let fields = |row: &admin_template_core::audit::AuditLogEntry| -> Vec<String> {
        let detail: serde_json::Value =
            serde_json::from_str(row.detail.as_deref().expect("detail")).expect("detail json");
        detail["changes"]
            .as_array()
            .expect("changes")
            .iter()
            .map(|change| change["field"].as_str().expect("field").to_string())
            .collect()
    };
    let mut update_fields = fields(&rows[1]);
    update_fields.sort();
    let mut expected_fields = vec![
        "total".to_string(),
        format!("/lines/{part}/position"),
        format!("/lines/{part}/quantity"),
        format!("/lines/{shipping}"),
        format!("/lines/{added}"),
    ];
    expected_fields.sort();
    assert_eq!(update_fields, expected_fields);
    assert_eq!(fields(&rows[0]).len(), 4 + 2);
    assert_eq!(fields(&rows[2]).len(), 4 + 2);
}

#[tokio::test]
async fn quotes_stale_version_conflicts_with_the_lines_and_without_an_audit_entry() {
    let state = quotes_state_as(Role::Editor).await;
    let created = quotes_create_body(&state, quotes_input(serde_json::json!({})))
        .await
        .expect("create");
    let as_stored = serde_json::to_value(&created).expect("quote");

    let result = quotes_update_body(
        &state,
        created.id,
        quotes_input(serde_json::json!({ "version": 2, "lines": [] })),
    )
    .await;
    match result {
        Err(BantoError::Conflict { current, .. }) => {
            let current = current.expect("current");
            assert_eq!(current, as_stored);
            assert_eq!(current["lines"].as_array().expect("lines").len(), 2);
        }
        other => panic!("expected Conflict, got {other:?}"),
    }
    let result = quotes_delete_body(&state, created.id, Some(2)).await;
    assert!(
        matches!(result, Err(BantoError::Conflict { .. })),
        "{result:?}"
    );

    assert_eq!(
        state.resources.quotes.get(created.id).await.expect("get"),
        created
    );
    let actions: Vec<String> = quotes_audit_entries(&state)
        .await
        .into_iter()
        .map(|entry| entry.0)
        .collect();
    assert_eq!(actions, vec!["create".to_string()]);
}

/// No `version` (absent or `null`), `lines: null`, a line of another quote, a
/// value out of range: each is refused with the error REST answers, and the
/// parent, the lines, `total`, the version and the audit log stay as they were.
#[tokio::test]
async fn quotes_requests_without_a_version_or_with_bad_lines_change_nothing() {
    let state = quotes_state_as(Role::Editor).await;
    let created = quotes_create_body(&state, quotes_input(serde_json::json!({})))
        .await
        .expect("create");
    let other = quotes_create_body(&state, quotes_input(serde_json::json!({})))
        .await
        .expect("create");
    let changed = |patch: serde_json::Value| {
        let mut input = quotes_input(patch);
        input.title = "変えた題".to_string();
        input
    };

    for (patch, field) in [
        (serde_json::json!({}), "version"),
        (serde_json::json!({ "version": null }), "version"),
        (
            serde_json::json!({ "version": null, "lines": [] }),
            "version",
        ),
        (serde_json::json!({ "version": 1, "lines": null }), "lines"),
        (
            serde_json::json!({ "version": 1, "lines": [
                { "id": other.lines[0].id, "description": "他の親の行", "quantity": 1, "unitPrice": 1 },
            ] }),
            "lines",
        ),
        (
            serde_json::json!({ "version": 1, "lines": [
                { "description": "ok", "quantity": 1, "unitPrice": 1 },
                { "description": "多すぎ", "quantity": 10000, "unitPrice": 1 },
            ] }),
            "lines.1.quantity",
        ),
    ] {
        let result = quotes_update_body(&state, created.id, changed(patch.clone())).await;
        assert_eq!(quotes_refused_field(result), field, "{patch}");
    }
    let result = quotes_create_body(&state, changed(serde_json::json!({ "lines": null }))).await;
    assert_eq!(quotes_refused_field(result), "lines");
    let result = quotes_delete_body(&state, created.id, None).await;
    assert_eq!(quotes_refused_field(result), "version");

    assert_eq!(
        state.resources.quotes.get(created.id).await.expect("get"),
        created
    );
    let total = state
        .resources
        .quotes
        .list(banto_core::ListParams::default())
        .await
        .expect("list")
        .total_count;
    assert_eq!(total, 2, "the refused create left no row");
    let actions: Vec<String> = quotes_audit_entries(&state)
        .await
        .into_iter()
        .map(|entry| entry.0)
        .collect();
    assert_eq!(actions, vec!["create".to_string(), "create".to_string()]);
}

/// A quote without lines: the save's answer and the conflict's `current`
/// say `lines: []` and `total: 0`.
#[tokio::test]
async fn quotes_without_lines_answer_an_empty_list_and_total_zero() {
    let state = quotes_state_as(Role::Editor).await;
    let created = quotes_create_body(
        &state,
        serde_json::from_value(serde_json::json!({ "title": "空の見積" })).expect("QuoteInput"),
    )
    .await
    .expect("create");
    assert_eq!((created.lines.len(), created.total), (0, 0));
    let updated = quotes_update_body(
        &state,
        created.id,
        serde_json::from_value(serde_json::json!({ "title": "空の見積 2", "version": 1 }))
            .expect("QuoteInput"),
    )
    .await
    .expect("update");
    assert_eq!((updated.lines.len(), updated.total), (0, 0));
    let result = quotes_delete_body(&state, created.id, Some(1)).await;
    match result {
        Err(BantoError::Conflict { current, .. }) => {
            let current = current.expect("current");
            assert_eq!(current["lines"], serde_json::json!([]));
            assert_eq!(current["total"], 0);
        }
        other => panic!("expected Conflict, got {other:?}"),
    }
}
// [scaffold:line-items] end

// `pnpm banto add resource` writes each new resource's command tests
// above this line (denied + audited, the Tauri half of conventions
// section 1).
// [banto:add-resource:tauri-tests]

// --- ADR-0034 §3: the audit actor (C2) ---------------------------------------

/// An [`AppState`] signed in as the account `actor` with `role`. (Not
/// `app_state_as`: that helper lives in the items block, which a scaffold
/// preset cuts.)
async fn state_signed_in_as(role: Role) -> AppState {
    let state = app_state().await;
    let user = state
        .users
        .create_user("actor", "password123", "操作者", role)
        .await
        .expect("create_user");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
    state
}

/// `(actor_username, actor_id, actor_role, actor_kind, action, result)` of
/// every audit row, oldest first.
async fn actor_rows(
    state: &AppState,
) -> Vec<(
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
    String,
    String,
)> {
    let mut rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    rows.sort_by_key(|row| row.id);
    rows.into_iter()
        .map(|row| {
            (
                row.actor_username,
                row.actor_id,
                row.actor_role,
                row.actor_kind,
                row.action,
                row.result,
            )
        })
        .collect()
}

/// The no-login session is audited as the built-in `admin` - success and
/// denial alike - with the built-in row's id, the MODE's role (a viewer stays
/// `viewer`) and `actor_kind` `local`; an account session is itself. And it
/// is the same actor REST gives a grant session carrying the mark
/// (`GrantSpec::audit_as_builtin_admin`): both go through
/// `AuditActor::attribute` (conventions §1). Only `actor_kind` tells the two
/// channels apart.
#[tokio::test]
async fn the_no_login_session_is_audited_as_the_builtin_admin_like_a_marked_grant() {
    let state = app_state().await;
    let builtin = Some(state.builtin_admin_id);

    // Viewer mode: an admin-only command is refused, and the refusal is the
    // built-in admin's, with the session's real role.
    start_in_no_login_mode(&state, Role::Viewer).await;
    let err = login_notice_set_body(&state, "x").await.unwrap_err();
    assert!(matches!(err, BantoError::Forbidden), "{err:?}");
    let rows = actor_rows(&state).await;
    let denied = rows.iter().find(|row| row.4 == "denied").expect("denied");
    assert_eq!(
        (
            denied.0.as_deref(),
            denied.1,
            denied.2.as_deref(),
            denied.3.as_deref()
        ),
        (Some("admin"), builtin, Some("viewer"), Some("local"))
    );

    // What REST records for a marked grant with the same role.
    let mut spec = banto_server::GrantSpec::new(
        GrantKind::new("commissioning").unwrap(),
        banto_server::Identity {
            id: "commissioning".to_string(),
            name: "commissioning".to_string(),
            role: "viewer".to_string(),
            account_id: None,
        },
        Arc::new(|| Box::pin(async { Ok(true) })),
    );
    spec.audit_as_builtin_admin = true;
    let token = state
        .rest_auth
        .issue_grant_token(&spec, state.rest_auth.grant_generation(&spec.kind))
        .expect("grant token");
    let session = state
        .rest_auth
        .authenticate(&token)
        .await
        .unwrap()
        .expect("grant session");
    let rest = state.rest_auth.audit_actor(&session);
    assert_eq!(
        (rest.username.as_str(), rest.id, rest.role.as_str()),
        (
            denied.0.as_deref().unwrap(),
            denied.1,
            denied.2.as_deref().unwrap()
        )
    );
    assert_eq!(rest.kind, "grant:commissioning");

    // Admin mode: a write succeeds and is the built-in admin's too.
    auth_config_apply_body(&state, true, "admin")
        .await
        .expect("switch the mode's role");
    login_notice_set_body(&state, "お知らせ")
        .await
        .expect("admin mode may write");
    let rows = actor_rows(&state).await;
    let change = rows
        .iter()
        .rev()
        .find(|row| row.4 == "settings_change")
        .expect("settings_change");
    assert_eq!(
        (
            change.0.as_deref(),
            change.1,
            change.2.as_deref(),
            change.3.as_deref()
        ),
        (Some("admin"), builtin, Some("admin"), Some("local"))
    );
    assert!(
        rows.iter().all(|row| row.0.as_deref() != Some("local")),
        "nothing is attributed to the session's own label any more: {rows:?}"
    );

    // The attribution is the audit log's only: the session itself, and the
    // owner of its UI settings, stay `local`.
    let answer = resolve_body(&state).await.expect("resolve");
    assert_eq!(answer.kind, Some("local"));
    assert_eq!(answer.identity.expect("active").id, "local");
}

/// An account session is audited as itself: its username, its `users.id`,
/// `actor_kind` `account` - for a success and for a denial.
#[tokio::test]
async fn an_account_session_is_audited_with_its_row_id() {
    let state = state_signed_in_as(Role::Viewer).await;
    let account = state
        .users
        .get_by_username("actor")
        .await
        .unwrap()
        .expect("account");
    let err = login_notice_set_body(&state, "x").await.unwrap_err();
    assert!(matches!(err, BantoError::Forbidden), "{err:?}");
    let rows = actor_rows(&state).await;
    assert_eq!(
        rows,
        vec![(
            Some("actor".to_string()),
            Some(account.id),
            Some("viewer".to_string()),
            Some("account".to_string()),
            "denied".to_string(),
            "denied".to_string(),
        )]
    );
}

/// ADR-0042 §8 (Issue #1195 stage B4), the desktop twin of REST's
/// `the_audit_actor_carries_the_account_uid_and_no_grant_has_one`: an account
/// session's row carries `actor_uid` = its `users.account_uid`; the no-login
/// session - audited as the built-in `admin`, which has no `account_uid` -
/// has none.
#[tokio::test]
async fn actor_uid_is_the_account_s_uid_and_the_no_login_session_has_none() {
    async fn denied_uid(state: &AppState) -> Option<String> {
        let err = login_notice_set_body(state, "x").await.unwrap_err();
        assert!(matches!(err, BantoError::Forbidden), "{err:?}");
        let rows = state
            .audit
            .list(ListParams::default())
            .await
            .expect("audit list")
            .rows;
        let denied = rows
            .iter()
            .find(|row| row.action == "denied")
            .expect("the denial is audited");
        denied.actor_uid.clone()
    }

    let state = state_signed_in_as(Role::Viewer).await;
    let account = state
        .users
        .get_by_username("actor")
        .await
        .unwrap()
        .expect("account");
    assert!(account.account_uid.is_some());
    assert_eq!(denied_uid(&state).await, account.account_uid);

    let state = app_state().await;
    start_in_no_login_mode(&state, Role::Viewer).await;
    assert_eq!(denied_uid(&state).await, None);
}

/// ADR-0034 §2/§4 on the desktop path (the REST twin is
/// `the_builtin_row_and_reserved_names_are_protected_over_rest`): the
/// built-in row cannot be updated, re-keyed or deleted, an account cannot
/// take a reserved name - and none of the refusals leaves a success row.
#[tokio::test]
async fn the_builtin_row_and_reserved_names_are_protected_on_the_desktop() {
    let state = state_signed_in_as(Role::Admin).await;
    let builtin = state.builtin_admin_id;

    // The same explicit refusal REST answers with a 403.
    let refusals = [
        users_update_body(&state, builtin, "renamed", Role::Viewer, None, None)
            .await
            .map(|_| ()),
        users_reset_password_body(&state, builtin, "password123", false).await,
        users_delete_body(&state, builtin, None).await,
    ];
    for refusal in refusals {
        assert!(matches!(refusal, Err(BantoError::Forbidden)), "{refusal:?}");
    }
    for name in ["admin", "Admin", "public", "PUBLIC"] {
        let err = users_create_body(&state, name, "password123", "x", Role::Viewer, false)
            .await
            .unwrap_err();
        assert!(
            matches!(err, BantoError::Validation { .. }),
            "{name}: {err:?}"
        );
    }

    // The row is as the migration left it, and it still cannot log in.
    let listed = list_users_with_permissions(&state.users).await.unwrap();
    let row = listed
        .iter()
        .find(|row| row.user.id == builtin)
        .expect("the built-in row is listed");
    assert_eq!(
        (row.user.username.as_str(), row.user.role),
        ("admin", Role::Admin)
    );
    assert!(state
        .users
        .verify("admin", "password123")
        .await
        .unwrap()
        .is_none());
    let rows = actor_rows(&state).await;
    assert!(rows.is_empty(), "a refused write records nothing: {rows:?}");
}

// --- ADR-0034 §6: the embedded server's account sessions follow the auth
// mode, serialized with the switch ------------------------------------------
//
// The webview path was already serialized by the slot's `seq` and
// `auth_config_lock` (S-94/S-95/S-99 above). These are the same promises for
// the LAN path: `auth_config_apply` switches `rest_auth`'s mode in the step
// that follows its save, so a LAN login or a LAN request that started in the
// old mode cannot issue or use a token after the apply has returned.

/// A `rest_auth` over `state`'s accounts (the production verifier and
/// lookup) whose credential check and account lookup each pass through a
/// gate. A gate holds its first caller once armed; unarmed, it lets
/// everything through.
fn gated_rest_auth(state: &AppState) -> (AuthState, GateSlot, GateSlot) {
    use banto_server::routes::{audited_credential_verifier, user_session_lookup};
    use banto_server::SessionValidation;

    let verify_gate: GateSlot = Arc::new(Mutex::new(None));
    let lookup_gate: GateSlot = Arc::new(Mutex::new(None));
    let verify = Arc::new(audited_credential_verifier(
        state.users.clone(),
        state.audit.clone(),
    ));
    let lookup = Arc::new(user_session_lookup(state.users.clone()));
    let (held_verify, held_lookup) = (verify_gate.clone(), lookup_gate.clone());
    let auth = AuthState::new(
        move |username: String, password: String| {
            let (gate, verify) = (held_verify.clone(), verify.clone());
            Box::pin(async move {
                pass_gate(&gate).await;
                verify(username, password).await
            })
        },
        SessionValidation::lookup(move |username: String| {
            let (gate, lookup) = (held_lookup.clone(), lookup.clone());
            Box::pin(async move {
                pass_gate(&gate).await;
                lookup(username).await
            })
        }),
    )
    .with_builtin_admin_id(state.builtin_admin_id);
    (auth, verify_gate, lookup_gate)
}

/// Arm `slot`: its next caller is held until the returned [`Hold`] releases.
fn arm(slot: &GateSlot) -> Hold {
    let (armed, hold) = gate();
    *slot.lock().unwrap() = armed.lock().unwrap().take();
    hold
}

/// Turning the mode on revokes every LAN account session in the same apply
/// and the embedded server refuses account logins while it is on (the REST
/// twin of S-95); turning it off advances the generation again, so the old
/// tokens stay dead and a new login works. The 閲覧公開 grant is untouched.
/// The count is in the `settings_change` detail.
#[tokio::test]
async fn adr0034_apply_switches_the_lan_auth_mode_and_revokes_lan_account_sessions() {
    let state = app_state().await;
    seed_revocation_accounts(&state).await;
    desktop_login(&state, "operator").await;
    let operator = rest_token(&state, "operator", false).await;
    let bystander = rest_token(&state, "bystander", true).await;
    let spec = GrantSpec::public_viewer(state.settings.clone());
    let grant = state
        .rest_auth
        .issue_grant_token(&spec, state.rest_auth.grant_generation(&spec.kind))
        .expect("issued");
    assert_eq!(state.rest_auth.auth_mode(), AuthMode::LoginRequired);

    auth_config_apply_body(&state, true, "admin")
        .await
        .expect("apply true");

    assert_eq!(state.rest_auth.auth_mode(), AuthMode::NoLogin);
    for token in [&operator, &bystander] {
        assert!(state.rest_auth.authenticate(token).await.unwrap().is_none());
    }
    assert!(state
        .rest_auth
        .authenticate(&grant)
        .await
        .unwrap()
        .is_some());
    let logins = audit_action_count(&state, "login").await;
    assert!(matches!(
        state
            .rest_auth
            .login_rate_limited(None, "operator", REVOCATION_PASSWORD, false)
            .await,
        LoginOutcome::LoginDisabled
    ));
    assert_eq!(
        audit_action_count(&state, "login").await,
        logins,
        "no credential was checked, so nothing is recorded (as on the desktop)"
    );
    assert_eq!(
        settings_change_details(&state).await.last().unwrap(),
        &serde_json::json!({ "authDisabled": true, "revokedSessions": 2 })
    );

    // Lock down again (the mode's own escape hatch authorizes it).
    auth_config_apply_body(&state, false, "admin")
        .await
        .expect("apply false");

    assert_eq!(state.rest_auth.auth_mode(), AuthMode::LoginRequired);
    for token in [&operator, &bystander] {
        assert!(state.rest_auth.authenticate(token).await.unwrap().is_none());
    }
    assert!(state
        .rest_auth
        .authenticate(&grant)
        .await
        .unwrap()
        .is_some());
    let again = rest_token(&state, "operator", false).await;
    assert!(state
        .rest_auth
        .authenticate(&again)
        .await
        .unwrap()
        .is_some());
    assert_eq!(
        settings_change_details(&state).await.last().unwrap(),
        &serde_json::json!({ "authDisabled": false }),
        "nothing was revoked: no count"
    );
}

/// A LAN login passed its entry check and is verifying the password; an
/// apply(true) completes meanwhile. The resumed check is right about the
/// credentials and still issues nothing.
#[tokio::test]
async fn adr0034_a_lan_login_overtaken_by_apply_true_issues_no_token() {
    let mut state = app_state().await;
    seed_revocation_accounts(&state).await;
    desktop_login(&state, "operator").await;
    let (rest_auth, verify_gate, _) = gated_rest_auth(&state);
    state.rest_auth = rest_auth;
    let mut hold = arm(&verify_gate);

    let login = state
        .rest_auth
        .login_rate_limited(None, "target", REVOCATION_PASSWORD, false);
    tokio::pin!(login);
    run_until_held!(login, hold);

    auth_config_apply_body(&state, true, "admin")
        .await
        .expect("apply true");
    hold.release.send(()).unwrap();

    assert!(matches!(login.await, LoginOutcome::LoginDisabled));
    assert_eq!(state.rest_auth.session_count(), 0);
}

/// The same login overtaken by a full round trip (on, then off again): the
/// mode is login-required when the check resumes, but the login belongs to a
/// generation that ended.
#[tokio::test]
async fn adr0034_a_lan_login_overtaken_by_apply_true_then_false_issues_no_token() {
    let mut state = app_state().await;
    seed_revocation_accounts(&state).await;
    desktop_login(&state, "operator").await;
    let (rest_auth, verify_gate, _) = gated_rest_auth(&state);
    state.rest_auth = rest_auth;
    let mut hold = arm(&verify_gate);

    let login = state
        .rest_auth
        .login_rate_limited(None, "target", REVOCATION_PASSWORD, false);
    tokio::pin!(login);
    run_until_held!(login, hold);

    auth_config_apply_body(&state, true, "admin")
        .await
        .expect("apply true");
    auth_config_apply_body(&state, false, "admin")
        .await
        .expect("apply false");
    hold.release.send(()).unwrap();

    assert!(matches!(login.await, LoginOutcome::Unavailable));
    assert_eq!(state.rest_auth.session_count(), 0);
}

/// A LAN request is being authorized (its account lookup is in flight) when
/// an apply completes; the account is unchanged, and the request is still
/// not authorized - with the mode on, and after a full round trip.
#[tokio::test]
async fn adr0034_a_lan_request_whose_lookup_is_overtaken_by_an_apply_is_not_authorized() {
    for round_trip in [false, true] {
        let mut state = app_state().await;
        seed_revocation_accounts(&state).await;
        desktop_login(&state, "operator").await;
        let (rest_auth, _, lookup_gate) = gated_rest_auth(&state);
        state.rest_auth = rest_auth;
        let token = rest_token(&state, "target", false).await;
        let mut hold = arm(&lookup_gate);

        let check = state.rest_auth.authenticate(&token);
        tokio::pin!(check);
        run_until_held!(check, hold);

        auth_config_apply_body(&state, true, "admin")
            .await
            .expect("apply true");
        if round_trip {
            auth_config_apply_body(&state, false, "admin")
                .await
                .expect("apply false");
        }
        hold.release.send(()).unwrap();

        assert!(
            check.await.unwrap().is_none(),
            "round_trip={round_trip}: authorized with a token of the ended generation"
        );
        assert!(!state.rest_auth.verify(&token));
    }
}

/// The switch follows the save with no `.await` in between: while the apply
/// is held right after its save, the LAN side is still in the old mode (the
/// stored mode is not yet observable together with a switched state), and
/// once it returns both moved.
#[tokio::test]
async fn adr0034_the_lan_auth_mode_switches_in_the_step_after_the_save() {
    let mut state = app_state().await;
    seed_revocation_accounts(&state).await;
    desktop_login(&state, "operator").await;
    let token = rest_token(&state, "operator", false).await;
    let mut hold = hold_after_save(&mut state);

    let apply = auth_config_apply_body(&state, true, "admin");
    tokio::pin!(apply);
    run_until_held!(apply, hold);
    assert!(state.settings.auth_config().await.unwrap().disabled);
    assert_eq!(state.rest_auth.auth_mode(), AuthMode::LoginRequired);

    hold.release.send(()).unwrap();
    apply.await.expect("apply");
    assert_eq!(state.rest_auth.auth_mode(), AuthMode::NoLogin);
    assert!(!state.rest_auth.verify(&token));
}

/// A failed save changed nothing, so the LAN side keeps its mode and its
/// sessions (the session follows what IS stored, S-104).
#[tokio::test]
async fn adr0034_a_failed_save_leaves_the_lan_auth_mode_and_sessions() {
    let mut state = app_state().await;
    seed_revocation_accounts(&state).await;
    desktop_login(&state, "operator").await;
    let token = rest_token(&state, "operator", false).await;
    state.auth_io.save_auth_config = Arc::new(|_, _| {
        Box::pin(async { Err(BantoError::Storage("disk full (test)".to_string())) })
    });

    let err = auth_config_apply_body(&state, true, "admin")
        .await
        .unwrap_err();

    assert!(matches!(err, BantoError::Storage(_)), "{err:?}");
    assert_eq!(state.rest_auth.auth_mode(), AuthMode::LoginRequired);
    assert!(state
        .rest_auth
        .authenticate(&token)
        .await
        .unwrap()
        .is_some());
}

/// Hold the first per-user permissions read of `state` (after the session
/// was settled); the read itself is the production one.
fn hold_permissions(state: &mut AppState) -> Hold {
    let (slot, hold) = gate();
    state.auth_io.permissions = Arc::new(move |users, settings, session| {
        let slot = slot.clone();
        Box::pin(async move {
            pass_gate(&slot).await;
            read_session_permissions(&users, &settings, &session).await
        })
    });
    hold
}

/// Cross-review of PR #862: the webview's authorization awaits twice (the
/// session check, then the permissions read). An apply that completes during
/// the second await ended the account session, so `auth_identity` must not
/// answer with it, and a permission-guarded command must not pass as it.
/// `auth_identity` (display) reads again and shows the slot as it is now;
/// the guard ends as unauthenticated.
#[tokio::test]
async fn adr0034_an_apply_during_the_permissions_read_does_not_authorize_the_ended_session() {
    let (mut state, _op) = permission_app_state().await;
    let ack = perm("alarm.ack");
    let account = auth_identity_body(&state)
        .await
        .expect("identity")
        .expect("the admin's account session");

    // `auth_identity`.
    {
        let mut hold = hold_permissions(&mut state);
        let identity = auth_identity_body(&state);
        tokio::pin!(identity);
        run_until_held!(identity, hold);
        auth_config_apply_body(&state, true, "viewer")
            .await
            .expect("apply true");
        hold.release.send(()).unwrap();
        let identity = identity
            .await
            .expect("identity")
            .expect("the local session");
        assert_ne!(identity.id, account.id, "not the ended account session");
        assert_eq!(identity.role, "viewer");
    }

    // A permission-guarded command, the other way round: the `local` session
    // (holding the permission) is being authorized when the mode is turned
    // off.
    auth_config_apply_with_permissions_body(&state, true, "viewer", Some(&[ack.to_string()]))
        .await
        .expect("give the mode the permission");
    assert!(require_permission(&state, &ack, "alarm").await.is_ok());
    let mut hold = hold_permissions(&mut state);
    let guarded = require_permission(&state, &ack, "alarm");
    tokio::pin!(guarded);
    run_until_held!(guarded, hold);
    auth_config_apply_body(&state, false, "viewer")
        .await
        .expect("apply false");
    hold.release.send(()).unwrap();
    assert!(
        matches!(guarded.await, Err(BantoError::Unauthorized)),
        "the local session ended with its mode; there is no session now"
    );
}

/// The same window for `auth_resolve`: it reports `stale` (nothing about the
/// ended session), and the next resolve answers for the slot as it is.
#[tokio::test]
async fn adr0034_a_resolve_overtaken_during_its_permissions_read_is_stale() {
    let (mut state, _op) = permission_app_state().await;
    let (_, seq_before) = read_slot(&state);
    let mut hold = hold_permissions(&mut state);

    let resolve = resolve_body(&state);
    tokio::pin!(resolve);
    run_until_held!(resolve, hold);
    auth_config_apply_body(&state, true, "viewer")
        .await
        .expect("apply true");
    hold.release.send(()).unwrap();
    let result = resolve.await.expect("resolve");

    assert!(result.stale);
    assert!(result.identity.is_none() && result.kind.is_none());
    assert_eq!(result.checked, seq_before);
    assert_eq!(result.current, read_slot(&state).1);
    assert!(result.current > seq_before);

    let again = resolve_body(&state).await.expect("resolve");
    assert!(!again.stale);
    assert_eq!(again.kind, Some("local"));
}

/// Codex review of PR #862: the `seq` an authorization compares after its
/// permissions read must be the one its session was settled at - taken under
/// the settle's lock, not read from the slot afterwards (a re-bind between
/// the two would pair the old session with the new `seq`). So a slot that is
/// re-bound right after the settle (before anything else is read) leaves the
/// returned pair as it was: the settled session with ITS `seq`, which no
/// longer equals the slot's - and that is what makes the authorization start
/// over instead of answering for the ended session.
#[tokio::test]
async fn adr0034_the_session_and_its_seq_are_one_snapshot_of_the_slot() {
    let (state, _op) = permission_app_state().await;
    let (_, seq_before) = read_slot(&state);

    let (session, settled_seq) = current_session_at(&state, OnStale::Adopt)
        .await
        .expect("session")
        .expect("the admin's account session");
    assert!(matches!(session, DesktopSession::Account(_)));
    assert_eq!(settled_seq, seq_before, "a refresh does not move seq");

    // The window Codex described: another command re-binds the slot after
    // the settle released its lock.
    auth_config_apply_body(&state, true, "viewer")
        .await
        .expect("apply true");
    assert_ne!(
        read_slot(&state).1,
        settled_seq,
        "the pair still names the settle's seq, so the comparison fails"
    );

    // And a check that settles as `Stale` reports the slot's value with the
    // slot's seq, again as one pair.
    let (cached, seq_at_entry) = read_slot(&state);
    let cached = cached.expect("local");
    let fresh = read_session_source(&state, &cached).await.unwrap().fresh;
    auth_config_apply_body(&state, true, "editor")
        .await
        .expect("role change");
    let Settled::Stale {
        valid_now: Some(DesktopSession::AuthDisabledLocal(local)),
        seq_now,
    } = settle_session(&state, &cached, fresh, seq_at_entry)
    else {
        panic!("expected Stale with the current Local session")
    };
    assert_eq!(local.role, Role::Editor);
    assert_eq!(seq_now, read_slot(&state).1);
}

/// Cross-review of PR #862 (re-review): a permission guard never authorizes
/// a request as a subject it did not start from. The admin's command is
/// being authorized (its permissions read is in flight) when an apply
/// replaces the account session with the mode's `local` session - which
/// holds the SAME permission. The command must not pass as `local` (it would
/// run and be audited under another name): it ends `Unauthorized`, nothing
/// is audited as a refusal, and the next command - a new request - is
/// authorized as `local`.
#[tokio::test]
async fn adr0034_a_guard_overtaken_by_an_apply_does_not_pass_as_the_new_subject() {
    let (mut state, _op) = permission_app_state().await;
    let ack = perm("alarm.ack");
    let admin = state
        .users
        .get_by_username("manager")
        .await
        .unwrap()
        .unwrap();
    state
        .users
        .set_permissions(admin.id, std::slice::from_ref(&ack), None, "manager")
        .await
        .unwrap();
    assert_eq!(
        require_permission(&state, &ack, "alarm")
            .await
            .expect("the admin holds it")
            .username,
        "manager"
    );
    let denied_before = audit_action_count(&state, "denied").await;

    for finer in [false, true] {
        desktop_login_as(&state, "manager").await;
        auth_config_apply_body(&state, false, "admin")
            .await
            .expect("login required");
        desktop_login_as(&state, "manager").await;
        let mut hold = hold_permissions(&mut state);
        let guarded = async {
            if finer {
                session_permissions(&state).await.map(|held| held.is_some())
            } else {
                require_permission(&state, &ack, "alarm")
                    .await
                    .map(|_| true)
            }
        };
        tokio::pin!(guarded);
        run_until_held!(guarded, hold);
        auth_config_apply_with_permissions_body(&state, true, "admin", Some(&[ack.to_string()]))
            .await
            .expect("apply true, the mode holds the same permission");
        hold.release.send(()).unwrap();

        match guarded.await {
            Err(BantoError::Unauthorized) if !finer => {}
            Ok(false) if finer => {}
            other => panic!("finer={finer}: passed as another subject: {other:?}"),
        }
        assert_eq!(audit_action_count(&state, "denied").await, denied_before);
        // A NEW request is authorized as the session the slot holds now.
        let local = require_permission(&state, &ack, "alarm")
            .await
            .expect("local holds it");
        assert_eq!(local.username, "local");
    }
}

/// The first settle of a guard cannot adopt another subject either: a check
/// that started from the account session and is overtaken (during its store
/// read) by an apply settles `Stale` with no session, not with `local`.
#[tokio::test]
async fn adr0034_a_stale_first_settle_does_not_hand_a_guard_another_subject() {
    let state = admin_app_state().await;
    let (cached, seq_at_entry) = read_slot(&state);
    let cached = cached.expect("the admin's account session");
    let fresh = read_session_source(&state, &cached).await.unwrap().fresh;
    assert!(fresh.is_some(), "the account itself is unchanged");

    auth_config_apply_body(&state, true, "admin")
        .await
        .expect("apply true");
    assert!(is_local(&read_slot(&state).0));

    assert!(matches!(
        settle_session(&state, &cached, fresh, seq_at_entry),
        Settled::Stale {
            valid_now: None,
            ..
        }
    ));
}

/// Sign `username` in on the webview with its stored row (no password).
async fn desktop_login_as(state: &AppState, username: &str) {
    let user = state
        .users
        .get_by_username(username)
        .await
        .unwrap()
        .expect("account");
    state.set_session_for_test(Some(DesktopSession::Account(user)));
}

/// Cross-review of PR #862 (third round): a slot re-bound during a guard's
/// FIRST store read is "no session" for the guard even when the slot holds
/// the same binding again - the mode turned off and on (`local` anew), or
/// the same account signed in again. The ordinary commands and the screen
/// keep adopting the slot's session ([`OnStale::Adopt`]).
#[tokio::test]
async fn adr0034_a_guard_refuses_a_session_established_during_its_first_read() {
    // `local`, then the mode off and on again while the read is in flight.
    let state = admin_app_state().await;
    auth_config_apply_body(&state, true, "admin")
        .await
        .expect("apply true");
    let (cached, seq_at_entry) = read_slot(&state);
    let cached = cached.expect("local");
    let fresh = read_session_source(&state, &cached).await.unwrap().fresh;
    auth_config_apply_body(&state, false, "admin")
        .await
        .expect("apply false");
    desktop_login_as(&state, "manager").await;
    auth_config_apply_body(&state, true, "admin")
        .await
        .expect("apply true again");
    let settled = settle_session(&state, &cached, fresh.clone(), seq_at_entry);
    assert!(
        matches!(
            settled,
            Settled::Stale {
                valid_now: Some(DesktopSession::AuthDisabledLocal(_)),
                ..
            }
        ),
        "the same binding again: {settled:?}"
    );
    assert!(settled_pair(settled, OnStale::Refuse).is_none());
    let adopted = settle_session(&state, &cached, fresh, seq_at_entry);
    assert!(settled_pair(adopted, OnStale::Adopt).is_some());

    // The same account, signed in again while the read is in flight.
    let state = admin_app_state().await;
    let (cached, seq_at_entry) = read_slot(&state);
    let cached = cached.expect("the admin's account session");
    let fresh = read_session_source(&state, &cached).await.unwrap().fresh;
    state.set_session_for_test(None);
    desktop_login_as(&state, "manager").await;
    let settled = settle_session(&state, &cached, fresh.clone(), seq_at_entry);
    assert!(
        matches!(
            settled,
            Settled::Stale {
                valid_now: Some(DesktopSession::Account(_)),
                ..
            }
        ),
        "the same binding again: {settled:?}"
    );
    assert!(settled_pair(settled, OnStale::Refuse).is_none());
    let adopted = settle_session(&state, &cached, fresh, seq_at_entry);
    assert!(settled_pair(adopted, OnStale::Adopt).is_some());

    // Undisturbed, the guard's settle is the ordinary one.
    assert!(current_session_at(&state, OnStale::Refuse)
        .await
        .unwrap()
        .is_some());
}

/// ADR-0034 §1 / Issue #790 (conventions §1, both paths): the Tauri identity
/// and REST's `GET /api/auth/identity` carry the same `accountId` for the
/// same account - the stored `users.account_uid` - next to the same `id`
/// (the username), `name`, `role` and `permissions`; REST adds only `kind`
/// (Tauri reports it on `auth_resolve`). The auth-disabled `local` session
/// has no account behind it and carries no `accountId` (its owner key on the
/// screen is `local`).
#[tokio::test]
async fn issue790_account_id_is_the_same_on_tauri_and_rest_and_absent_for_local() {
    let state = app_state().await;
    seed_revocation_accounts(&state).await;
    let stored = state
        .users
        .get_by_username("operator")
        .await
        .unwrap()
        .expect("the seeded account")
        .account_uid
        .expect("an account has an account_uid");
    assert_eq!(stored.len(), 32, "128 bits, hex: {stored}");

    // Tauri: `auth_identity` and `auth_resolve` answer with the same shape.
    desktop_login(&state, "operator").await;
    let tauri = serde_json::to_value(auth_identity_body(&state).await.unwrap().unwrap()).unwrap();
    assert_eq!(tauri["id"], "operator");
    assert_eq!(tauri["accountId"], stored.as_str());
    let resolved = serde_json::to_value(resolve_body(&state).await.unwrap()).unwrap();
    assert_eq!(resolved["kind"], "account");
    assert_eq!(resolved["identity"], tauri);

    // REST: the same account, the same fields.
    let token = rest_token(&state, "operator", false).await;
    let (session, permissions) = state
        .rest_auth
        .authenticate_with_permissions(&token)
        .await
        .unwrap()
        .expect("the session just issued");
    let mut rest = serde_json::to_value(&session).unwrap();
    rest["permissions"] = serde_json::to_value(&permissions).unwrap();
    assert_eq!(rest["kind"], "account");
    assert_eq!(rest["accountId"], stored.as_str());
    let keys = |value: &serde_json::Value| -> Vec<String> {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(
        keys(&tauri),
        ["accountId", "id", "name", "permissions", "role"]
    );
    assert_eq!(
        keys(&rest),
        ["accountId", "id", "kind", "name", "permissions", "role"]
    );
    for field in ["accountId", "id", "name", "role", "permissions"] {
        assert_eq!(tauri[field], rest[field], "{field}");
    }

    // The auth-disabled `local` session: no key at all (not `null`).
    start_in_no_login_mode(&state, Role::Editor).await;
    let resolved = serde_json::to_value(resolve_body(&state).await.unwrap()).unwrap();
    assert_eq!(resolved["kind"], "local");
    assert!(
        resolved["identity"].get("accountId").is_none(),
        "{resolved}"
    );
    let local = serde_json::to_value(auth_identity_body(&state).await.unwrap().unwrap()).unwrap();
    assert_eq!(keys(&local), ["id", "name", "permissions", "role"]);
}

// --- Issue #786: per-owner UI settings (plan §4.4, ADR-0034 §8) ---------------

/// `/api/ui-settings/*` of the embedded server, on an OS-picked port.
async fn serve_ui_settings_routes(state: &AppState) -> RunningServer {
    start(
        ServerConfig {
            bind: "127.0.0.1".to_string(),
            port: 0,
        },
        banto_server::routes::ui_settings_router(state.settings.clone(), state.rest_auth.clone()),
    )
    .await
    .expect("start test server")
}

/// Conventions §1, both paths: the desktop commands and the REST routes take
/// the same arguments, give the same answers (`{ value, revision }`,
/// `{ revision }`, the `conflict` error with `current`), and - for the same
/// account - read and write the SAME rows.
#[tokio::test]
async fn issue786_ui_settings_answer_the_same_on_tauri_and_rest() {
    let state = app_state().await;
    seed_revocation_accounts(&state).await;
    desktop_login(&state, "operator").await;
    let token = rest_token(&state, "operator", false).await;
    let server = serve_ui_settings_routes(&state).await;
    let path = "/api/ui-settings/dashboard.memo";
    let rest = |method: &'static str, path: String, body: Option<serde_json::Value>| {
        let server = &server;
        let token = token.as_str();
        async move {
            let (status, raw) = http(server, method, &path, Some(token), body).await;
            let json: serde_json::Value = serde_json::from_str(&raw)
                .unwrap_or_else(|err| panic!("{method} {path}: {status} {raw:?}: {err}"));
            (status, json)
        }
    };

    // Nothing stored: the same answer on both.
    let absent = serde_json::json!({ "value": null, "revision": "0" });
    let tauri = ui_settings_get_body(&state, "dashboard.memo")
        .await
        .unwrap();
    assert_eq!(serde_json::to_value(&tauri).unwrap(), absent);
    assert_eq!(
        rest("GET", path.to_string(), None).await,
        (200, absent.clone())
    );

    // Written on Tauri (the old call: no `ifRevision`), read on REST.
    let first = ui_settings_set_body(&state, "dashboard.memo", "from tauri", None)
        .await
        .unwrap();
    let first_json = serde_json::to_value(&first).unwrap();
    assert_eq!(
        first_json,
        serde_json::json!({ "revision": first.revision })
    );
    assert_eq!(
        rest("GET", path.to_string(), None).await,
        (
            200,
            serde_json::json!({ "value": "from tauri", "revision": first.revision })
        )
    );

    // A conditional write on REST with that revision; Tauri reads it.
    let (status, second) = rest(
        "PUT",
        path.to_string(),
        Some(serde_json::json!({ "value": "from rest", "ifRevision": first.revision })),
    )
    .await;
    assert_eq!(status, 200, "{second}");
    let second = second["revision"].as_str().unwrap().to_string();
    assert_eq!(
        serde_json::to_value(
            ui_settings_get_body(&state, "dashboard.memo")
                .await
                .unwrap()
        )
        .unwrap(),
        serde_json::json!({ "value": "from rest", "revision": second })
    );

    // The stale revision: the same `conflict` body on both paths.
    let tauri_conflict =
        ui_settings_set_body(&state, "dashboard.memo", "stale", Some(&first.revision))
            .await
            .unwrap_err();
    let tauri_conflict = serde_json::to_value(&tauri_conflict).unwrap();
    assert_eq!(tauri_conflict["kind"], "conflict");
    assert_eq!(
        tauri_conflict["current"],
        serde_json::json!({ "value": "from rest", "revision": second })
    );
    let (status, rest_conflict) = rest(
        "PUT",
        path.to_string(),
        Some(serde_json::json!({ "value": "stale", "ifRevision": first.revision })),
    )
    .await;
    assert_eq!(status, 409);
    assert_eq!(rest_conflict, tauri_conflict);
    let tauri_conflict = ui_settings_delete_body(&state, "dashboard.memo", Some(&first.revision))
        .await
        .unwrap_err();
    let (status, rest_conflict) = rest(
        "DELETE",
        format!("{path}?ifRevision={}", first.revision),
        None,
    )
    .await;
    assert_eq!(status, 409);
    assert_eq!(
        rest_conflict,
        serde_json::to_value(&tauri_conflict).unwrap()
    );

    // Deleted on Tauri with the current revision; REST sees nothing, and
    // answers a delete the same way.
    let deleted = ui_settings_delete_body(&state, "dashboard.memo", Some(&second))
        .await
        .unwrap();
    let deleted = serde_json::to_value(&deleted).unwrap();
    assert_eq!(deleted, serde_json::json!({ "revision": "0" }));
    assert_eq!(rest("GET", path.to_string(), None).await, (200, absent));
    assert_eq!(rest("DELETE", path.to_string(), None).await, (200, deleted));
    server.stop().await;
}

/// The no-login session's settings are `local`'s (ADR-0034 §8): not the
/// built-in `admin`'s, although its audit rows are attributed to that row.
/// An account's are its own, by `users.id`.
#[tokio::test]
async fn issue786_ui_settings_owner_is_local_or_the_account_row() {
    let state = app_state().await;
    let target_id = seed_revocation_accounts(&state).await;

    desktop_login(&state, "target").await;
    ui_settings_set_body(&state, "theme.mode", "dark", None)
        .await
        .unwrap();
    let stored = state
        .settings
        .ui_get(&UiSettingsOwner::Account(target_id), "theme.mode")
        .await
        .unwrap();
    assert_eq!(stored.value.as_deref(), Some("dark"));

    start_in_no_login_mode(&state, Role::Editor).await;
    // A different owner: the account's value is not the local session's.
    let read = ui_settings_get_body(&state, "theme.mode").await.unwrap();
    assert_eq!(read.value, None);
    ui_settings_set_body(&state, "theme.mode", "light", None)
        .await
        .unwrap();
    let local = state
        .settings
        .ui_get(&UiSettingsOwner::Local, "theme.mode")
        .await
        .unwrap();
    assert_eq!(local.value.as_deref(), Some("light"));
    let builtin = state
        .settings
        .ui_get(
            &UiSettingsOwner::Account(state.builtin_admin_id),
            "theme.mode",
        )
        .await
        .unwrap();
    assert_eq!(builtin.value, None, "not the built-in admin's");
    let account = state
        .settings
        .ui_get(&UiSettingsOwner::Account(target_id), "theme.mode")
        .await
        .unwrap();
    assert_eq!(account.value.as_deref(), Some("dark"), "untouched");
}

/// Handed over from #790 C3: an account created again under the same
/// username does not read the deleted account's values through the desktop
/// commands either (the owner is the row id, and the rows went with the row).
#[tokio::test]
async fn issue786_a_recreated_account_reads_nothing_of_the_old_one_on_tauri() {
    let state = app_state().await;
    let old_id = seed_revocation_accounts(&state).await;
    desktop_login(&state, "target").await;
    ui_settings_set_body(&state, "dock.dashboard", "old layout", None)
        .await
        .unwrap();

    desktop_login(&state, "operator").await;
    users_delete_body(&state, old_id, None).await.unwrap();
    let created = users_create_body(
        &state,
        "target",
        REVOCATION_PASSWORD,
        "new target",
        Role::Editor,
        false,
    )
    .await
    .unwrap();
    let created = serde_json::to_value(&created).unwrap();
    assert_ne!(created["id"], old_id);

    desktop_login(&state, "target").await;
    let read = ui_settings_get_body(&state, "dock.dashboard")
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(&read).unwrap(),
        serde_json::json!({ "value": null, "revision": "0" })
    );
}

/// No session: `Unauthorized` on all three, like every other command.
#[tokio::test]
async fn issue786_ui_settings_need_a_session() {
    let state = app_state().await;
    seed_revocation_accounts(&state).await;
    state.set_session_for_test(None);
    assert!(matches!(
        ui_settings_get_body(&state, "theme.mode").await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        ui_settings_set_body(&state, "theme.mode", "dark", None).await,
        Err(BantoError::Unauthorized)
    ));
    assert!(matches!(
        ui_settings_delete_body(&state, "theme.mode", None).await,
        Err(BantoError::Unauthorized)
    ));
}

/// Issue #1312: the desktop's shared views - `viewer` reads, only `admin`
/// writes (audited), and the generic `settings_set` cannot reach the key.
#[tokio::test]
async fn list_views_tauri_roles_audit_and_generic_setting_refusal() {
    let value = serde_json::json!({ "version": 1, "views": [{ "id": "a", "label": "A" }] });
    let value = value.to_string();

    let state = state_signed_in_as(Role::Editor).await;
    assert!(matches!(
        list_views_set_body(&state, "items", &value, "0").await,
        Err(BantoError::Forbidden)
    ));
    let empty = list_views_get_body(&state, "items").await.unwrap();
    assert_eq!((empty.value, empty.revision.as_str()), (None, "0"));

    let state = state_signed_in_as(Role::Admin).await;
    let saved = list_views_set_body(&state, "items", &value, "0")
        .await
        .unwrap();
    assert_eq!(
        list_views_get_body(&state, "items").await.unwrap(),
        saved.clone()
    );
    assert!(matches!(
        list_views_set_body(&state, "items", &value, "0").await,
        Err(BantoError::Conflict { .. })
    ));
    let rows = state.audit.list(ListParams::default()).await.unwrap().rows;
    let row = rows
        .iter()
        .find(|row| row.resource == "list_views")
        .unwrap();
    assert_eq!(
        (
            row.action.as_str(),
            row.entity_id.as_deref(),
            row.origin.as_str()
        ),
        ("update", Some("items"), "tauri")
    );

    let actor = require_role(&state, Role::Admin, "settings").await.unwrap();
    let raw = settings_set_body(
        &state,
        &actor,
        "list.shared_views.items".to_string(),
        "{}".to_string(),
    )
    .await;
    assert!(matches!(raw, Err(BantoError::BadRequest(_))), "{raw:?}");

    state.set_session_for_test(None);
    assert!(matches!(
        list_views_get_body(&state, "items").await,
        Err(BantoError::Unauthorized)
    ));
}

/// Issue #1328: what a command's `Err(BantoError::Storage(..))` becomes on
/// its way to the webview (`tauri::ipc::InvokeError::from` serializes it) is
/// the same body REST's 500 carries - the fixed sentence and an id, with the
/// database's text in the record under that id. One failure, one line.
#[test]
fn a_storage_error_crosses_the_ipc_as_the_fixed_sentence() {
    let capture = banto_core::error::InternalRecordCapture::start();
    let tauri::ipc::InvokeError(body) =
        tauri::ipc::InvokeError::from(BantoError::Storage("no such table: items".to_string()));
    let lines = capture.lines();

    assert_eq!(body["kind"], "storage");
    let message = body["message"].as_str().unwrap();
    assert!(!message.contains("items"), "{message}");
    let id = message
        .strip_prefix("internal error (id: ")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("not the fixed sentence: {message}"));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains(&format!("id={id}: storage error: no such table: items")),
        "{lines:?}"
    );

    // A sentence written for the user crosses as written.
    let tauri::ipc::InvokeError(body) = tauri::ipc::InvokeError::from(BantoError::Other(
        "自分自身を削除することはできません".to_string(),
    ));
    assert_eq!(body["message"], "自分自身を削除することはできません");
}

// --- Issue #1351: "this account must change its password first" ------------
//
// The gate of the desktop commands (conventions section 6): a session whose
// account carries the mark is refused by everything that validates the
// session, except the few commands that exist to get out of that state.

/// An administrator created with the mark, as the desktop session of
/// `state`. An administrator on purpose: a `Forbidden` it gets is the gate's,
/// never a role floor's.
async fn login_as_marked_admin(state: &AppState) -> UserIdentity {
    let user = state
        .users
        .create_user_with_password_change(
            "newcomer",
            REVOCATION_PASSWORD,
            "新人",
            Role::Admin,
            true,
        )
        .await
        .expect("create the marked account");
    state.set_session_for_test(Some(DesktopSession::Account(user.clone())));
    user
}

/// Every answer is the gate's `Forbidden`; returns the names, sorted.
fn assert_all_refused_for_the_pending_change(
    answers: Vec<(&'static str, Result<(), BantoError>)>,
) -> Vec<&'static str> {
    let mut names = Vec::new();
    for (name, answer) in answers {
        assert!(
            matches!(answer, Err(BantoError::Forbidden)),
            "{name} answered {answer:?} to a session with a pending password change"
        );
        names.push(name);
    }
    names.sort_unstable();
    names
}

/// The refusals of the gate leave nothing behind: no audit row of the
/// account (a role floor's refusal would write `denied`), and the session
/// stays.
async fn assert_the_refusals_left_no_trace(state: &AppState, username: &str) {
    let rows = state
        .audit
        .list(ListParams::default())
        .await
        .expect("audit list")
        .rows;
    let of_account: Vec<_> = rows
        .iter()
        .filter(|row| row.actor_username.as_deref() == Some(username))
        .map(|row| (&row.action, &row.resource))
        .collect();
    assert!(of_account.is_empty(), "{of_account:?}");
    assert!(
        is_account(&read_slot(state).0, username),
        "the session is kept"
    );
}

/// The commands that take a session whose account must change its password
/// (conventions section 6). Nothing else may. `auth_logout` validates
/// nothing; the other four go through the named entries.
const PASSWORD_CHANGE_COMMANDS: &[&str] = &[
    "auth_change_password",
    "auth_check",
    "auth_identity",
    "auth_logout",
    "auth_resolve",
];

/// The commands that need no session at all. A session with a pending
/// password change gets from them what a window without a session gets.
const SESSIONLESS_COMMANDS: &[&str] = &[
    "auth_login",
    "auth_status",
    "login_notice_get",
    "message_overrides_get",
    "ping",
];

/// Commands whose guard is in the `#[tauri::command]` function itself, which
/// takes a `tauri::State` (or a window) that a test cannot make. For them
/// the source check of the test below is the whole check; the guard they
/// call is called there directly.
const COMMANDS_A_TEST_CANNOT_CALL: &[&str] = &[
    "audit_config_apply",
    "audit_config_get",
    "audit_log_list",
    "auth_config_get",
    "backups_list",
    "backups_open_folder",
    "backups_pending",
    "local_document_open",
    "machine_tokens_list",
    "settings_get",
    "settings_set",
    "system_info",
];

/// The commands a scaffold preset removes (the items, the config drafts,
/// the attachments, the comments, the vibrancy). They are not required to be registered.
/// Where they are, the ones with a body are called by the tests that are
/// removed with them
/// (`a_pending_password_change_is_refused_by_the_items_commands`,
/// `a_pending_password_change_is_refused_by_the_attachment_commands`,
/// `tests::config_drafts::a_pending_password_change_is_refused_by_every_config_command`,
/// `tests::comments::a_pending_password_change_is_refused_by_the_comment_commands`),
/// and the others are, like [`COMMANDS_A_TEST_CANNOT_CALL`], checked from
/// the source.
const ATTACHMENTS_COMMANDS_CALLED: &[&str] = &[
    "attachments_delete",
    "attachments_list",
    "attachments_read_body",
    "attachments_read_thumbnail",
    "attachments_upload",
];
const COMMENTS_COMMANDS_CALLED: &[&str] = &[
    "comments_create",
    "comments_delete",
    "comments_list",
    "comments_update",
];
const PRESET_COMMANDS_A_TEST_CANNOT_CALL: &[&str] = &[
    "attachments_open_folder",
    "items_create",
    "items_export_csv_to_folder",
    "items_get",
    "items_list",
    "items_update",
    "vibrancy_apply",
    "vibrancy_status",
];
const ITEMS_COMMANDS_CALLED: &[&str] = &[
    "items_bulk_delete",
    "items_bulk_update",
    "items_delete",
    "items_import",
    "items_restore",
];
const CONFIG_COMMANDS_CALLED: &[&str] = &[
    "config_diff",
    "config_draft_discard",
    "config_draft_put",
    "config_draft_rebase",
    "config_get",
    "config_history_get",
    "config_history_list",
    "config_list",
    "config_lock_acquire",
    "config_lock_extend",
    "config_lock_release",
    "config_publish",
    "config_revert",
    "config_unlock",
];

/// What every command goes through unless it is one of
/// [`PASSWORD_CHANGE_COMMANDS`]: each of these refuses a session with a
/// pending password change.
const DEFAULT_SESSION_ENTRIES: &[&str] = &[
    "authorized_session",
    "current_session",
    "current_session_at",
    "require_config",
    "require_permission",
    "require_role",
    "require_role_with_permissions",
    "session_permissions",
];

/// What marks a function that takes a session EVEN IF its password change is
/// pending, or reads the session below the gate.
const LETS_A_PENDING_CHANGE_THROUGH: &[&str] = &[
    "allowing_password_change(",
    "displayed_session(",
    "gated_session_at(",
    "read_session_source(",
];

/// This crate's sources: `lib.rs` (every `#[tauri::command]` is declared
/// there) and the modules its commands call into.
const LIB_SOURCE: &str = include_str!("lib.rs");
const MODULE_SOURCES: &[(&str, &str)] = &[
    ("desktop_log", include_str!("desktop_log.rs")),
    ("documents_setting", include_str!("documents_setting.rs")),
    ("elevated_launch", include_str!("elevated_launch.rs")),
    ("firewall_change", include_str!("firewall_change.rs")),
    ("firewall_status", include_str!("firewall_status.rs")),
    ("instance_guard", include_str!("instance_guard.rs")),
    ("keyring_store", include_str!("keyring_store.rs")),
    ("leftover_writes", include_str!("leftover_writes.rs")),
    ("local_documents", include_str!("local_documents.rs")),
    ("startup_dialog", include_str!("startup_dialog.rs")),
];

/// The name a top-level `fn` line declares (rustfmt's layout: column 0).
fn declared_fn_name(line: &str) -> Option<&str> {
    let at = if line.starts_with("fn ") {
        0
    } else {
        line.find(" fn ")? + 1
    };
    let qualifiers = ["pub", "pub(crate)", "pub(super)", "async", "const"];
    if line.starts_with(' ')
        || !line[..at]
            .split_whitespace()
            .all(|word| qualifiers.contains(&word))
    {
        return None;
    }
    let rest = &line[at + 3..];
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
    Some(&rest[..end])
}

/// Every function declared at the top level of `source`, as (name, its text
/// without comment lines). rustfmt's layout: the body ends at the next line
/// that is exactly `}`.
fn top_level_fns(source: &str) -> Vec<(String, String)> {
    let mut fns = Vec::new();
    let mut current: Option<(String, String)> = None;
    for line in source.lines() {
        if current.is_none() {
            if let Some(name) = declared_fn_name(line) {
                current = Some((name.to_string(), String::new()));
            }
        }
        let Some((_, text)) = current.as_mut() else {
            continue;
        };
        if !line.trim_start().starts_with("//") {
            text.push_str(line);
            text.push('\n');
        }
        if line == "}" || (line.ends_with("{}") && text.lines().count() == 1) {
            fns.extend(current.take());
        }
    }
    fns
}

/// The paths called in `text`: what stands right before each `(`, method
/// calls left out.
fn called_paths(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut paths = Vec::new();
    for (open, _) in text.match_indices('(') {
        let mut start = open;
        while start > 0
            && (bytes[start - 1].is_ascii_alphanumeric()
                || bytes[start - 1] == b'_'
                || bytes[start - 1] == b':')
        {
            start -= 1;
        }
        if start < open && (start == 0 || bytes[start - 1] != b'.') {
            paths.push(&text[start..open]);
        }
    }
    paths
}

/// The functions of this crate by (module, name); `lib` is `lib.rs`.
struct CrateFns(std::collections::BTreeMap<(String, String), String>);

impl CrateFns {
    fn read() -> Self {
        let mut fns = std::collections::BTreeMap::new();
        let sources = std::iter::once(&("lib", LIB_SOURCE)).chain(MODULE_SOURCES);
        for (module, source) in sources {
            for (name, text) in top_level_fns(source) {
                // (A function declared twice under `cfg`: both texts.)
                fns.entry((module.to_string(), name))
                    .or_insert_with(String::new)
                    .push_str(&text);
            }
        }
        Self(fns)
    }

    /// The function `path` names when called from `module`, if it is one of
    /// this crate's that is handed the state.
    fn callee_with_state(&self, module: &str, path: &str) -> Option<(String, String)> {
        let mut segments = path.rsplit("::");
        let name = segments.next()?;
        let named_module = segments
            .next()
            .filter(|m| MODULE_SOURCES.iter().any(|(known, _)| known == m));
        let candidates = match named_module {
            Some(named) => vec![named],
            None => vec![module, "lib"],
        };
        candidates.into_iter().find_map(|module| {
            let key = (module.to_string(), name.to_string());
            let text = self.0.get(&key)?;
            let signature = text.split("{\n").next().unwrap_or(text);
            (signature.contains("&AppState") || signature.contains("State<'_, AppState>"))
                .then_some(key)
        })
    }

    /// What command `command` reaches through the functions it hands the
    /// state to: which of [`DEFAULT_SESSION_ENTRIES`] it calls (they are not
    /// looked into - they refuse a pending change themselves), and whether
    /// anything on the way is marked [`LETS_A_PENDING_CHANGE_THROUGH`].
    fn reach(&self, command: &str) -> (Vec<&'static str>, bool) {
        let mut entries = std::collections::BTreeSet::new();
        let mut lets_through = false;
        let mut seen = std::collections::BTreeSet::new();
        let mut todo = vec![("lib".to_string(), command.to_string())];
        while let Some(key) = todo.pop() {
            if !seen.insert(key.clone()) {
                continue;
            }
            let text = self
                .0
                .get(&key)
                .unwrap_or_else(|| panic!("{key:?} is not a function this test can read"));
            lets_through |= LETS_A_PENDING_CHANGE_THROUGH
                .iter()
                .any(|mark| text.contains(mark));
            for path in called_paths(text) {
                let name = path.rsplit("::").next().unwrap_or(path);
                if let Some(entry) = DEFAULT_SESSION_ENTRIES.iter().find(|e| **e == name) {
                    entries.insert(*entry);
                } else if let Some(callee) = self.callee_with_state(&key.0, path) {
                    todo.push(callee);
                }
            }
        }
        (entries.into_iter().collect(), lets_through)
    }
}

/// Whether `command` is one of a resource that `pnpm banto add resource`
/// wrote: its writes (the restore of a resource generated with
/// `"trash": true` and the bulk update of one generated with `"bulkEdit"`
/// among them) are called by the test generated with them
/// (`a_pending_password_change_is_refused_by_the_<resource>_commands`), and
/// its two reads, which only a `tauri::State` can call, are checked from the
/// source.
fn called_by_its_resources_own_test(command: &str) -> bool {
    [
        "_create",
        "_update",
        "_delete",
        "_restore",
        "_bulk_update",
        "_get",
        "_list",
    ]
    .iter()
    .filter_map(|verb| command.strip_suffix(verb))
    .any(|resource| {
        include_str!("tests.rs").lines().any(|line| {
            line == format!(
                "async fn a_pending_password_change_is_refused_by_the_{resource}_commands() {{"
            )
        })
    })
}

/// The commands `generate_handler!` registers, in this preset.
fn registered_commands() -> Vec<&'static str> {
    let list = LIB_SOURCE
        .split_once("tauri::generate_handler![")
        .and_then(|(_, rest)| rest.split_once("])"))
        .map(|(list, _)| list)
        .expect("the generate_handler! list");
    list.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("//"))
        .map(|line| line.trim_end_matches(','))
        .collect()
}

/// The bodies a test can call, each as the command it is the body of, for
/// the session of `state`. Their collaborators are the ones that panic when
/// reached: the guard comes first.
async fn call_the_commands_a_test_can_call(
    state: &AppState,
) -> Vec<(&'static str, Result<(), BantoError>)> {
    let tokens = MachineTokens::new(&state.settings, true);
    let token_input = MachineTokenInput {
        name: "terminal".into(),
        role: Role::Viewer,
        expires_at: None,
    };
    let fw_target = fw_current_target(state).await;
    let language = MessageLanguageSettings {
        name: "Français".to_string(),
        fallback_locale: "en".to_string(),
        published: true,
    };
    let pw = REVOCATION_PASSWORD;
    vec![
        (
            "documents_dir_get",
            super::documents_setting::get(state).await.map(drop),
        ),
        (
            "documents_dir_set",
            super::documents_setting::set(state, "").await.map(drop),
        ),
        (
            "auth_config_apply",
            auth_config_apply_with_permissions_body(state, true, "admin", None)
                .await
                .map(drop),
        ),
        (
            "autologin_enable",
            autologin_enable_body(state, "newcomer", pw).await,
        ),
        ("autologin_disable", autologin_disable_body(state).await),
        ("server_status", server_status_body(state).await.map(drop)),
        (
            "server_apply",
            server_apply_body(state, false, "127.0.0.1".to_string(), 0, false)
                .await
                .map(drop),
        ),
        (
            "firewall_rule_status",
            firewall_rule_status_body(state, "com.example.banto", unreachable_probe)
                .await
                .map(drop),
        ),
        (
            "firewall_rule_change",
            fw_change(
                state,
                "com.example.banto",
                firewall_change::FirewallChangeOperation::Allow,
                &fw_target,
                fw_placement_unreachable,
                fw_launch_unreachable,
            )
            .await
            .map(drop),
        ),
        (
            "reach_check_issue",
            reach_check_issue_body(
                state,
                REACH_LAN_HOST,
                reach_lan_addrs,
                unreachable_reach_issue,
            )
            .await
            .map(drop),
        ),
        (
            "reach_check_status",
            reach_check_status_body(state).await.map(drop),
        ),
        (
            "login_notice_set",
            login_notice_set_body(state, "x").await.map(drop),
        ),
        (
            "list_views_get",
            list_views_get_body(state, "items").await.map(drop),
        ),
        (
            "trash_resources",
            trash_resources_body(state).await.map(drop),
        ),
        (
            "trash_list",
            trash_list_body(state, ListParams::default())
                .await
                .map(drop),
        ),
        (
            "trash_purge",
            trash_purge_body(state, vec![1]).await.map(drop),
        ),
        (
            "list_views_set",
            list_views_set_body(state, "items", "[]", "")
                .await
                .map(drop),
        ),
        (
            "message_overrides_list",
            message_overrides_list_body(state).await.map(drop),
        ),
        (
            "message_overrides_save",
            message_overrides_save_body(state, &[], None, None)
                .await
                .map(drop),
        ),
        (
            "message_overrides_reset",
            message_overrides_reset_body(state, "ja", "x")
                .await
                .map(drop),
        ),
        (
            "message_overrides_reset_locale",
            message_overrides_reset_locale_body(state, "ja")
                .await
                .map(drop),
        ),
        (
            "message_languages_list",
            message_languages_list_body(state).await.map(drop),
        ),
        (
            "message_languages_add",
            message_languages_add_body(state, "fr", "Français", "en")
                .await
                .map(drop),
        ),
        (
            "message_languages_update",
            message_languages_update_body(state, "fr", "r", &language)
                .await
                .map(drop),
        ),
        (
            "message_languages_remove",
            message_languages_remove_body(state, "fr", None, None)
                .await
                .map(drop),
        ),
        (
            "ui_settings_get",
            ui_settings_get_body(state, "k").await.map(drop),
        ),
        (
            "ui_settings_set",
            ui_settings_set_body(state, "k", "{}", None).await.map(drop),
        ),
        (
            "ui_settings_delete",
            ui_settings_delete_body(state, "k", None).await.map(drop),
        ),
        ("users_list", users_list_body(state).await.map(drop)),
        (
            "users_create",
            users_create_body(state, "intruder", pw, "x", Role::Admin, false)
                .await
                .map(drop),
        ),
        (
            "users_update",
            users_update_body(state, 1, "x", Role::Viewer, None, None)
                .await
                .map(drop),
        ),
        (
            "users_reset_password",
            users_reset_password_body(state, 1, pw, false).await,
        ),
        (
            "permissions_catalog",
            permissions_catalog_body(state).await.map(drop),
        ),
        ("users_delete", users_delete_body(state, 1, None).await),
        (
            "users_set_disabled",
            users_set_disabled_body(state, 1, true, None)
                .await
                .map(drop),
        ),
        (
            "users_set_must_change_password",
            users_set_must_change_password_body(state, 1, false, None)
                .await
                .map(drop),
        ),
        (
            "users_end_sessions",
            users_end_sessions_body(state, 1).await.map(drop),
        ),
        ("sessions_list", sessions_list_body(state).await.map(drop)),
        (
            "sessions_revoke",
            sessions_revoke_body(state, "no-such-id").await,
        ),
        (
            "audit_log_export",
            audit_log_export_body(state, ListParams::default())
                .await
                .map(drop),
        ),
        (
            "audit_log_save_csv",
            audit_log_save_csv_body(state, "x").await.map(drop),
        ),
        (
            "machine_tokens_issue",
            machine_tokens_issue_body(state, tokens.clone(), token_input)
                .await
                .map(drop),
        ),
        (
            "machine_tokens_revoke",
            machine_tokens_revoke_body(state, tokens, "x").await,
        ),
        ("backups_create", backups_create_body(state).await.map(drop)),
        (
            "postgres_backups_create",
            postgres_backups_create_body(state).await.map(drop),
        ),
        (
            "postgres_backups_list",
            postgres_backups_list_body(state).await.map(drop),
        ),
        (
            "postgres_backups_delete",
            postgres_backups_delete_body(state, "x").await,
        ),
        (
            "backups_config_get",
            backups_config_get_body(state).await.map(drop),
        ),
        (
            "backups_config_set",
            backups_config_set_body(state, keeping(Some(1)))
                .await
                .map(drop),
        ),
        ("backups_status", backups_status_body(state).await.map(drop)),
        ("backups_delete", backups_delete_body(state, "x", "v").await),
        (
            "backups_import",
            backups_import_body(state, "x.sqlite3".to_string(), &[])
                .await
                .map(drop),
        ),
        (
            "backups_stage_restore",
            backups_stage_restore_body(state, "x").await,
        ),
        (
            "backups_cancel_restore",
            backups_cancel_restore_body(state).await,
        ),
    ]
}

/// Issue #1351, the gate itself: a session whose account must change its
/// password is refused (`Forbidden`) by EVERY registered command that needs a
/// session, except [`PASSWORD_CHANGE_COMMANDS`] - the twin of REST's
/// `a_pending_password_change_is_refused_on_every_route_but_the_named_ones`.
///
/// The commands come from `generate_handler!`'s list in the source, and each
/// is judged from what its function reaches ([`CrateFns::reach`]): a command
/// added later is checked without being listed here, and one that needs no
/// session - or that a test can or cannot call - has to be put into the
/// lists above by hand, or this test fails. Every body a test can call is
/// called.
#[tokio::test]
async fn a_pending_password_change_is_refused_by_every_command_but_the_named_ones() {
    let fns = CrateFns::read();
    let registered = registered_commands();
    assert!(registered.len() >= 60, "only {registered:?}");

    let mut refused = Vec::new();
    for command in &registered {
        let (entries, lets_through) = fns.reach(command);
        if *command == "auth_logout" || SESSIONLESS_COMMANDS.contains(command) {
            // Validates no session: nothing of the gate is reached.
            assert!(
                PASSWORD_CHANGE_COMMANDS.contains(command)
                    != SESSIONLESS_COMMANDS.contains(command)
            );
            assert!(
                entries.is_empty() && !lets_through,
                "{command}: {entries:?}"
            );
        } else if PASSWORD_CHANGE_COMMANDS.contains(command) {
            // Through a named entry, and through nothing else.
            assert!(lets_through && entries.is_empty(), "{command}: {entries:?}");
        } else {
            assert!(
                !entries.is_empty(),
                "{command} reaches none of {DEFAULT_SESSION_ENTRIES:?}: if it needs no session, \
                 add it to SESSIONLESS_COMMANDS"
            );
            assert!(
                !lets_through,
                "{command} takes a session with a pending password change: only \
                 PASSWORD_CHANGE_COMMANDS may (conventions section 6)"
            );
            refused.push(*command);
        }
    }
    // The lists name real commands (a renamed one must not leave a stale
    // exemption behind).
    for listed in PASSWORD_CHANGE_COMMANDS
        .iter()
        .chain(SESSIONLESS_COMMANDS)
        .chain(COMMANDS_A_TEST_CANNOT_CALL)
    {
        assert!(registered.contains(listed), "{listed} is not registered");
    }
    for needed in [
        "users_list",
        "users_set_must_change_password",
        "autologin_enable",
        "autologin_disable",
        "auth_config_apply",
        "local_document_open",
        "ui_settings_get",
        "backups_stage_restore",
    ] {
        assert!(refused.contains(&needed), "{needed}: {refused:?}");
    }

    // The same, by calling them.
    let state = app_state().await;
    login_as_marked_admin(&state).await;
    let called =
        assert_all_refused_for_the_pending_change(call_the_commands_a_test_can_call(&state).await);
    let mut classified: Vec<&str> = called.clone();
    classified.extend(COMMANDS_A_TEST_CANNOT_CALL);
    for name in &classified {
        assert!(refused.contains(name), "{name} is not a refused command");
    }
    classified.extend(ITEMS_COMMANDS_CALLED);
    classified.extend(ATTACHMENTS_COMMANDS_CALLED);
    classified.extend(COMMENTS_COMMANDS_CALLED);
    classified.extend(CONFIG_COMMANDS_CALLED);
    classified.extend(PRESET_COMMANDS_A_TEST_CANNOT_CALL);
    for command in &refused {
        assert!(
            classified.contains(command) || called_by_its_resources_own_test(command),
            "{command}: call its body in `call_the_commands_a_test_can_call`, or add it to \
             COMMANDS_A_TEST_CANNOT_CALL (a resource of `pnpm banto add resource` has its own \
             test instead: `a_pending_password_change_is_refused_by_the_<resource>_commands`)"
        );
    }
    let mut sorted = classified.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), classified.len(), "a command is listed twice");

    // The entries themselves, and what the document window goes through
    // (`local_document_open`'s check and the `banto-doc` scheme).
    let entries: Vec<(&'static str, Result<(), BantoError>)> = vec![
        ("current_session", current_session(&state).await.map(drop)),
        (
            "current_session_at",
            current_session_at(&state, OnStale::Adopt).await.map(drop),
        ),
        (
            "authorized_session",
            authorized_session(&state).await.map(drop),
        ),
        (
            "session_permissions",
            session_permissions(&state).await.map(drop),
        ),
        (
            "require_role",
            require_role(&state, Role::Viewer, "x").await.map(drop),
        ),
        (
            "require_role_with_permissions",
            require_role_with_permissions(&state, Role::Viewer, "x")
                .await
                .map(drop),
        ),
        (
            "require_permission",
            require_permission(&state, &perm("x.y"), "x")
                .await
                .map(drop),
        ),
        (
            "local_documents::check_open",
            super::local_documents::check_open(&state, "a.pdf")
                .await
                .map(drop),
        ),
    ];
    assert_eq!(assert_all_refused_for_the_pending_change(entries).len(), 8);
    let scheme = super::local_documents::respond(&state, &tauri::http::Method::GET, None).await;
    assert_eq!(scheme.status(), tauri::http::StatusCode::NOT_FOUND);
    assert_the_refusals_left_no_trace(&state, "newcomer").await;
}

/// The functions of `lib.rs` whose text holds `token`.
fn lib_fns_holding(token: &str) -> Vec<String> {
    top_level_fns(LIB_SOURCE)
        .into_iter()
        .filter(|(name, text)| {
            // (Not the declaration of the function `token` names.)
            let body = text.split_once("{\n").map_or("", |(_, body)| body);
            body.contains(token) && !token.starts_with(&format!("{name}("))
        })
        .map(|(name, _)| name)
        .collect()
}

/// Issue #1351: who may take a session below the gate is a short, fixed
/// list. Adding a caller of one of these is a decision about conventions
/// section 6, not a detail: this test has to be changed with it.
#[test]
fn only_the_named_functions_take_a_session_with_a_pending_password_change() {
    for (token, holders) in [
        // The session EVEN IF a change is pending...
        (
            ".allowing_password_change()",
            vec![
                "displayed_session",
                "session_allowing_password_change",
                "resolve_body",
            ],
        ),
        // ...which only these commands' bodies ask for.
        (
            "session_allowing_password_change(",
            vec!["auth_check_body", "change_own_password"],
        ),
        ("displayed_session(", vec!["auth_identity_body"]),
        ("resolve_body(", vec!["auth_resolve"]),
        // The session before the gate decided.
        (
            "gated_session_at(",
            vec![
                "displayed_session",
                "session_allowing_password_change",
                "current_session_at",
            ],
        ),
        (
            "read_session_source(",
            vec!["gated_session_at", "resolve_body"],
        ),
        // The slot itself, unvalidated.
        (
            "read_slot(",
            vec![
                "authorized_session",
                "displayed_session",
                "gated_session_at",
                "auth_disabled_login_result",
                "login_body",
                "logout_body",
                "resolve_body",
            ],
        ),
        (
            ".auth.lock()",
            vec![
                "read_slot",
                "cas_session",
                // Keeps the window a command was authorized as, after its own
                // password change or "end my sessions" (Issue #1363).
                "rebind_own_session",
                "settle_session",
                "rebind_local_session",
                "end_local_session",
                // Reads `seq` only.
                "users_end_sessions_as",
            ],
        ),
    ] {
        assert_eq!(lib_fns_holding(token), holders, "{token}");
        for (module, source) in MODULE_SOURCES {
            let code: Vec<&str> = source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .filter(|line| line.contains(token))
                .collect();
            assert!(code.is_empty(), "{module}: {code:?}");
        }
    }
    // The mark is read before the account's row, in one place.
    let read = top_level_fns(LIB_SOURCE)
        .into_iter()
        .find(|(name, _)| name == "read_session_source")
        .expect("read_session_source")
        .1;
    let mark = read.find("password_change_required)(").expect("the mark");
    let row = read.find("get_by_username(").expect("the row");
    assert!(mark < row, "the mark is read BEFORE the row");
    assert_eq!(LIB_SOURCE.matches(".password_change_required)(").count(), 1);
}

/// The wire form of [`auth_identity_body`]'s answer.
async fn identity_json(state: &AppState) -> serde_json::Value {
    serde_json::to_value(auth_identity_body(state).await.expect("identity")).expect("json")
}

/// Issue #1351: the commands that answer a pending password change, and the
/// way out. `auth_check` says "logged in"; `auth_identity` and `auth_resolve`
/// say `passwordChangeRequired: true` with no permissions (not even read);
/// `auth_change_password` refuses the same password, and after a real change
/// the SAME desktop session is an ordinary one while the account's LAN
/// sessions have ended.
#[tokio::test]
async fn the_named_commands_answer_a_pending_change_and_changing_the_password_ends_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    let mut target_desktop = app_state_in(&dir).await;
    let target_id = seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    let server = serve_account_routes(&operator_desktop).await;

    // Not marked: no key at all.
    desktop_login(&target_desktop, "target").await;
    let plain = identity_json(&target_desktop).await;
    assert!(plain.get("passwordChangeRequired").is_none(), "{plain}");
    assert_eq!(plain["role"], "admin");

    // The operator asks for the change: the sessions of before end...
    users_set_must_change_password_body(&operator_desktop, target_id, true, None)
        .await
        .expect("mark");
    assert_unauthorized(users_list_body(&target_desktop).await, "the old session");
    assert!(read_slot(&target_desktop).0.is_none());

    // ...and the account logs in again - what `auth_login` and the stored
    // autologin credential do: the session is made, pending.
    assert!(matches!(
        target_desktop
            .users
            .verify_login("target", REVOCATION_PASSWORD)
            .await,
        Ok(LoginCheck::Accepted(_))
    ));
    desktop_login(&target_desktop, "target").await;
    let lan = rest_token(&operator_desktop, "target", false).await;
    assert!(rest_session_is_live(&server, &lan).await);

    // While it is pending the permissions are not read at all.
    let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = reads.clone();
    target_desktop.auth_io.permissions = Arc::new(move |users, settings, session| {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move { read_session_permissions(&users, &settings, &session).await })
    });
    assert!(auth_check_body(&target_desktop).await.expect("check"));
    let pending = identity_json(&target_desktop).await;
    assert_eq!(pending["id"], "target");
    assert_eq!(pending["passwordChangeRequired"], true);
    assert_eq!(pending["permissions"], serde_json::json!([]));
    let resolved =
        serde_json::to_value(resolve_body(&target_desktop).await.expect("resolve")).expect("json");
    assert_eq!(resolved["kind"], "account");
    assert_eq!(resolved["stale"], false);
    assert_eq!(resolved["identity"], pending);
    assert_eq!(reads.load(std::sync::atomic::Ordering::SeqCst), 0);
    let refused = users_list_body(&target_desktop).await;
    assert!(matches!(refused, Err(BantoError::Forbidden)), "{refused:?}");

    // The same password is no change; nothing moved.
    let seq = read_slot(&target_desktop).1;
    let same = change_own_password(&target_desktop, REVOCATION_PASSWORD, REVOCATION_PASSWORD)
        .await
        .unwrap_err();
    assert!(
        matches!(&same, BantoError::Validation { field_errors }
            if field_errors.iter().any(|e| e.field == "newPassword")),
        "{same:?}"
    );
    assert_eq!(read_slot(&target_desktop).1, seq);
    assert!(rest_session_is_live(&server, &lan).await);

    // A real change: this session goes on as an ordinary one...
    let changed = change_own_password(&target_desktop, REVOCATION_PASSWORD, "a-new-password-1")
        .await
        .expect("change");
    assert_eq!(changed.seq, seq + 1);
    assert!(users_list_body(&target_desktop).await.is_ok());
    let after = identity_json(&target_desktop).await;
    assert!(after.get("passwordChangeRequired").is_none(), "{after}");
    assert_eq!(reads.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(!target_desktop
        .users
        .password_change_required(target_id)
        .await
        .unwrap());
    // ...and the account's LAN session has ended.
    assert!(!rest_session_is_live(&server, &lan).await);

    // Audited: the change, and no refusal.
    let rows = account_audit_rows(&operator_desktop, "password_change").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["actorUsername"], "target");
    assert!(account_audit_rows(&operator_desktop, "denied")
        .await
        .is_empty());
}

/// Issue #1351 (cross-review of PR #1435): the events of `banto://event` are
/// held to the session like `GET /api/events`. A notice can carry business
/// text, so neither the login screen nor an account that must change its
/// password first receives any; the same session does after the change.
#[tokio::test]
async fn events_reach_the_webview_only_for_a_session_that_may_use_the_app() {
    async fn received(state: &AppState) -> usize {
        let (tx, rx) = broadcast::channel(8);
        tx.send(ServerEvent::Notice {
            level: "info".to_string(),
            message: "3 号機が止まりました".to_string(),
        })
        .unwrap();
        tx.send(ServerEvent::ResourceChanged {
            resource: "users".to_string(),
        })
        .unwrap();
        drop(tx);
        let mut seen = 0;
        forward_events(state, rx, |_| seen += 1).await;
        seen
    }

    let mut state = app_state().await;
    assert_eq!(received(&state).await, 0, "no session");
    login_as_marked_admin(&state).await;
    assert_eq!(received(&state).await, 0, "a pending password change");
    change_own_password(&state, REVOCATION_PASSWORD, "a-new-password-1")
        .await
        .expect("change");
    assert_eq!(received(&state).await, 2, "after the change");
    state.auth_io.password_change_required = Arc::new(|_, _| {
        Box::pin(async { Err(BantoError::Storage("the store is away".to_string())) })
    });
    assert_eq!(received(&state).await, 0, "the store cannot answer");

    let local = new_database_state().await;
    assert_eq!(received(&local).await, 2, "the no-login session");
}

/// Hold the first read of the password-change mark of `state` AFTER it read
/// the store: the held check carries the mark as it was before whatever the
/// test does meanwhile.
fn hold_password_change_read(state: &mut AppState) -> Hold {
    let (slot, hold) = gate();
    state.auth_io.password_change_required = Arc::new(move |users, account_id| {
        let slot = slot.clone();
        Box::pin(async move {
            let read = users.password_change_required(account_id).await;
            pass_gate(&slot).await;
            read
        })
    });
    hold
}

/// Issue #1351: the mark is read before the account's row, and asking for a
/// change advances the account's `auth_epoch`. So a mark set while a check
/// was between the two reads is not missed: the row no longer matches and
/// the session ends.
#[tokio::test]
async fn a_change_asked_for_during_a_check_ends_the_session() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    let mut target_desktop = app_state_in(&dir).await;
    let target_id = seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    desktop_login(&target_desktop, "target").await;
    let mut hold = hold_password_change_read(&mut target_desktop);

    let command = users_create_body(
        &target_desktop,
        "intruder",
        REVOCATION_PASSWORD,
        "侵入者",
        Role::Admin,
        false,
    );
    tokio::pin!(command);
    run_until_held!(command, hold);
    users_set_must_change_password_body(&operator_desktop, target_id, true, None)
        .await
        .expect("mark");
    hold.release.send(()).unwrap();

    assert_unauthorized(command.await, "a check the mark overtook");
    assert!(read_slot(&target_desktop).0.is_none());
    assert!(operator_desktop
        .users
        .get_by_username("intruder")
        .await
        .unwrap()
        .is_none());
}

/// Issue #1351: the mark a check read belongs to the session it read it for.
/// When the slot is re-bound to another binding of the account meanwhile
/// (here: the change is asked for and the account logs in again), the check
/// does not pair its old "no mark" with the new session - it reads again.
#[tokio::test]
async fn a_session_rebound_during_a_check_is_judged_on_its_own_mark() {
    for named in [false, true] {
        let dir = tempfile::tempdir().expect("tempdir");
        let operator_desktop = app_state_in(&dir).await;
        let mut target_desktop = app_state_in(&dir).await;
        let target_id = seed_revocation_accounts(&operator_desktop).await;
        desktop_login(&operator_desktop, "operator").await;
        desktop_login(&target_desktop, "target").await;
        let mut hold = hold_password_change_read(&mut target_desktop);

        let guarded = users_list_body(&target_desktop);
        let shown = auth_identity_body(&target_desktop);
        tokio::pin!(guarded);
        tokio::pin!(shown);
        if named {
            run_until_held!(shown, hold);
        } else {
            run_until_held!(guarded, hold);
        }
        users_set_must_change_password_body(&operator_desktop, target_id, true, None)
            .await
            .expect("mark");
        desktop_login(&target_desktop, "target").await;
        hold.release.send(()).unwrap();

        if named {
            let identity = serde_json::to_value(shown.await.expect("identity")).unwrap();
            assert_eq!(identity["passwordChangeRequired"], true, "{identity}");
            assert_eq!(identity["permissions"], serde_json::json!([]));
        } else {
            let answer = guarded.await;
            assert!(matches!(answer, Err(BantoError::Forbidden)), "{answer:?}");
        }
        assert!(is_account(&read_slot(&target_desktop).0, "target"));
    }
}

/// Issue #1351: a mark that cannot be read fails the command and keeps the
/// session (like an account row that cannot be read) - for the named
/// commands too. The no-login session has no account: it is never asked
/// about, and nothing is refused to it.
#[tokio::test]
async fn an_unreadable_mark_fails_the_command_and_the_local_session_is_never_asked() {
    let mut state = admin_app_state().await;
    state.auth_io.password_change_required = Arc::new(|_, _| {
        Box::pin(async { Err(BantoError::Storage("the store is away".to_string())) })
    });
    let before = read_slot(&state);
    assert!(matches!(
        users_list_body(&state).await,
        Err(BantoError::Storage(_))
    ));
    assert!(matches!(
        auth_check_body(&state).await,
        Err(BantoError::Storage(_))
    ));
    assert!(matches!(
        auth_identity_body(&state).await,
        Err(BantoError::Storage(_))
    ));
    assert!(matches!(
        resolve_body(&state).await,
        Err(BantoError::Storage(_))
    ));
    assert!(matches!(
        change_own_password(&state, "password123", "a-new-password-1").await,
        Err(BantoError::Storage(_))
    ));
    assert_eq!(read_slot(&state), before);

    let mut local = new_database_state().await;
    local.auth_io.password_change_required =
        Arc::new(|_, _| panic!("the no-login session has no account to ask about"));
    assert!(users_list_body(&local).await.is_ok());
    assert!(auth_check_body(&local).await.unwrap());
    let identity = identity_json(&local).await;
    assert!(
        identity.get("passwordChangeRequired").is_none(),
        "{identity}"
    );
    let resolved = serde_json::to_value(resolve_body(&local).await.unwrap()).unwrap();
    assert_eq!(resolved["kind"], "local");
    assert!(resolved["identity"].get("passwordChangeRequired").is_none());
}

/// Issue #1351: `users_set_must_change_password`, and the mark of
/// `users_create` / `users_reset_password` - the admin floor (`Forbidden` +
/// one `denied` row), the refusals, and the same rows and audit rows as
/// REST's `PUT /api/users/{id}/must-change-password`, `POST /api/users` and
/// `POST /api/users/{id}/reset-password`.
#[tokio::test]
async fn the_password_change_mark_is_set_cleared_and_audited_like_rest() {
    let dir = tempfile::tempdir().expect("tempdir");
    let operator_desktop = app_state_in(&dir).await;
    let bystander_desktop = app_state_in(&dir).await;
    let target_desktop = app_state_in(&dir).await;
    let target_id = seed_revocation_accounts(&operator_desktop).await;
    desktop_login(&operator_desktop, "operator").await;
    desktop_login(&bystander_desktop, "bystander").await;
    desktop_login(&target_desktop, "target").await;
    let server = serve_account_routes(&operator_desktop).await;
    let lan = rest_token(&operator_desktop, "target", true).await;
    let operator_id = operator_desktop
        .users
        .get_by_username("operator")
        .await
        .unwrap()
        .unwrap()
        .id;
    let mark = |state, id, required, version| {
        users_set_must_change_password_body(state, id, required, version)
    };

    // An editor: Forbidden, one `denied` row, nothing changed.
    let err = mark(&bystander_desktop, target_id, true, None)
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Forbidden), "{err:?}");
    let denied = account_audit_rows(&operator_desktop, "denied").await;
    assert_eq!(denied.len(), 1, "{denied:?}");
    assert_eq!(denied[0]["actorUsername"], "bystander");
    assert_eq!(denied[0]["resource"], "users");
    assert_eq!(denied[0]["origin"], "tauri");
    // Nobody logged in: Unauthorized.
    let nobody = app_state_in(&dir).await;
    assert_unauthorized(mark(&nobody, target_id, true, None).await, "no session");
    // Oneself (the acting id is the session's, not an argument), the
    // built-in row, a stale version and a missing id.
    let err = mark(&operator_desktop, operator_id, true, None)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, BantoError::Other(m)
            if m == "自分自身にパスワードの変更を求めることはできません"),
        "{err:?}"
    );
    let builtin = operator_desktop.builtin_admin_id;
    assert!(mark(&operator_desktop, builtin, true, None).await.is_err());
    let err = mark(&operator_desktop, target_id, true, Some(99))
        .await
        .unwrap_err();
    assert!(matches!(err, BantoError::Conflict { .. }), "{err:?}");
    let err = mark(&operator_desktop, 9999, true, None).await.unwrap_err();
    assert!(matches!(err, BantoError::NotFound { .. }), "{err:?}");
    assert!(
        account_audit_rows(&operator_desktop, "require_password_change")
            .await
            .is_empty()
    );
    assert!(users_list_body(&target_desktop).await.is_ok());

    // Asked: the row with its permissions, and the account's desktop and LAN
    // sessions end.
    let marked = mark(&operator_desktop, target_id, true, Some(1))
        .await
        .unwrap();
    let wire = serde_json::to_value(&marked).unwrap();
    assert_eq!(wire["id"], target_id);
    assert_eq!(wire["mustChangePassword"], true);
    assert_eq!(wire["version"], 2);
    assert_eq!(wire["permissions"], serde_json::json!([]));
    assert_unauthorized(users_list_body(&target_desktop).await, "the marked account");
    assert!(!rest_session_is_live(&server, &lan).await);
    // Again: nothing changes, nothing more is recorded.
    let again = mark(&operator_desktop, target_id, true, None)
        .await
        .unwrap();
    assert_eq!(serde_json::to_value(&again).unwrap(), wire);
    // Taken back.
    let cleared = mark(&operator_desktop, target_id, false, Some(2))
        .await
        .unwrap();
    assert!(!cleared.user.must_change_password);
    assert_eq!(cleared.user.version, 3);

    let asked = account_audit_rows(&operator_desktop, "require_password_change").await;
    let taken_back = account_audit_rows(&operator_desktop, "clear_password_change").await;
    assert_eq!((asked.len(), taken_back.len()), (1, 1));
    let mark_change = |before: bool, after: bool| {
        serde_json::json!({
            "username": "target",
            "role": "admin",
            "changes": [{ "field": "mustChangePassword", "before": before, "after": after }],
        })
    };
    for (row, before, after) in [(&asked[0], false, true), (&taken_back[0], true, false)] {
        assert_eq!(row["actorUsername"], "operator");
        assert_eq!(row["resource"], "users");
        assert_eq!(row["entityId"], target_id.to_string());
        assert_eq!(row["origin"], "tauri");
        assert_eq!(row["result"], "ok");
        assert_eq!(detail_of(row), mark_change(before, after));
    }

    // A reset: the detail says only whether it moved the mark.
    users_reset_password_body(&operator_desktop, target_id, "resetpassword1", false)
        .await
        .unwrap();
    users_reset_password_body(&operator_desktop, target_id, "resetpassword2", true)
        .await
        .unwrap();
    users_reset_password_body(&operator_desktop, target_id, "resetpassword3", true)
        .await
        .unwrap();
    users_reset_password_body(&operator_desktop, target_id, "resetpassword4", false)
        .await
        .unwrap();
    let resets: Vec<serde_json::Value> = account_audit_rows(&operator_desktop, "password_reset")
        .await
        .iter()
        .map(detail_of)
        .collect();
    assert_eq!(
        resets,
        vec![
            serde_json::Value::Null,
            mark_change(false, true),
            serde_json::Value::Null,
            mark_change(true, false),
        ]
    );

    // A creation: `mustChangePassword` is in the detail only when asked.
    let plain = users_create_body(
        &operator_desktop,
        "plain",
        REVOCATION_PASSWORD,
        "素",
        Role::Viewer,
        false,
    )
    .await
    .unwrap();
    let newcomer = users_create_body(
        &operator_desktop,
        "newcomer",
        REVOCATION_PASSWORD,
        "新人",
        Role::Viewer,
        true,
    )
    .await
    .unwrap();
    let users = &operator_desktop.users;
    assert!(!users.password_change_required(plain.id).await.unwrap());
    assert!(users.password_change_required(newcomer.id).await.unwrap());
    let creates = account_audit_rows(&operator_desktop, "create").await;
    let marked_in = |id: i64| {
        let id = id.to_string();
        let row = creates
            .iter()
            .find(|row| row["entityId"] == id.as_str())
            .expect("create row");
        detail_of(row)["changes"]
            .as_array()
            .expect("changes")
            .iter()
            .find(|change| change["field"] == "mustChangePassword")
            .cloned()
    };
    assert_eq!(marked_in(plain.id), None);
    assert_eq!(
        marked_in(newcomer.id),
        Some(serde_json::json!({
            "field": "mustChangePassword", "before": null, "after": true
        }))
    );
}
