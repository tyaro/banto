//! admin-template's domain/service layer (spec §10). Kept tauri-free so it
//! is testable without the src-tauri crate (which cannot be built in every
//! environment, e.g. CI containers without webkit2gtk). Thin
//! `tauri::command` adapters in `src-tauri` call into this crate; the same
//! services back the embedded REST server in M6.

pub mod assets;
pub mod attachment_check;
pub mod attachment_wiring;
// [scaffold:comments] begin
pub mod comment_wiring;
// [scaffold:comments] end
pub mod db;
pub mod events;
pub mod first_account;
pub mod first_boot;
pub mod offline_backup;
#[cfg(feature = "postgres")]
pub mod pg_restore_target;
// [scaffold:items] begin
pub mod items;
// [scaffold:items] end
// `pnpm banto add resource` declares each new resource's module above this
// line (docs/recipes/add-resource.md).
// [scaffold:line-items] begin
pub mod quotes;
// [scaffold:line-items] end
// [banto:add-resource:core-mod]
pub mod resources;
pub mod rest;
pub mod startup;
// The signals that stop the headless server (`bin/banto-serve.rs`, #1329).
pub mod stop_signal;
// The trash as both paths use it: the list, removing for good, the clean-up
// (Issue #1361).
pub mod trash_wiring;

// The foundation-only migration set of a joining app (ADR-0042 段 B6c), on
// the real migrations: the template does not select it, so its tests reach
// it through the crate's internal entry points.
#[cfg(test)]
mod joiner_set_tests;
#[cfg(test)]
mod message_overrides_tests;
#[cfg(test)]
mod trash_tests;
#[cfg(test)]
mod trash_wiring_tests;

// Theme C (docs/template-scope.md §7): the domain-agnostic services moved to
// the shared `banto-admin-services` crate to shrink the surface a template
// adopter copy-maintains. PR-C1 移行順 ① moved settings/audit; PR-C2 移行順 ②
// moved `users` (`UsersService`, M10 RBAC); PR-C3 移行順 ③ moved `backup`
// (`BackupService`, M17, SQLite-only). Re-exported here so existing
// `crate::{settings,audit,users,backup}::*` paths - REST wiring, `src-tauri`
// commands, `bin/banto-serve.rs` (startup `apply_pending_restore_at_startup`),
// other services, and `admin_template_core::users::{UsersService, Role, ...}` -
// resolve unchanged: the services' location changed, not the REST/Tauri
// exposure (conventions §1 両経路対称は不変).
pub use banto_admin_services::{
    audit, backup, list_views, settings, system_info, system_metrics, ui_settings, users,
};

/// The permissions this app registers (Issue #697, user-permissions-plan
/// §3-3 / §8-2): the vocabulary of per-user permissions an admin can grant,
/// separate from the role. The template registers none, so the admin screen
/// shows no permission field and every permission guard refuses. A derived
/// app registers its own here, e.g.
/// `PermissionCatalog::empty().register("equipment.operate", "perm.equipment_operate", "perm.equipment_operate_desc")?`,
/// and every `UsersService` of the app (the REST server and the desktop
/// app) is built with it (`UsersService::new(db).with_permission_catalog(...)`),
/// so both paths judge with the same catalog (conventions §1).
pub fn permission_catalog() -> users::PermissionCatalog {
    users::PermissionCatalog::empty()
}

// Message overrides (Issue #1266, ADR-0044): the screen texts an admin
// replaces at run time. Core - every `pnpm scaffold` preset keeps it.
pub use banto_admin_services::message_overrides;
// The desktop build's log file (Issue #1332): `src-tauri/src/desktop_log.rs`
// feeds it the process's stderr when there is none (Windows release build).
pub use banto_admin_services::log_file;

/// The locale the keys, the placeholders and the fingerprint are taken from:
/// `baseLocale` of `project.inlang/settings.json` (a test compares the two).
pub const MESSAGE_BASE_LOCALE: &str = "en";

/// The standard texts, embedded at build time from the same
/// `messages/<locale>.json` Paraglide compiles the screen from - so the
/// fingerprint the server answers and the one the screen's build computes
/// come from one file. A locale added to `project.inlang/settings.json` is
/// added here too (the same test).
const MESSAGE_SOURCES: [(&str, &str); 2] = [
    ("en", include_str!("../../messages/en.json")),
    ("ja", include_str!("../../messages/ja.json")),
];

/// Keys under these prefixes can never be overridden (ADR-0044 decision 9):
/// the texts of the screen that edits the overrides and of its entry, so an
/// override cannot hide the way back to the standard texts. No key has the
/// prefix until that screen is added; the service already refuses it.
pub const MESSAGE_OVERRIDE_EXCLUDED_PREFIXES: &[&str] = &["messageOverrides."];

/// The app's standard texts as the message-overrides service checks against
/// them (ADR-0044 decision 7: the wiring hands the catalog to the service).
pub fn message_catalog() -> Result<message_overrides::MessageCatalog, banto_core::BantoError> {
    message_overrides::MessageCatalog::from_json(MESSAGE_BASE_LOCALE, &MESSAGE_SOURCES)
}

/// The app's one `MessageOverridesService`. Both servers (`banto-serve` and
/// the desktop app) call this once at startup and hand clones to the REST
/// router ([`rest::message_overrides_api_router`]) and the Tauri commands, so
/// both paths check against the same catalog (conventions §1).
///
/// A save accepts the catalog's own locales (`en`, `ja`) and the languages
/// the admin added (`with_languages`, ADR-0044 stage 4: the table
/// `message_languages`). Until a language is added nothing differs from a
/// service without it.
pub fn open_message_overrides(
    db: &banto_storage::Db,
) -> Result<message_overrides::MessageOverridesService, banto_core::BantoError> {
    Ok(
        message_overrides::MessageOverridesService::new(db.clone(), message_catalog()?)
            .with_excluded_prefixes(MESSAGE_OVERRIDE_EXCLUDED_PREFIXES.iter().copied())
            .with_languages(),
    )
}
// [scaffold:config-drafts] begin
// Config drafts (Issue #938, docs/design/config-draft-publish-design.md):
// edit a draft, publish it, go back to an earlier version. Optional - what
// to remove with it is in the design's §10 (`pnpm scaffold --preset
// minimal|display` does it).
pub use banto_admin_services::config_drafts;

/// The config targets this app registers (design §4.3): the groups of
/// settings that are edited as a draft and then published. The template
/// registers none (like [`permission_catalog`]), so `GET /api/config`
/// answers `[]` and every `/api/config/{target}` is `404`. A derived app
/// registers its own here, e.g.
/// `ConfigTargetRegistry::empty().register(ConfigTarget::new("plc.line1", json!({"limit": 1}), &[])?)?`,
/// and reads the published value with
/// `ConfigDraftsService::published_as::<T>("plc.line1")`.
pub fn config_targets() -> config_drafts::ConfigTargetRegistry {
    config_drafts::ConfigTargetRegistry::empty()
}

/// The app's one `ConfigDraftsService`, with every registered target seeded
/// (`ensure_targets`, design §4.3). Both servers (`banto-serve` and the
/// desktop app) call this once at startup, AFTER the migrations, and hand
/// clones to the REST router ([`rest::config_router`]) and the Tauri
/// commands, so both paths write through the same registry (conventions §1).
pub async fn open_config_drafts(
    db: &banto_storage::Db,
) -> Result<config_drafts::ConfigDraftsService, banto_core::BantoError> {
    let service = config_drafts::ConfigDraftsService::new(db.clone(), config_targets());
    service.ensure_targets().await?;
    Ok(service)
}
// [scaffold:config-drafts] end
