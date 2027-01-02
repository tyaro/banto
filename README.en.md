# Banto

> This is an abridged English summary; the Japanese [README.md](README.md) is
> canonical and much more complete.

**Live demo**: <https://tyaro.github.io/banto/> (log in as `admin` / `admin` —
a browser-only demo with in-memory data).

**Banto is a template for building line-of-business apps that start on a
single PC and can later be shared to browsers on the LAN.** It ships the
common parts of such apps (data lists, input forms, auth, role-based access,
audit log); you copy the template and adapt the bundled sample to your own
business. Technically it is a full-stack admin framework/template for
**Tauri v2 + SvelteKit** (Svelte 5 runes). It pairs a refine-like headless core with a custom data
grid, schema-driven forms, charts, and a docking layout. The backend is Rust
(axum + sqlx; SQLite by default, PostgreSQL supported). It runs as a desktop
app, and — via an embedded web
server — can serve the same UI to browsers on the local network. The name
comes from _banto_, the senior clerk who ran an Edo-period merchant house on
the owner's behalf.

Architecture overview (Japanese, Mermaid diagrams):
[docs/architecture-overview.md](docs/architecture-overview.md) /
[docs/architecture-flows.md](docs/architecture-flows.md).

## Features

- **Data grid** (`@banto/grid-svelte`): virtual scrolling, multi-column sort,
  column filters, column resize/reorder, **column show/hide** (the
  `ColumnsMenu` manager UI plus `GridColumn.hidden` for columns that start
  hidden), Excel-like cell editing, range selection, copy & paste, client
  and server modes, grouping with aggregation. Columns can be
  **auto-derived from a form schema** (`columnsFromSchema`, M23, validation
  included — write one schema and get both the list view and the form; the
  grid's column order is set with `order`, independent of the form's field
  order).
- **Spelling variants in search** (opt-in per column): in the quick search and `contains` /
  `startsWith`, half-width and full-width kana and letters and hiragana / katakana find each other
  ([how to set it, and its limits](docs/recipes/add-resource.en.md#folding-spelling-variants-in-search-optional-issue-1357);
  not meant for large data).
- **Schema-driven forms** (`@banto/forms`): input UI, validation, and state
  management generated from a definition object.
- **Charts** (`@banto/charts`): dependency-free SVG charts, 14 types in
  total — line/area, bar (incl. stacked), pie/donut, scatter, sparkline,
  combo (bar + line), radar, heatmap, gauge, SPC charts (histogram, Pareto,
  box plot), stacked area, and Gantt.
- **Workspace background** (since v10.2.0, prototype, Issue #1000): `DockHost`'s `background`
  snippet takes `@banto/ui`'s `<WorkspaceBackground src={image} dim={0.5} />` as the rearmost,
  decorative layer (no image by default; an unloadable image falls back to the theme colour; it
  takes no pointer or focus). Demo: `/theme-lab/workspace`.
- **Docking layout** (`@banto/dock-svelte`): floating windows, split/tab
  panes, drag-to-rearrange with snapping, layout persisted as JSON.
- **Refine-like headless core** (`@banto/admin-core`): resource definitions,
  `DataProvider`/`AuthProvider` abstractions, `createListResource`/
  `createFormResource` composables. Defaults to Tauri `invoke()` (local
  Rust), swappable for InMemory or HTTP.
- **Embedded web server** (`banto-server`): opt-in; once enabled, other
  devices on the same LAN can use the same admin UI in a browser over
  REST + SSE. Ships a web manifest + icons so the browser build is an
  **installable PWA** ("Add to Home Screen"), though — since browsers only
  offer install over a secure context — that requires HTTPS/localhost or a
  TLS reverse proxy, not the default plain-HTTP LAN. No service worker
  (no offline mode).
- **Auth, RBAC, and user management**: argon2id credential store,
  three roles (admin/editor/viewer), a user management
  screen, and identical permission checks across both the REST and Tauri
  paths. Separately from roles, users can hold individually granted
  **permissions** (`equipment.operate` style); the app registers the
  vocabulary and the template registers none (no field appears in the admin
  screen). See [docs/recipes/add-permission.en.md](docs/recipes/add-permission.en.md).
- **Audit log**, a settings framework (`SettingsProvider`), and an
  auto-login / no-login mode. **A new database starts with no account and
  no login** (there is no first-run setup; the desktop app opens straight
  into the app). When more people use it, create an administrator account
  in user management and require a login under Settings -> Security. The
  first administrator of a headless install (`banto-serve`) is created with
  `banto-serve create-admin`; see
  [docs/recipes/no-login-app.md](docs/recipes/no-login-app.md) (Japanese).
- **Pinned header/sidebar, nav badges, and status chips** (2026-09): the
  header and sidebar stay pinned while the content scrolls; sidebar nav
  entries show an unseen-updates badge when another client changes their
  resource (declare `NavItem.badgeResource` to opt your own resources in);
  the header shows demo-mode / current-role status chips.
  The settings page is split into one route per category (appearance and
  language / account / server and connection / data management / security,
  e.g. `/settings/appearance`), switched with a category nav (a left rail at
  1024px and wider, tabs below that).
- **CSV/Excel import & export** (import reads UTF-8 and Shift_JIS), a command palette (Ctrl+K), and SQLite
  backup/restore.
- **Toast notifications** with four kinds (info/success/warning/error) and a
  server-pushed `Notice` event recipe (SSE), plus an admin-only **system info
  card** (v1.2.0) on the settings page showing app version, DB backend, and
  runtime form (`GET /api/system/info` / Tauri `system_info`).
- **Databases: SQLite (default) and PostgreSQL.** V2 made the whole app
  runnable on PostgreSQL too (`banto-storage`'s `Db`/`Dialect` dialect
  abstraction plus per-dialect migrations); point `banto-serve`'s `BANTO_DB`
  env var at a `postgres://` URL to use it (default is local SQLite).
  On PostgreSQL, `BANTO_ATTACHMENTS_DIR` (where attachment files go, one
  subdirectory per database) is required - `banto-serve` refuses to start
  without it (#208).
  The following restore workflow applies to SQLite. A
  backup restores only into the same version of the app (the migration history
  is checked; databases and backups from before v8.0.0 are refused). A backup
  is one file that also holds the attachment files as of that moment, and a
  restore puts them back together with the database (#1162; a backup made by
  an earlier version holds no attachments and restores the database only; a
  restore is refused while the database's folder holds another SQLite file,
  since the two may share the attachments folder; files in the attachments
  folder that the current database has no record of are not deleted but moved
  to `attachments.pre-restore-<timestamp>`).
- **PostgreSQL backup**: on a dedicated local database, [configure the server](docs/recipes/database-backup.md)
  to let administrators save the database and attachments together, track progress
  and review completed backups in Settings. Restoration is manual.
  For a manual database backup use `pg_dump` (e.g.
  `pg_dump --format=custom --file=banto.dump --dbname=banto`; use `--file`
  rather than `>`, which corrupts the dump in Windows PowerShell 5.1) and restore
  with `pg_restore` (or `psql` for the plain-text format) — PostgreSQL has
  no equivalent of SQLite's `VACUUM INTO` or the startup-time file swap the
  built-in restore relies on.
- Optional, removable extension packages: reporting/print
  (`@banto/report`), attachment/image management (`@banto/attachments`),
  barcode/QR scanner input (`@banto/scan-wedge`), and a **tree view**
  (`@banto/tree-svelte`: expand/collapse, single/multi selection with tri-state
  checkboxes, lazy loading, drag reorder, inline rename, an optional tree-grid
  columns mode, and a tree-select popover). report/attachments/tree-svelte ship
  with deletable demo wiring (the tree view is the sidebar "Tree view" = `/tree`
  demo, reachable on the live demo too); scan-wedge is recipe-only (not wired
  into the demo app). The panel for record comments (`@banto/comments`) is
  wired below an item's attachments, deletable like them. Per-package integration recipes live under
  [docs/recipes/](docs/recipes/) (scan-wedge, notifications, tree-svelte,
  image-assets, touch-keys: on-screen number keypad / text keyboard for touch panels, pdf-viewer: showing a PDF inside the page, app-sse-stream: an app's own value-carrying SSE stream).

## Try it first: browser demo (in-memory)

Requirements: Node 26+ / pnpm 10+. This is the standalone browser **demo
mode**: data lives in memory and `admin / admin` is a demo-only fixed account.
To run the real thing with a SQLite database, install Rust 1.95 or later (also
required by apps that use the `banto-*` crates as Git dependencies; an older
cargo reports the version mismatch before compiling) and start the
desktop app (`pnpm --filter admin-template tauri dev`; a new database opens with no
account and no login; see [docs/recipes/windows-setup.md](docs/recipes/windows-setup.md),
Japanese).

```sh
git clone https://github.com/tyaro/banto.git my-app
cd my-app
pnpm install
pnpm dev        # http://localhost:1420 (standalone browser demo, log in as admin / admin)
```

Once it's running, these are the three central files to read first:

1. `apps/admin-template/src/lib/banto/resources/items.ts` — resource
   definition and schema
2. `apps/admin-template/core/migrations-sqlite/0001_items.sql` — table
   definition (PostgreSQL version in `migrations-postgres/0001_items.sql`)
3. `apps/admin-template/core/src/items.rs` — service layer (CRUD)

To add a **new CRUD resource**, don't start by copying these files by hand; use
the generator, `pnpm banto add resource <name>` (described below).

To turn this template into your own app, go in this order: copy → rename →
pick a scaffold preset (drop unused optional assets) → implement your own
screens and logic (replace the `items` demo) → configure LAN serving. First,
the rename script:

```sh
node scripts/rename.mjs \
  --name my-app \
  --title "My App" \
  --identifier com.example.myapp \
  --repo https://github.com/me/my-app   # optional
# add --dry-run to preview the changes first
pnpm install   # pick up the workspace rename
```

Next, drop the optional assets (dock layout, charts, glass theme, command
palette, attachments, reporting) as a batch with the scaffold script. Pick the
preset before implementing, because `display` also removes the `items` demo
and the dashboard:

```sh
pnpm scaffold --preset minimal   # minimal | standard | full | display
# --interactive to choose per asset, --dry-run to preview the changes
```

`display` is the display-only preset (andon board / always-on dashboard /
kiosk demo): on top of what `minimal` removes it drops the `items` demo
resource, the users / audit-log / trash **screens** and `/dashboard`, then adds a
`/monitor` page plus LAN-public-viewing first-boot defaults, kiosk shell
defaults and `banto.i18n = "raw"`. See docs/design/display-preset-plan.md.

For assets scaffold doesn't touch, or to remove things by hand, see
[docs/recipes/remove-optional-assets.md](docs/recipes/remove-optional-assets.md)
(Japanese; `pnpm scaffold --interactive` covers most of it without reading
Japanese). The other app-author guides (rename details, consuming `@banto/*`
as a git dependency, LAN access, database/backup, Windows setup) live under
[docs/recipes/](docs/recipes/) as well.

**Implement your own screens and logic.** The `items` demo is the worked
example; add your own resources with the generator:

```sh
pnpm banto add resource orders                       # a resource with only a required name
pnpm banto add resource orders --fields orders.json  # pass field definitions (JSON)
pnpm banto add resource orders --dry-run             # list what would be written, write nothing
```

- **It writes:** migrations (SQLite / PostgreSQL), the service layer, the REST
  routes and Tauri commands (with tests that include denied cases), their entries
  in the dual-path check, the resource definition and three routes (nav, list,
  detail, new), and the en/ja messages.
- **It does not write:** CSV import, bulk delete, data for the in-memory browser
  demo, dashboard panels, or E2E tests.
- The output is ordinary code and is never regenerated. Edit the wording and the
  rest by hand, then check with `cargo test`, `pnpm check` and
  `pnpm verify:architecture`.

For the field definition format, the manual steps (without the generator, using
`items` as the model), what to adjust afterwards and how to remove `items`, see
[docs/recipes/add-resource.en.md](docs/recipes/add-resource.en.md).
For a parent saved together with its line items (an order and its lines), see
[docs/recipes/line-items.md](docs/recipes/line-items.md) (Japanese only).

## Contributing

Bug reports and requests are welcome as issues; please discuss a pull request in an issue first. See
[CONTRIBUTING.md](CONTRIBUTING.md).

## Security note

Report vulnerabilities privately, not in a public issue: see [SECURITY.md](SECURITY.md).

The LAN server is plain HTTP by default — enable it only on trusted
networks. See [docs/recipes/lan-access.md](docs/recipes/lan-access.md)
(Japanese) for the TLS reverse-proxy recipe (Caddy example).

Session tokens are held in memory, so restarting the server (the desktop app
/ resident process) drops every session and forces a re-login. The 30-day /
7-day "Remember me" limits are upper bounds under uninterrupted operation; on
a device rebooted daily the session ends each time (an accepted v1 tradeoff).

---

Full documentation is in Japanese: see [README.md](README.md). Maintainer
docs live under [docs/](docs/), AI agent guide in [AGENTS.md](AGENTS.md).

## License

[MIT](LICENSE)
