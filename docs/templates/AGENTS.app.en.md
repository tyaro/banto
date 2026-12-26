# AGENTS.en.md — Guide for AI agents working on {{APP_TITLE}}

> The Japanese [`AGENTS.md`](AGENTS.app.md) is the source of truth; this English version follows it.

> **TODO(app): describe this app (who uses it, for which work; 1-2 lines):** {{APP_DESCRIPTION}}

This app was created by copying banto, a template for line-of-business apps (the same screens and
logic run in a Tauri desktop app and in a browser over the LAN; a monorepo with Rust (axum + sqlx) and
SvelteKit (Svelte 5 runes)). The app code is in `apps/admin-template/` (screens in `src/`, business
logic in `core/`, desktop in `src-tauri/`).

This file is an index. Add rules specific to this app under "Rules of this app".

## Rules of this app

**TODO(app):** domain terms, areas not to touch, release steps and so on (delete this section if none).

## Where to start, by task

- **Add a resource (list and edit screens)** → [add-resource](../../docs/recipes/add-resource.en.md).
  `pnpm banto add resource <name>` generates the boilerplate, including the Rust side.
- **Roles and permissions** → [add-role](../../docs/recipes/add-role.en.md) (add a level) /
  [add-permission](../../docs/recipes/add-permission.en.md) (grant to individual users).
- **Remove optional assets you do not use** →
  [remove-optional-assets](../../docs/recipes/remove-optional-assets.md) (`pnpm scaffold`; has `--dry-run`).
- **Wire in notifications and other parts** → [docs/recipes/](../../docs/recipes/)
  ([notifications](../../docs/recipes/notifications.md) and others).
- **LAN serving, TLS, PWA** → [lan-access](../../docs/recipes/lan-access.md).
- **Database and backups** → [database-backup](../../docs/recipes/database-backup.md).
- **Change UI text** → `apps/admin-template/messages/{ja,en}.json`. For overrides by an administrator
  without rebuilding, see [message-overrides](../../docs/recipes/message-overrides.md).
- **Take in a new banto version** → [upgrading](../../docs/upgrading.md) (also how to record your base version).
- **Overall architecture** → [architecture-overview](../../docs/architecture-overview.md).

## Invariants to keep

Reasons and details: [conventions](../../docs/conventions.en.md) (a document of banto itself; see
"Rules that are only for banto itself" below).

1. Mutating operations go through **the same authorization and the same audit on both the REST and
   Tauri paths**. Register a new entry point in the classification in `scripts/verify-architecture.mjs`
   (the check fails otherwise).
2. **The service layer knows nothing about tauri / axum / RBAC / HTTP.** The wiring layer adds
   authorization and audit.
3. **Never put secrets (passwords, tokens, keys) in audit details or logs.**
4. **Never use user input in a file path.**
5. **SQL column names only through the whitelist (`ColumnMap`).** Bind values.
6. Use `--banto-*` tokens for colors and sizes.
7. UI text goes through message keys. If `apps/admin-template/package.json` has `banto.i18n = "raw"`
   (the display preset), literal text is fine.

## Rules that are only for banto itself (not binding for this app)

Much of `docs/` is for people maintaining banto itself. These do not apply to work on this app.

- "Do not add dependencies". Adding one to this app is the app's own decision (dependencies of the
  parts in `packages/` are still checked by `pnpm verify:architecture`).
- The roadmap and its orchestrated process, `changelog.d/` fragments, the lifetime rules of
  `docs/design/` and `docs/reviews/`, downstream notes.

Where `docs/` and this file disagree, this file wins.

## Shared parts (packages/, crates/)

`packages/` and `crates/` are banto's shared parts. Editing them directly means reconciling by hand
when you take in a new upstream version. Put app-specific logic in `apps/admin-template/`. If you must
edit them, record what you changed (the sync record in [upgrading](../../docs/upgrading.md)).

## Build and verify

```bash
pnpm install                 # first, and after changing dependencies
pnpm lint
pnpm format:check
pnpm verify:architecture     # mechanical check of the invariants above
pnpm check                   # type check
pnpm test
pnpm build
cargo test
pnpm e2e                     # Playwright smoke test (needs a browser installed)
pnpm check:doc-links         # after changing documents
pnpm --filter {{APP_PACKAGE}} dev         # open the screens in a browser
pnpm --filter {{APP_PACKAGE}} tauri dev   # run the desktop app
```

After changing `src-tauri`, run `cargo check` where it can compile (if you cannot, say so in the report).

## Completion report

- What changed
- Whether both the REST and Tauri paths, and the denied cases, were checked (for mutating operations)
- Tests added or updated
- Verification commands run and their results
- Verification you could not run
