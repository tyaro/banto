//! Service handles of the resources added by `pnpm banto add resource`
//! (docs/recipes/add-resource.md, Issue #715).
//!
//! The generator writes one field per resource here, so the wiring that
//! already exists - `rest::resources_router`, `src-tauri`'s `AppState`, and
//! both test setups - reaches a new service without a new parameter at every
//! call site. The struct is empty until the first resource is added. A
//! resource written by hand may live here too, or follow `items` (its own
//! field in `rest::Services` / `AppState`); the two styles do not conflict.
//!
//! The `[banto:add-resource:...]` comments are the generator's insertion
//! points. It stops without writing anything when one is missing, so keep
//! them when editing this file.

use banto_server::ServerEvent;
use banto_storage::Db;
use tokio::sync::broadcast;

/// Cheap to clone, like the services it holds (a `Db` handle and an event
/// sender each).
#[derive(Clone)]
pub struct AppResources {
    /// The handle [`AppResources::new`] was given, for what only needs to
    /// reach the database (the readiness check, `rest::health`).
    db: Db,
    // [scaffold:line-items] begin
    /// The line-items sample (Issue #1360): a quote and its lines.
    pub quotes: crate::quotes::QuotesService,
    // [scaffold:line-items] end
    // [banto:add-resource:resource-fields]
}

impl AppResources {
    /// Build every added resource's service over `db`, each announcing its
    /// writes on `events` (`ServerEvent::ResourceChanged`).
    pub fn new(db: &Db, events: &broadcast::Sender<ServerEvent>) -> Self {
        // Nothing reads these until the first resource is added.
        let _ = events;
        Self {
            db: db.clone(),
            // [scaffold:line-items] begin
            quotes: crate::quotes::QuotesService::new(db.clone()).with_events(events.clone()),
            // [scaffold:line-items] end
            // [banto:add-resource:resource-init]
        }
    }

    /// The database handle the resources were built over.
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// The added resources that can keep their deleted rows in the trash
    /// (Issue #1361), each with whether its service was built to
    /// (`uses_trash()`). `trash_wiring::TrashWiring` answers
    /// `GET /api/trash/resources` from this, so a resource that uses the
    /// trash is named here and nowhere else.
    pub fn trash_users(&self) -> Vec<(&'static str, bool)> {
        vec![
            // One line per resource generated with `"trash": true`
            // (docs/recipes/add-resource.md): the generator writes
            // `("<name>", self.<name>.uses_trash()),` above the next line.
            // [banto:add-resource:trash-users]
        ]
    }
}
