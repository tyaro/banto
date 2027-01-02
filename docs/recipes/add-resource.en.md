# Recipe: Add a CRUD resource (the official procedure, using items as the model)

> The Japanese [`add-resource.md`](add-resource.md) is the source of truth; this English version follows it. If they diverge, the Japanese wins.

Created: 2026-07-18 (improvement-plan-2026-07.md P1-3; a deliverable that
followed from settling the "route-derivation method" of spec §14).

Intended reader: **both app authors (Track B) and template maintainers / AI
agents (Track A)**. This is the single official procedure for when you add a new
CRUD resource (e.g., `customers`), or when you replace the bundled demo `items`
with your own resource. When delegating resource addition to an AI, use this
recipe as the instructions directly.

## The decision on method (2026-07-18)

A resource's pages are, as the official rule, **copied and rewritten from the
full set of `items` routes, not auto-derived via a dynamic route
`[resource]`** (settling the open question of spec §14). Reason: it is
consistent with the template's "everything is deletable, understandable by
copying" policy (template-scope §1), and dynamic routes would add magic that
users cannot read through.

Updated 2026-11-13 ([ADR-0030](../adr/0030-resource-page.en.md)): still no dynamic route.
The screens moved into the shared components under `lib/resource/` (`ResourceListPage`,
`ResourceDetail`), so what you copy and write is **one definition (`resources/<name>.ts`) and
three routes**.

## Generating it (`pnpm banto add resource`, Issue #715)

The boilerplate of checklist steps 1-8 below is written by a generator.

```bash
pnpm banto add resource orders                       # a resource with a required `name` only
pnpm banto add resource orders --fields orders.json  # with a field definition
pnpm banto add resource orders --dry-run             # print what it would write, write nothing
```

- `<name>` is snake_case and plural (`orders`, `purchase_orders`). It becomes the table
  name, the URL (`/api/<name>`), the Tauri commands (`<name>_list`, ...) and the audit
  `resource`.
- **The output is ordinary code.** There is no regeneration and no diff application: a
  second run with the same name finds the existing files and stops. Edit by hand afterwards.
- Right after generating, `cargo test`, `pnpm check` and `pnpm verify:architecture` pass.
- It works after `pnpm scaffold` with any preset (including `display`, which removes items).
- It writes: both migrations, the service, the REST routes, the Tauri commands, the
  two-path tests (denied included), the audit details, the ResourcePage definition, the
  three routes, the message keys (ja / en) and the nav entry. Optimistic locking
  (`version`) is on by default. CSV import and bulk delete are not generated.
- Insertions into existing files go to `[banto:add-resource:<slot>]` comments. If any is
  missing it lists every reason and writes nothing.
- **The audit log records only the fields you mark.** A field's value reaches an audit
  detail only with `"audit": true` in the field definition (default `false`, conventions
  §6); `detail.name` is the one `text` field marked `"title": true` (none by default).
  All three details (create / update / delete) are built from the single
  `<singular>_audit_fields` list, and a generated test checks that no unmarked value
  appears in any of them. The default resource (no `--fields`) marks its `name` with both.
- **Text fields ignore spelling variants in search by default.** `text` and `textarea` fields
  take an optional boolean `searchFold` (default `true`, `false` to opt out); see "Folding
  spelling variants in search" below.
- **The form and the Rust validation agree.** Text length (`max`) is counted in UTF-16
  code units after trimming, as `@banto/forms` does; a `date` must be a real calendar day
  (`2031-02-30` is rejected on both sides); a `number` is an integer within ±(2^53−1),
  and a side without `min` / `max` gets that bound in both the form schema and the Rust
  constants. `min` / `max` outside that range are refused. Keep larger values in a `text`
  field.
- **Names are checked before anything is written.** The resource name and each column
  name (the snake_case of `fields[].name`) may be at most 63 bytes (PostgreSQL silently
  truncates longer identifiers). Reserved words, names the template or the generated code
  already uses, and collisions between generated names (for example `products` with
  `"singular": "products_service"`, where the row type and the service type would both be
  `ProductsService`) are refused with the reason. Column names the database uses
  internally (PostgreSQL system columns such as `xmin` and `ctid`, SQLite's `rowid` and
  `oid`) cannot be avoided by quoting, so they are refused too. Labels and descriptions
  (the resource and each field, ja and en) may not contain `{` or `}`: inlang reads them
  as variables, and the generated calls pass no arguments.

- **Machine tokens are off by default.** With `"machineTokens": true` (a boolean at the top level
  of the definition) the REST routes also accept machine tokens; see the next section.
- **The trash is off by default.** With `"trash": true` a delete goes to the trash and a restore
  route is generated; see "Keeping deleted rows in the trash" below.
- **No bulk edit by default.** With `"bulkEdit": ["status"]` (field names at the top level of the
  definition) the list can set those fields on many rows at once; see "Offering the bulk edit" below.

The field definition format (a JSON file close to `FormSchema`'s `fields`), the list of
generated files and the anchor table are in the Japanese
[add-resource.md](add-resource.md#生成器で足すpnpm-banto-add-resourceissue-715).
These sections are also only in the Japanese version:
[optimistic locking](add-resource.md#楽観ロック任意issue-638),
[shared list views](add-resource.md#一覧の共有ビューissue-1312) and
[list views with arguments](add-resource.md#一覧のビューに引数を持たせる任意issue-882).

### Accepting machine tokens (`machineTokens`)

With `"machineTokens": true` these routes of the resource also accept a machine token (#1295; the
server needs `BANTO_MACHINE_TOKENS=1`, see [v15-features.md](v15-features.md), in Japanese):

| Operation                                             | Required role    |
| ----------------------------------------------------- | ---------------- |
| `GET /api/<name>/{id}`, `POST /api/<name>/list`       | viewer and above |
| `POST /api/<name>`, `PUT` / `DELETE /api/<name>/{id}` | editor and above |

> **Warning**: a token cannot be limited to one resource. Once enabled, **every token already
> issued also works on this new resource, with the same role**. Check the issued tokens and their
> roles first, and revoke the ones that should not reach it.

- Only the five routes in the `MACHINE_ROUTES` list of the generated `rest/<name>.rs` accept a
  token. A route you add later answers `401` to a machine token until you list it.
- Role checks and audit entries are the same as for a person. The audit actor has the kind
  `machine` and the token name.
- Only REST changes. Screens, the database, the Tauri commands and token issuing do not.
- Without the key, or with `false`, the output is the same as before.

There is no regeneration, so to **add this to a resource you already generated**, edit it by hand.
Use a `rest/<name>.rs` generated with `machineTokens: true` as the model (generate into a copy of
the repository and compare). `rest/items.rs` uses the same shared middleware.

1. Make sure your `banto-server` has `routes::machine_tokens::require_auth_or_machine` (if not,
   raise the dependency tag first).
2. In `core/src/rest/<name>.rs`, import `require_auth_or_machine`, `MachineAccess` and
   `MachineTokens`, and add the `MACHINE_ROUTES` list (pairs of method and path, the path written
   exactly as in `.route`).
3. In both the read and the write router, replace `from_fn_with_state(auth, require_auth)` with
   `from_fn_with_state(MachineAccess { auth, tokens, routes: MACHINE_ROUTES }, require_auth_or_machine)`.
   Keep the `RoleGuard` layer and `record_write` as they are.
4. Add a `tokens: MachineTokens` parameter to `<name>_router` and the two routers, and remove the
   unused `require_auth` import.
5. In `resources_router` (`core/src/rest/mod.rs`), pass this to `<name>_router`:

   ```rust
   banto_server::routes::machine_tokens::MachineTokens::from_env(
       &crate::settings::SettingsService::new(resources.db().clone()),
   ),
   ```

6. Copy the generated test `machine_tokens_follow_their_role_and_stop_when_revoked` and run
   `cargo test`.

Do not list a route guarded by a per-user permission (`require_permission`): a machine token has no
permissions, so it cannot pass.

### Keeping deleted rows in the trash (`trash`)

With `"trash": true` a delete of the resource goes to the trash (#1361) and can be restored. The
trash table, the retention period (30 days), purging and the admin's trash screen are part of the
template already; a generated resource uses them.

| What changes | How                                                                                                                                                                         |
| ------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Service      | `with_trash()`, `uses_trash()`, `delete_as(id, version, deleted_by)` (the removed row and its trash id), `restore(trash_ids)`. `delete_returning_previous` keeps its shape  |
| REST         | `DELETE /api/<name>/{id}` still answers `204`, now with the header `X-Banto-Trash-Id`. New: `POST /api/<name>/restore` (`{ trashIds }` -> `{ restored }`, editor and above) |
| Tauri        | `<name>_delete` answers `{ trashId }`. New: `<name>_restore` (argument `trashIds`)                                                                                          |
| Wiring       | `.with_trash()` in `AppResources::new`, one line in `AppResources::trash_users()`, the route table rows, `DUAL_PATH` of `verify-architecture`                               |
| Screens      | `trash: true` in the definition: a single delete is no longer confirmed and its toast offers "undo"; the row also shows up in the admin's trash screen                      |

- The copy is made from the row the delete actually removed, in the same transaction. A stale
  version (`409`) or a missing row (`404`) puts nothing in the trash.
- A restored row has the same `id`, `version`, `updated_at` and values. One request restores all
  of its rows or none: an id that is not in the trash is `404`, a taken `id` or unique value is
  `409`, a copy that no longer fits the row type is `422` (`field`: `trashIds`), and no id, more
  than 1,000 ids or the same id twice is `400`.
- After a field is renamed or removed, older copies are refused (`422`) rather than restored without
  the value (`deny_unknown_fields` on the row type); `#[serde(alias = "oldName")]` reads them. An
  added optional field reads as empty, an added required one needs `#[serde(default)]`.
- One `restore` audit entry per request (row ids only, nothing of the copies).
- The name shown in the trash list is the field marked `title: true`, or the row id when there is
  none (only an admin can read the trash list).
- It works together with `machineTokens`. A machine token's delete goes to the trash under the
  token's name; the restore route is not in `MACHINE_ROUTES`, so a machine token gets `401`.
- Nothing is added to the demo (InMemory): there the delete is confirmed and final, as before.
- Bulk delete is not generated.
- Without the key, or with `false`, the output is the same as before.

The generator copies the parent row only, so do not use it for a resource with child rows
([line-items.md](line-items.md), in Japanese), and a resource with attachments needs the extra
wiring `items` has. How to add the trash to a resource you already have, and what to check after a
purge, is in the Japanese
[add-resource.md](add-resource.md#ごみ箱を使うtrash).

### Offering the bulk edit (`bulkEdit`)

With `"bulkEdit": ["status", "assignee"]` (names of `fields[].name`) the fields named can be set to
one value on every selected row of the list in one step (#1362). The screens (the "Edit selected"
button of the selection bar and its dialog) are part of the template already; a generated resource
uses them. The rules are those of the sample `items`
([design note](../design/bulk-edit-design.md), in Japanese).

| What changes | How                                                                                                                                                                 |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Service      | `bulk_update(&BulkUpdateRequest)`, the type `<Row>BulkChanges` holding only the fields that may be set, `<singular>_bulk_update_audit_rows`, `MAX_BULK_UPDATE_ROWS` |
| REST         | New: `POST /api/<name>/bulk-update` (`{ kind: "ids", items: [{ id, version }], changes }` -> `{ updated, unchanged }`, editor and above)                            |
| Tauri        | New: `<name>_bulk_update` (the argument `request` is the JSON REST takes as its body)                                                                               |
| Wiring       | The command's registration, the route table row, `DUAL_PATH` of `verify-architecture`                                                                               |
| Screens      | `bulkEdit: [...]` in the definition; the dialog lists the fields in the order written                                                                               |

- **Do not name a field whose value must be unique.** Every row gets the same value, so with two
  rows or more the unique constraint fails and nothing changes. Neither the generator nor the
  screen's definition can tell that a field is unique. Leave out fields that should differ by row
  (a name, a number) too.
- A request names 1 to 1,000 rows by `id` and `version` (**the version is required**) and the
  fields to set. No row, more than 1,000, the same `id` twice, no field or a row without a version
  is `400`.
- A field that is not in `bulkEdit` is `400` when it is in `changes` (`id`, `version`, `updatedAt`
  and typos included): editing the screen's definition does not widen what the server accepts.
- One request changes all of its rows or none. A stale version or a missing row (also one in the
  trash) is `409`. Each row is checked **as it would be after the change** with the function a
  single update uses; one failure is `422` - on the field when the request sets it, on `items`
  (with the row's `id` in the message) when the row already broke a rule on another field.
- **A field that is not sent is left alone; `null` empties it**, where the field may be empty: an
  optional text or textarea becomes the empty string, an optional number or date becomes NULL. For
  a required field and for a checkbox `null` is `400`. Text is trimmed as in a single update.
- A row that already has the values is not written: its version, date and audit trail do not move
  and it is counted in `unchanged`. Only a written row gets a new version.
- Rows are locked in ascending order of `id`, so two bulk operations never wait for each other in
  opposite orders. Keep that order in bulk operations you add.
- One change event (`ResourceChanged`) for a request that wrote a row; none otherwise.
- **The audit log grows by one row for each row written** (`action: "update"`, the detail of a
  single update plus `bulk: { id, count }` shared by the rows of one request; only fields marked
  `audit: true` are recorded). A hundred bulk edits of 1,000 rows reach the default retention
  (100,000 rows): review the retention settings if the bulk edit is used a lot.
- It works together with `machineTokens`: the route is not in `MACHINE_ROUTES`, so a machine
  token gets `401`. It works together with `trash`: a row in the trash is a missing row (`409`).
- Nothing is added to the demo (InMemory); when you add demo data, pass `bulkUpdate` in the seed
  too (`itemsDemoBulkUpdate` in `resources/items.ts`).
- Bulk delete (`bulkDelete` of the definition) is not generated.
- Refused before anything is written: not an array, empty, an entry that is not a string, a name
  twice, a name that is not in `fields`, a field the generator always adds (`id`, `updatedAt`,
  `version`), and a required number whose `min` equals its `max`.
- Without the key the output is the same as before.

To add a field later, edit three places: `<Row>BulkChanges` in `core/src/<name>.rs` (the field and
`is_empty`, `sets`, `applied_to`, `differs_from`), the `SET` part of `bulk_update_in_tx!` in the
same file, and `bulkEdit` in `src/lib/banto/resources/<name>.ts`. To add the bulk edit to a
resource you already have, follow `items` and a file generated with `"bulkEdit"`.

CI checks generate-then-build (`Generate resource → check` in `template-acceptance.yml`): it
generates `orders` from `scripts/fixtures/add-resource/orders.json` (all five types, required and
optional, `audit`, `title`, min/max; no `bulkEdit`), `sensors` from `sensors.json`
(`machineTokens: true` and `bulkEdit`), `memos` from `memos.json` (`trash: true` and `bulkEdit`)
`gauges` from `gauges.json` (all three), and three small ones without `bulkEdit` - `probes`
(`machineTokens` only), `labels` (`trash` only) and `valves` (both) - into a clean copy, then runs `pnpm verify:architecture`,
`pnpm --filter admin-template check`, `cargo test` (core and src-tauri), and the
trash of `memos` and `gauges` and the bulk update of `memos` on PostgreSQL (`generated_pg.rs` in
the same folder). Finally it runs `pnpm build`,
builds `banto-serve`, and runs `pnpm e2e:add-resource` (`e2e/tests-add-resource/`): first-run
setup, open the `orders` list from the nav, create one record through the form, see the row in the
list; then delete a `memos` record on screen, press "undo" and see it back in the list; then
select the `memos` rows, use "Edit selected" and see the values changed
(Playwright). That spec only works in a generated copy and is not part of the regular
`pnpm e2e`.

## Checklist (in order of execution)

Proceed Rust side → frontend side. The shortest path is to copy and rewrite the
file in the "Model" column of each step.

| #   | Step                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | Model (the items implementation)                                                                                         |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| 1   | Add a migration (sequentially-numbered SQL, conventions §11)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | `apps/admin-template/core/migrations-sqlite/0001_items.sql` (+ the Postgres version in `migrations-postgres/`)           |
| 2   | Add the service layer (Clone + BantoError + sqlx, no tauri/axum dependence. Whitelist the sort/filter columns with `column_map()` — conventions §2, §6)                                                                                                                                                                                                                                                                                                                                                                                                                       | `apps/admin-template/core/src/items.rs`                                                                                  |
| 3   | Add the REST route (authorization/audit via `RoleGuard` + `record_write` — conventions §1)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | `apps/admin-template/core/src/rest/items.rs` (copy it to create `rest/<yours>.rs` and register it in `rest/mod.rs`)      |
| 4   | Add the Tauri command (`require_role` + `audit.record(...)` — **the same** authorization/audit as REST)                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | the `items_*` commands in `apps/admin-template/src-tauri/src/lib.rs` and `AppState.items`                                |
| 5   | **Two-path authorization symmetry tests** (success for the allowed role + a denied record, both REST/Tauri. Read operations are not audited — conventions §1)                                                                                                                                                                                                                                                                                                                                                                                                                 | `rest/tests.rs` / each service's `#[cfg(test)]`                                                                          |
| 6   | Confirm audit events (that every mutating operation passes through `record_write`/`audit.record`. Do not put secrets in detail — conventions §6)                                                                                                                                                                                                                                                                                                                                                                                                                              | same as above                                                                                                            |
| 7   | Frontend: resource definition + schema registration (write an `AppResourceDefinition` with `defineResource({...})` in `resources/<yours>.ts` and add it to the array in `resources/index.ts`. `nav` decides the navigation, `list` the load modes (load-all reads at most 20,000 rows and says so past that) and column tuning, `csv` the CSV export and import. Permissions come from `capabilities` and the role through `resourcePermissions` — ADR-0030 §3, §5)                                                                                                           | `apps/admin-template/src/lib/banto/resources/items.ts` · same `resources/index.ts`                                       |
| 8   | Frontend: three routes (thin files calling `<ResourceListPage resource={…}>` for the list and `<ResourceDetail>` for `[id]` and `new`. The nav entry, page titles and the "New <label>" command are derived from the definition, so `navigation.ts` is not touched. List columns are derived from the schema; hand-write only `overrides` in `list.columns` — M23)                                                                                                                                                                                                            | `apps/admin-template/src/routes/(app)/items/` (`+page.svelte` · `[id]/+page.svelte` · `new/+page.svelte`)                |
| 9   | (If needed) CSV import: write the import API client (`DataProvider` has no import entry point) and give the definition `csv.import` with `run` (map the rows to the API type and send them), `rules` (the import rules text, shown as the import button's title and in the confirmation panel) and `available` (false in demo mode). Required columns and the preview table default to the schema's `required` fields; use `idType: 'string'` for string ids. Import is offered only when `capabilities` has both `create` and `edit`. Also a dashboard panel · one E2E smoke | `importItems` in `itemsAdmin.ts` · `csv.import` in `items.ts` · `src/lib/banto/dashboard.ts` · `e2e/tests/smoke.spec.ts` |

If you also want it in the standalone browser demo (InMemory), add generated
data to `src/lib/banto/sampleData.ts` (optional; a feature not shown in the demo
follows the "demo explicitly refuses" of conventions §10).

To show a count on the navigation entry (such as "3 overdue"), see [nav-count.md](nav-count.md) (Japanese only).

## Keeping a list's filters and sort (optional, Issue #215)

To keep a list's filters, sort and the row opened last across a list →
detail → save → list round trip, use `@banto/admin-core`'s list view state
API (reference: the shared list part `lib/resource/ResourceListPage.svelte` and the shared detail part
`lib/resource/ResourceDetail.svelte`).

- The list page takes `const scope = currentSessionScope()` when it is
  created and passes it to every call (`loadListViewState`,
  `saveListViewState`, `loadLastOpenedId`, ...). The detail page calls
  `saveLastOpenedId(scope, resource, id)` on mount and
  `noteLastEditedRecord(scope, ...)` after a successful save (with the
  `scope` taken before the save started - nothing is written if the session
  changed meanwhile).
- State is saved with its owner (the signed-in account, or the public
  viewer) and only restored for the owner confirmed now. Since v2.0.0 the
  session is confirmed in one place, the SessionController (tyaro/banto#260,
  ADR-0016), and the template already has the wiring this relies on:
  `(app)/+layout.ts`'s `load` confirms with
  `resolveSettled(getSessionController())` (`grantFallback` for a
  `none`) and returns the generation it confirmed; `(app)/+layout.svelte`
  re-runs the loads and rebuilds the page when the generation changes
  (wiring ①); `#lib/session.svelte.ts`'s `sessionStore` is `$derived` from
  `controller.snapshot`; the logout confirms with `resolveSettled()` after
  `logout()` (`#lib/banto/logout.svelte.ts`). A custom `AuthProvider`
  implements `resolve()`, `credentialRevision()` and `onCredentialChanged()`
  (`resolve()` rejects when it cannot answer - the contract in
  `provider.ts`). Without it, list state is never saved or restored (no
  confirmed owner), or the previous session's screen survives a session
  change (no rebuild).

The session design is [session-controller-design.md](../design/session-controller-design.md) §6.1 (Japanese).

## Bulk delete (optional, Issue #713)

Deleting the rows selected in the list with one request, by id and `version`.
The model is items (`ItemsService::bulk_delete`, `items_bulk_delete` in
`rest/items.rs`, `items_bulk_delete_body` in `src-tauri/src/lib.rs`).

- **Backend**: one transaction, all or nothing. Read every row first; a
  missing row or a different `version` is `BantoError::Conflict` and nothing
  is deleted. An empty target, a repeated id or more than the limit (items:
  `MAX_BULK_DELETE_ROWS` = 1,000) is `BantoError::BadRequest`. REST is
  `POST /api/<resource>/bulk-delete` (the body is the target, the answer
  `{ deleted }`), Tauri is `<resource>_bulk_delete`; both use the role floor of
  the single delete, write ONE audit row per request
  (`action: "bulk_delete"`) and are declared as a pair in `DUAL_PATH`
  (`scripts/verify-architecture.mjs`, conventions §1).
- **Provider**: `DataProvider.deleteMany?.(resource, { kind: 'ids', items: [{ id, version }] })`.
  **The HTTP and Tauri providers return `deleteMany` for every resource** (they
  only build the URL / command name from the resource name), so the method
  being there does not guarantee that the resource supports it. State it in the
  resource definition (`lib/banto/resources/<name>.ts`) with
  **`bulkDelete: true`** - only for a resource whose backend has the steps
  above (items is the only one).
- **Row selection** (`ResourceListPage`, #1354): the row checkboxes and the bulk
  bar are shown when the list offers either the bulk delete (below) or the CSV
  export (`csv.export` in the definition, and the read permission).
- **Export of the selected rows** (#1354): with one row or more selected, the
  "…" menu also has "Export N selected as CSV" (no delete permission needed). It
  reads like "Export CSV" (every matching row) and keeps the selected ids, so the
  order is the list's and the values are those at the time of the export. Rows
  deleted since, or no longer matching the conditions, are left out and counted
  in a notice; with none left no file is written. The item is not shown while
  "all matching" is selected ("Export CSV" writes the same).
- **Bulk delete** (`ResourceListPage`): "Delete N" in the
  bulk bar is shown only when all three hold - `bulkDelete: true`,
  `provider.deleteMany`, and the delete permission (`bulkDeleteOffered`). After
  the confirmation it calls `deleteMany` once.
  - The `version` sent is the one the row had **when it was selected**: in
    server mode a selected row can leave the loaded window.
  - "Select all matching" (server mode) first pages through `getList` with the
    list's conditions (the grid's filters and sort, and the page's search
    term), collects the ids and versions, confirms that count, and deletes
    those ids. Over 1,000 rows it asks the user to narrow the list instead.
  - The session is captured before the confirmation and compared right before
    the request; nothing is sent after a logout or another login.
  - A conflict deletes nothing and keeps the selection. The decisions are pure
    functions in `lib/resource/bulkDelete.ts`.

## Bulk edit endpoint (optional, Issue #1362)

Sets the same values on the selected records. With `bulkEdit` in the
definition, `updateMany` on the provider and the edit permission, the bar of a
selection shows "Edit selected" (the dialog, `lib/resource/BulkEditDialog.svelte`,
is shared: nothing to write per resource).

- **Generated resources**: `"bulkEdit": [...]` in the field definition writes
  the backend and the definition below (see
  [Offering the bulk edit](#offering-the-bulk-edit-bulkedit) above).
- **Backend**: `POST /api/<resource>/bulk-update` and `<resource>_bulk_update`.
  Follow `items`: a type that holds only the fields that may be changed.
- **Provider**: the optional `DataProvider.updateMany?.(resource, { kind: 'ids', items: [{ id, version }], changes })`.
  The `version` is required; the answer is `{ updated, unchanged }`. The HTTP
  and Tauri providers return it for every resource, so the method being there
  does not guarantee support.
- **Definition**: `bulkEdit: ['status']` names the fields the backend accepts.
  `readonly`, computed, `file` and `dependsOn` fields, and fields another
  field's `dependsOn` names, throw when the resource is defined. Unique fields
  cannot be told from the definition: leave them out.
- **Failures**: 400, 401, 403, 409 and 422 changed nothing. After a 500, a lost
  connection or an unreadable answer the result is unknown: read again and do
  not resend on your own (`bulkEditFailureOf` in `lib/resource/bulkEdit.ts`).

## Duplicating a record (optional, Issue #1359)

With `duplicate` in the resource definition, the detail form (the page and the list's drawer)
gets a "Duplicate" button, and the list's rows get a context menu "Open" / "Duplicate"
(right-click, long press, Shift+F10). Both only for roles that may create. "Duplicate" opens
`<path>/new?from=<id>`: a create form filled with the saved values of that record. Nothing is
created until the user saves, and saving is a normal create (no server change). `items` and
generated resources have `duplicate: true`.

- Not copied: `id`, `version`, `readonly` fields, columns outside the schema, and `password` and
  `file` (attachment) fields. They open with the schema's default (`default` and so on).
- **List the fields that must not be repeated (unique ones) in `exclude`**:
  `duplicate: { exclude: ['code'] }`. Otherwise saving the copy as it is fails on the unique
  constraint.
- On those list rows the browser's own context menu no longer appears.

To turn it on in an existing derived app (both are needed):

1. Add `duplicate: true` (or `{ exclude: [...] }`) to the resource definition.
2. In `routes/(app)/<resource>/new/+page.svelte`, pass `?from=` as `copyFrom`. The (app) layout
   does not rebuild the page for a query change, so wrap it in `{#key}`.

```svelte
<script lang="ts">
	import { page } from '$app/state';
	const from = $derived(page.url.searchParams.get('from'));
</script>

{#key from}
	<ResourceDetail resource={ordersResource} id={null} copyFrom={from} />
{/key}
```

## A key the schema has no field for, in the detail form (optional, Issue #1360)

For a part of the record that cannot be a schema field and is saved with it (line items,
`lines`), list it in the resource definition's `extraKeys`. The detail form (the page and the
list's drawer) keeps its value next to the fields' values, draws it between the fields and the
save button, and takes it into the unsaved-changes warning, the check before a save, the conflict
(409) dialog and duplicate. Only the functions and components in the definition know what the
value is (rows, `id`s, a total); `lib/resource/` just calls them. A resource without the option
is unchanged.

```ts
extraKeys: [
	{
		key: 'lines',
		label: () => m['quotes.lines'](),
		// The editor. Props: ExtraKeyFormProps (value, errors, disabled, readOnly, onChange).
		// With readOnly (a role that may not save) show text, without inputs and buttons
		form: QuoteLines,
		// Same content? (default: the same JSON)
		equals: (a, b) => sameLines(a, b),
		// Checked before a save, and before the re-send after a 409. On a create form nobody
		// touched yet the value is undefined. Names as the server's (`lines` or `lines.1.quantity`)
		validate: (value) => lineErrors(value),
		// The conflict dialog: one line, and the contents to compare
		summary: (value) =>
			m['quotes.linesSummary']({ count: rows(value).length, total: totalOf(value) }),
		detail: QuoteLinesView,
		// "Mine", re-sent against their record: drop the id of rows they deleted
		rebase: (mine, theirs) => withoutGoneIds(mine, theirs),
		// Duplicate: drop the ids (omitted = the key is not copied)
		duplicate: (value) => rows(value).map(({ id: _id, ...rest }) => rest)
	}
];
```

- **The editor** (`form`) shows `value` and calls `onChange(newValue, remainingErrors)` on every
  change (build a new array / object; do not change the old one in place). The second argument
  is this key's errors that **still stand**, under their names for the new value (deleting a row
  shifts the indexes after it); omitted, all of the key's errors are cleared. `errors` carries
  the errors of `validate` and the server's (`lines.1.quantity`) by name: **show all of them**
  (no field does). `disabled` is `true` during a save and for a role that may not save (a
  viewer): show the value, do not let it be edited.
- **Focus**: when a save stops on errors, no field has one and this key does, the component's
  `export function focusError()` is called if it has one; move to the first invalid input. When a
  field has an error too, the form moves to the field.
- **Keep the value's shape stable**: the unsaved check compares JSON (not `equals`), so hold the
  value with the key order and types it was read with. The value arrives as a `$state` proxy:
  copy it with `$state.snapshot` or a spread, not `structuredClone`.
- **409**: a change by the other person to this key alone opens the dialog too (nothing is
  re-sent on its own). Rows are not merged: per key, "theirs" or "mine". The rules are the
  fields' (not listed unless they changed it; where you did not change it, the per-field choice
  starts on theirs).
- **A key that was not read is not an empty one**: an edit form whose record came without the key
  does not draw the editor and does not send the key (make the server leave the key alone when it
  is not sent). A conflict's `current` without the key is read again, and if it is still missing
  nothing is re-sent: the input stays and a message says so. **`getOne`, a conflict's `current` and the
  response of a save must return the key.** Without it in the response, a drawer that stays open
  does not know the `id`s the new rows got, so the record is read again (one more request).
- **The list never sends it**: cell edits and the CSV import send the schema's editable fields
  only. List rows do not need the key.
- **`key`** must not be a schema field name, `id` or `version` (an error at start). It cannot be
  named in a schema `dependsOn` (field names only): compute what follows from it (a total) inside
  the editor, and let the saved response replace it.

To build a parent with line items end to end (migration, service, both transports, screen and
tests), see [line-items.md](line-items.md) (Japanese only).

## Printing (optional, Issue #1367)

To print one record and a list with `@banto/report`, see [print-reports.md](print-reports.md) (Japanese only).

For draft / submitted / approved states that change only through their own routes, see
[approval-workflow.md](approval-workflow.md) (Japanese only).

## Verification

```bash
pnpm check     # frontend lint/types
cargo test     # service layer + REST tests (:memory: SQLite)
pnpm e2e       # smoke (starts banto-serve; if you added an E2E)
```

`src-tauri` can sometimes not be compiled in the sandbox environment
(AGENTS.md). In that case, step 4 is covered by code review + the weekly Tauri
CI (improvement-plan P3-2), and state it explicitly as "verification not run" in
the completion report (AGENTS.md "Definition of Done").

## What you must not do (the relevant sections of conventions.md)

- Add a command to only one path (REST or Tauri) (§1)
- Bring axum/tauri/RBAC into the service layer (§2)
- Use a field name originating from the frontend in SQL without passing it
  through `ColumnMap` (§6)
- Put a password/token into audit detail (§6)
- Write a raw color value in a component's CSS (§9)

## Full list of files involved in `items`, and the `sqlx::migrate!` caveat

The Japanese [add-resource.md](add-resource.md) also carries the per-layer
table of every file that makes up the `items` demo (the deletion / replacement
target) and the note that only one crate may call `sqlx::migrate!` against the
same database pool (`_sqlx_migrations` is per-database, so two migrators collide
with `VersionMismatch`/`VersionMissing`). Both moved there from the README on
2026-10-08.

## What the list's CSV export does not guarantee

The list's CSV export reads every matching row in pages and exports nothing when it sees the rows
move while it reads. It is not a strict snapshot of one moment, though: an equal number of rows added
and deleted inside the range already read, or a row updated there, goes unnoticed (use a backup when
you need an exact copy of one point in time).

## Writing work that needs every row (Issue #1324)

Totals, reports, exports, reconciliation with another system — work that needs **every** row matching
its conditions is written like this.

- **Do not omit `pagination`.** An app without a row limit returns every row when it is omitted, but
  once a limit is set (below) such a request is refused with an error.
- **When you need every row, read in pages with `readAllRows`**
  (`apps/admin-template/src/lib/resource/exportRows.ts`). Use the rows only when the result is `ok`,
  not on `changed` (the data moved while it was read) or `stopped` (`isActive` returned `false`); a
  failed request rejects. The CSV export and the daily report (`routes/(app)/items/report`) do this.
- **For rows that stay on screen**, read up to `ROW_READ_LIMIT` in one request and, when
  `rowsTruncated` says rows were left out, say so on the screen (`lib/resource/rowLimit.ts`).
- `readAllRows` is not a snapshot of one moment (the same limits as "What the list's CSV export does
  not guarantee" above).

In a derived app, find the places that read a list and check for each whether it passes `pagination`
and whether it expects every row.

```bash
# Frontend (the DataProvider and the list composables)
grep -rnE "getList|createListResource|createSnapshotListResource" src
# Rust (direct calls of the services)
grep -rnE "ListParams::default\(\)|pagination: None" src-tauri crates --include=*.rs
```

Clients that call the API directly (`fetch`, `invoke`) do not match these; check them separately.

### A row limit for lists (set by the app)

**There is no limit by default.** An app that sets none keeps the risk that a request without
`pagination`, or with a huge `limit`, produces a very large response and loads the server. Set the
limit on the server side (Rust), where the service is built (both `banto-serve.rs` and
`src-tauri/src/lib.rs`). It applies to REST and Tauri alike.

```rust
let items = ItemsService::new(db.clone())
    .with_events(events.clone())
    .with_max_rows(20_000);
// The audit log has the same method (the template's viewer reads 200 rows at a time; the CSV export
// bounds its own read and is not affected)
let audit = AuditLogService::new(db).with_max_rows(1_000);
```

- **With the template's screens, keep the limit of items and the like at 20,000 (`ROW_READ_LIMIT`) or
  above.** The screens and `readAllRows` ask for up to 20,000 rows in one request.
- A request over the limit is not cut short: it is refused with `BadRequest` (400 on REST). The fix is
  on the caller's side: pass `pagination` with a `limit` at or below the maximum and read in pages
  (for `readAllRows`, set `pageSize` at or below it).
- A service of your own adds `.max_rows(n)` to its `column_map()` (`apply_list_params` then refuses).
  If it runs `COUNT(*)` before the rows, call `ColumnMap::check_row_limit` first.

## Folding spelling variants in search (optional, Issue #1357)

A folded column compares both the value and the search term in folded form, in the quick search
and in the `contains` / `startsWith` filters: `ｱﾌﾞﾗ`, `あぶら` and `アブラ` find each other, and so do
`Ａ１` and `a1` (half-width / full-width kana and letters, hiragana / katakana; the exact range is in
section 3 of the [design note](../design/search-normalization-design.md), Japanese). `eq`, `in`,
`between` and sorting do not change. The sample folds `name` of `items`, `title` and `customer` of
`quotes`, and `title` of the trash (the audit log columns are codes and ids, so they are not folded).

**Set all three on the same column**, or the server and the screen disagree (the list screen uses the
column definition to decide whether a row just saved still matches, in server mode too).

| Where                                     | Setting                                                          |
| ----------------------------------------- | ---------------------------------------------------------------- |
| Server (`column_map()`)                   | `.folded_text_column("name", "name")` (instead of `text_column`) |
| Screen (`list.columns` of the definition) | `name: { searchFold: true }`                                     |
| Demo InMemory seed                        | `foldedFields: ['name']`                                         |

- **If you build the SQLite pool yourself** (not through `banto_storage::sqlite::connect` /
  `Db::connect_sqlite`), add this line, or searching a folded column fails with
  `no such function: banto_fold`:
  `.after_connect(|conn, _meta| Box::pin(banto_storage::sqlite::register_search_functions(conn)))`
  If the pool already has an `after_connect`, call the registration inside it instead of adding a
  second one: a pool keeps only one, and the later one replaces the earlier.
- The trash list folds only when the server says `TrashService::new(db).with_folded_search()` (off by
  default). The sample does so in `core/src/trash_wiring.rs`.
- Case is ignored only for ASCII and full-width letters: `É` and `é` are different characters.
- **It is not meant for large data.** No index is used and every row is read (a few hundred
  milliseconds for 100,000 rows with two columns on SQLite, as a rough guide; PostgreSQL was not
  measured).

### Resources written by the generator

`pnpm banto add resource` folds `text` and `textarea` fields **by default** (also the `name` of the
resource generated without `--fields`). Write `"searchFold": false` on a field to opt out. It writes
the server side (`folded_text_column` in `column_map()`) and the screen side (`searchFold: true` in
the definition's `list.columns`); it generates no demo (InMemory) data, so no `foldedFields` (list
the same columns if you add a demo seed yourself). The unit tests get
`search_ignores_spelling_variants` when a field is folded, or
`search_does_not_fold_spelling_variants` when every text field says `false`. The `title` column of
the trash list follows the trash list's own setting (`with_folded_search()` above), not the field's.

The generator does not regenerate, so **to turn it on or off afterwards, edit by hand, on both the
server and the screen**:

1. In `column_map()` of `core/src/<name>.rs`, swap `.folded_text_column(…)` (folds) and
   `.text_column(…)` (does not).
2. Add or remove `<field>: { searchFold: true }` in `list.columns` of
   `src/lib/banto/resources/<name>.ts`.
3. Fix or delete the generated test above to match (it looks at one particular field).
4. If you added a demo InMemory seed, keep its `foldedFields` in step.

Resources generated by an earlier version of the generator are unchanged; add 1 and 2 to fold them.

## Column mapping of CSV import

A header is matched first against the column's internal name (`price`), then against its on-screen
label (`価格`), both exact after trimming. A label shared by several fields is never matched: the user
picks one in the mapping table (the choices then show the internal names too). The ID is the exception: it is chosen automatically only
when the header is exactly `id` (an ID overwrites an existing record). Read-only columns such as
`updatedAt` are recognized and never imported.

"Change column mapping" on the confirmation panel picks the field for each CSV column (it starts open
when a column matches nothing). The import cannot run until every required field has a column.

After an import with no errors, the mapping is remembered on that device, per user and resource, and
used for the next CSV with the same header row (`lib/resource/csvMappingStore.ts`). Only header names
and field names are stored, for up to 10 header rows. An ID picked by hand for a header other than
`id` is not remembered. On a shared device users are not shown each other's mappings and do not
replace them. Unchecking "Remember this mapping" on the panel stores nothing for that import, and
"Forget the remembered mapping and match automatically" deletes it.

It is stored in the browser's localStorage, which is not a place for secrets (anyone who can use the
device can read it). Data rows are never stored, but the first row of a CSV without headers is
treated as the header, and stays if the mapping is remembered.

## Character encodings of CSV import

CSV import reads **UTF-8 (with or without a BOM) and Shift_JIS (CP932)**: UTF-8 first, then
Shift_JIS (the confirmation panel says so). Any other file (UTF-16 and so on) is not imported.
A short Shift_JIS file whose only Japanese text is half-width kana can also be valid UTF-8 and is
then read as UTF-8 (check the preview for garbled text). The message CSV
([message-overrides.md](message-overrides.md)) accepts UTF-8 only.

When saving from Excel, prefer **"CSV UTF-8 (Comma delimited)"**. With "CSV (Comma delimited)" (Shift_JIS), Excel can
write a cell that contains both Japanese text and `"` with wrong characters (seen with Excel 16.0 build 20625: the `と` of
`改行"と` becomes another character). The file is already wrong when saved, so the import cannot repair it.

## Showing timestamps

Values from `datetime('now')` / `now()::text` are **UTC**, and the SQLite form has no zone mark (`new Date()`
would read it as local time). On screen, use `formatStoredDateTime` from `lib/banto/dateTime.ts`, e.g. in a
column's `format` (the value is unchanged, so copy and CSV keep the stored text). If you filter that column by a
day range, send the `filters` through `localDayFiltersAsStored` (see `auditLogAdmin.ts`). Not for day-only columns.

## When deleting items

Once the replacement with your own resource is done, the full set of files in
the "Model" column above becomes the deletion target (just trace it in reverse).
If you use the attachments items-demo wiring, the attachments steps in
[remove-optional-assets.md](remove-optional-assets.md) (Japanese) come first.
