# Banto maintainer conventions — invariants you must not break

> The Japanese [`conventions.md`](conventions.md) is the source of truth; this English version follows it. If they diverge, the Japanese wins.

Intended reader: **people who maintain and extend the template itself**
(Track A). Procedures for users building their own app from the template live
on the [README](../README.md) side (Track B). For the distinction between the
two tracks, see
[README "Documentation comes in two tracks"](../README.md#ドキュメントの2トラック).

Positioning: this collects, in one place, the "why we write it this way" rules
that used to be scattered across the doc comments at the top of each module, so
they can be referenced every time a feature is added. The items written here
are limited to **invariants that machines (lint/types/CI) cannot fully enforce,
and are upheld by review**. General language style (naming, formatting) is
delegated to eslint/prettier/clippy/rustfmt and is out of scope here.

The three categories of documentation (added 2026-07-19, improvement-plan
P4-7): the "why" is divided into three roles — **code comments** (local reasons
that only make sense in place) / **this document** (cross-cutting invariants =
rules to uphold) / **[ADR](adr/README.en.md)** (design decisions that chose one
option by comparing alternatives = why that rule was made). Where the "why"
behind an invariant here involves a comparison of alternatives, it can be
traced from the corresponding ADR (e.g., §1 · §2 →
[ADR-0001](adr/0001-rest-tauri-two-path-symmetry.en.md), §3 →
[ADR-0002](adr/0002-minimal-dependencies.en.md)). Do not write the same "why"
in two places.

Machine checks (added 2026-07-19, improvement-plan P3-5): the machine-checkable
items in this document are checked by `pnpm verify:architecture`
(`scripts/verify-architecture.mjs`, enforced in the CI frontend job). Such
items are annotated **[machine-checked]** in each section — everything else
continues to be upheld by review. Intentional exceptions are managed as a pair:
a justification comment in the code + an allowlist (with reasons) in the script.

Deletability: this document is a Track A asset. If you **hard-fork and evolve
independently** without tracking upstream, you may delete it wholesale
(following the template's "everything is deletable" policy). Keep it if you keep
tracking upstream / keep maintaining the template.

How to reference: because line numbers change, this document references by
**file + symbol name + spec section** as a rule. The actual code is the primary
source; if there is a discrepancy, the code wins.

---

## 1. Decision symmetry between REST and Tauri [machine-checked: existence of both paths for mutating operations]

Every mutating operation (create/update/delete/restore/purge/import/login/logout)
**passes through the same authorization and the same audit on both the REST and
Tauri paths**. Only the origin (`"rest"` / `"tauri"`) differs.

- REST: `RoleGuard` / `require_role_at_least` + `record_write` in
  `banto-server` `routes/mod.rs` (moved from `admin-template-core` `rest/mod.rs`
  in V2 theme C PR-C4; the app-side `rest/items.rs` · `rest/attachments.rs`
  import and use these).
- Tauri: `require_role` in `src-tauri/src/lib.rs` (its doc comment states
  "mirrors REST's `RoleGuard`") + `audit.record(...)` in each command.
- The correspondence table is in the module doc of `rest/mod.rs` (spec M14).
- **Read operations (list/get) are not audited on either path.** A denied
  record is written only for "authenticated but insufficient role." No-session
  (Unauthorized) is not recorded — this decision, too, is aligned on both
  sides.

**The layer that detaches writes from the connection exists on REST only**
(Issue #793, [ADR-0035](adr/0035-detached-writes.en.md)). `BoundServer::serve`
runs POST, PUT, PATCH and DELETE to completion in their own task (no opt-out;
not idempotent). **An app that serves the same router on another listener as
well (a TLS listener of its own, say) sends that listener through
`BoundServer::from_listener(..).serve(..)` too** (never hand the router
straight to `axum::serve`: the writes arriving there would not be detached and
no stop would count them. Share the budget with `with_write_budget`, and stop
them together with `RunningServer::stop_all`. Keep the `RemainingWrites` a
replaced listener returned until they finish, and wait for them too at the
final stop. Issue #947, ADR-0035 §9). A Tauri command is not tied to a connection, so it needs no
layer. This is a difference of transport; the symmetry of authorization and
audit is unchanged. A new handler needs no wrapping, but **the order inside a
handler (commit -> revoke -> audit) is not fixed by the layer**. The rules of
that order (reviewed in S2 of Issue #793):

- **Authorization is decided when the guards pass.** A write that passed runs
  to the end even if its session ends afterwards (logout, account deletion,
  role change). Revocation takes effect from the next request.
- **Commit and revocation are one write.** A change that ends sessions (role,
  password) advances `auth_epoch` in the same `UPDATE` (never a separate
  statement). A change that closes a setting goes "persist the closed state ->
  revoke the issued tokens" ([ADR-0017](adr/0017-credential-less-grant.en.md) §2).
- **The audit actor is the snapshot taken when the request was authorized**
  (never looked up again after the write: if the session ended in between,
  there is no actor to find;
  [ADR-0034](adr/0034-owner-identity-builtin-admin.en.md) §3). The guard builds
  the audit actor (`AuditActor`: `actor_username`, `actor_id`, `actor_role`,
  `actor_kind`, `actor_uid`) once, from the session it let through.
  `actor_uid` is the account's `users.account_uid` (the assertion's `sub` for
  a joining app's session); a grant, the built-in `admin`, `local` and the CLI
  have none (NULL). It is a record only, never an input to authorization
  ([ADR-0042](adr/0042-shared-identity-assertion.en.md) decision §8). The one
  exception is "did I write this row" for record comments (the addendum of
  that ADR and of ADR-0034, Issue #1365). On REST `require_auth`
  attaches it to the request and a handler takes it with
  `Extension<AuditActor>` and passes it to `record_write`; on Tauri
  `require_role` returns it (`Caller`) and the command passes it to
  `record_ok`. A denial is recorded with the same snapshot. **One function
  decides the attribution** (`AuditActor::attribute`: it looks only at the mark
  the wiring put on the session, never at an id or a name, §10).
- **A handler that waits on the client after its guards decides again after
  the wait.** A body over 2 MiB is streamed to the handler after the guards
  have passed, so the client can take as long as it likes. **A route that
  accepts a body over 2 MiB** (one whose `DefaultBodyLimit` is raised; today
  `POST /api/backups/restore`, `POST /api/attachments` and
  `POST /api/items/import`) calls
  `banto_server::routes::recheck_role_at_least` once the body is in and
  writes only when it passes (and audits with the actor it returns). Such a
  route does not branch on the body's size: a small, non-streamed body is
  decided again the same way. **Raise the limit on that route's
  `MethodRouter` only** (`post(handler).layer(DefaultBodyLimit::max(..))`;
  on the whole router it would let the other writes, which do not decide
  again, accept a large body too). A route whose limit is not raised has its
  body received by the layer before the guards run, so it needs nothing. The
  router `pnpm banto add resource` generates does not raise the limit, so it
  needs nothing (apply the same rule when you raise it, e.g. for a bulk
  import). A Tauri command receives its arguments (file bytes included)
  before it calls `require_role`, so it needs nothing either. The second
  decision includes "the token is still valid when the lookup has finished"
  (`AuthState::authenticate` settles the token's presence, expiry and stamp
  under one lock after the account lookup).

When adding a feature: do not add a new mutating command to only one of the
paths. Always implement and test both paths + the denied case on both paths as
a pair (template-scope §6 checklist ④⑤).

**Machine check (`verify:architecture` rule 8, CR-1)**: that a mutating
operation exists on both the REST/Tauri paths is guaranteed by the `DUAL_PATH`
manifest + completeness check in `scripts/verify-architecture.mjs`. Unless you
add a new Tauri command / REST route to a classification (dual-path /
desktop-only / read), CI fails — so **the mistake of adding to only one path is
always caught**. For declared pairs, **rule 8 also cross-checks the role floor
(authorization level) on both paths** (CR-6: the `role` field of `DUAL_PATH`
plus `ROLE_READ` for reads). The only part outside the machine check is
**whether the audit records are identical** (same `AuditEntry` shape), which is
guaranteed by code + tests. The rationale for the desktop-only / read
classification is in maintainability-review-2026-07.md §3.

**Canonical audit shape** (outside the machine check = aligned by code + tests;
deviations were measured and fixed in maintenance-review-2026-08 §5.3):

- **`resource` follows the operation's target.** The audit-log *retention
  policy* config (`audit_config_get`/`apply`) reads/writes settings, not the
  audit log itself, so both its success and denial use `resource: "settings"`
  (only `audit-log/list`, which reads the log body, keeps `"audit_log"`). On
  REST this is done by splitting `audit_log_router` into a list guard and a
  config guard. Tagging denial and success alike lets an admin filtering by
  resource see refusals and successes in one bucket.
- **`entity_id` is "the target's real name".** Backup operations always use the
  backup file's real name (`backups_create` and restore-from-existing are
  `Some`; restore-from-upload has no server-assigned name yet, so `None` with
  the display name in `detail.fileName`).
- **A denial's `detail` may be asymmetric between paths.** REST carries
  `{method, path}` (a side effect of the RoleGuard middleware) while Tauri is
  `None`. A denial records an operation that did NOT run, so what matters is
  "who was refused which `resource`"; identifying the specific operation is
  unnecessary (an operation that ran leaves its `action`/`entity_id` on the
  success entry). This asymmetry is deliberate.
- **REST login does not record throttled (429) attempts** — `login_failed` is
  recorded only once the request reaches the argon2 verifier. This is a
  deliberate asymmetry to avoid audit-log self-DoS; the Tauri path (local
  input, no throttle) records every failure. The lockout itself is separately
  observable as rate-limiter state.
- **Credential-less auth endpoints must not amplify the audit log** (Issue
  #278). REST `POST /api/auth/logout` records only when it actually ended a
  session (actor resolved from a live token; no/invalid/revoked token records
  nothing; Tauri's `auth_logout` already records only when it cleared a
  session). The `login_failed` `actor_username` is caller-supplied and need not
  be a real account, so `users::bound_username_for_audit` cuts it to the
  creation limit (`MAX_USERNAME_LEN` = 32 chars) on a char boundary with a
  trailing `…` (REST and Tauri). A longer username skips the DB lookup in
  `UsersService::verify` and only pays the dummy hash (same answer and similar
  timing as an unknown user); throttle keys cap the username at 64 chars.
  Retention runs at startup / on list, so it is not a per-write cap; bounding
  these two write paths is what protects capacity.

## 2. The service layer knows nothing of tauri / axum / RBAC / HTTP [machine-checked: tauri/axum non-dependence only]

All services (`ItemsService` / `AuditLogService` / `BackupService` /
`SettingsService` / `UsersService` / the `AttachmentsService` of
`banto-attachments`) keep the same shape:

- `#[derive(Clone)]` (`Db` (an enum wrapper over an Arc-backed pool) /
  `broadcast::Sender` / `PathBuf` are Arc-backed or read-only, so cloning is
  cheap).
- Return `Result<_, BantoError>`. Do not depend on `tauri` / `axum`.
- Authorization, audit, and event notification are **attached by the caller
  (the REST/Tauri wiring layer)**. The service knows nothing of actor / RBAC /
  HTTP (`audit.rs` doc: "This service does not know about actors, RBAC, or
  HTTP").

Effect: services can be driven directly from a `:memory:` pool in
`cargo test`. Each service's `#[cfg(test)] mod tests` assumes this shape. New
services also keep this contract.

Deliberate trade-off: `Db` is an enum of `Db::Sqlite(..)` / `Db::Postgres(..)`, and each service method
writes both backends' SQL side by side in a `match` (about 50 pairs). We do not fold this into macros or a
trait: keeping the SQL differences between the backends readable comes first. As of 2026-10, history holds
no parity regression — a bug where only one arm of a `match` was updated and the two backends drifted apart
(bugs specific to one backend are a different thing and do not count). Revisit when a third backend is
added or such a parity regression appears (maintenance-review-2026-10 §5; the earlier commitment is
maintenance-review-2026-08 §3.3).

## 3. Do not add dependencies (a culture of hand-implementation)

The workspace (root `Cargo.toml`) curates dependencies carefully and does
**not** include the following. Each is substituted by a hand-written
implementation:

| Dependency you might want | Instead | Where it is implemented |
|---|---|---|
| `chrono` / `time` | Exception ([ADR-0029](adr/0029-chrono-datetime-formatting.en.md)) | Turning dates and times into text (`SystemTime` / days since the epoch -> `YYYY-MM-DD` etc.) is done in one place, `banto-core::datetime`, with `chrono` (`default-features = false`); `banto-attachments`, `banto-admin-services` (backup, audit) and the app's `core/src/db.rs` call it (no hand-written `civil_from_days` remains). `compact_stamp` stays plain string handling. Only reading the local date makes the app core add the `clock` feature ([ADR-0028](adr/0028-chrono-local-date.en.md)) |
| MIME detection library | magic-byte detection | `banto-attachments` `detect_mime` (see §6 below) |
| `multipart` | raw byte body + `?fileName=` query | uploads in `banto-server` `routes/backups.rs` · app `rest/attachments.rs` |
| `tower-http` | hand-written `axum::middleware::from_fn` | `security_headers.rs` / `csrf.rs` / `detach.rs` |
| markdown library | own parser + escaping | `packages/report/src/core/{parse,bind,html}.ts` (deps empty) |
| `tracing` | `eprintln!` | `audit.rs` |

Rule: if you want to pull in any of the above, that is a design decision and
**subject to discussion**. Do not add it lightly (avoid binary bloat, an
enlarged audit surface, and the copy burden on users).

Decision criteria (added 2026-07-18, improvement-plan-2026-07.md P1-5): the
goal is not "zero dependencies" but **minimizing total maintenance cost**. If
several of the following apply, favorably consider adopting the dependency:

- the hand-written implementation is growing (rule of thumb: over ~100–200
  lines, or its spec has started to expand)
- it touches a security boundary (with a hand-written one, you must chase
  vulnerability fixes yourself)
- it is a domain with many edge cases: Unicode, date/time, cryptography,
  parsers, etc.
- the crate/package is sufficiently mature (maintenance track record, few
  dependencies)
- you can pull in only the needed part behind a feature flag
- you have measured the increase in binary/bundle size and confirmed it is
  within an acceptable range

Conversely, a small hand-written implementation that matches none of these
should stay as is. Do not preemptively replace existing hand-written
implementations (the table in §3) — decide individually, at the point when each
implementation actually starts to match the above.

Individual "add it or not" deferred decisions are recorded in an ADR (including
the comparison of alternatives): **server logging (using `eprintln!` instead of
pulling in `tracing`) is [ADR-0004](adr/0004-server-logging-eprintln.en.md)**,
**TLS on the LAN (terminating at a reverse proxy instead of pulling in rustls)
is [ADR-0003](adr/0003-tls-via-reverse-proxy.en.md)**. Both are Accepted as
"do not add it now, with conditions for reconsideration."

**Exceptions on the "add it" side are also recorded in an ADR**: the decision to
pull in Paraglide JS for the UI i18n runtime is
[ADR-0005](adr/0005-i18n-paraglide.en.md) (this table and policy are kept as-is;
an intentional exception limited to i18n — adopted under the P1-5 criteria of
"compile-time i18n so the runtime dependency is minimal and type-safe"). i18n is
in the app layer only; neither dictionaries nor i18n dependencies go into
`@banto/*` (§5). The decision to pull in `sysinfo`, feature-limited, for the
System Info card's CPU/memory readout is
[ADR-0013](adr/0013-sysinfo-system-metrics-feature.en.md) (a second "add it"
exception, after Paraglide — justified by multiple P1-5 criteria at once: std
alone cannot read this cross-platform, three apps had already started
reimplementing it, the crate's `system` feature scopes it down, the crate is
mature, and the binary-size delta was measured in the implementing PR). It is
scoped to `banto-admin-services`'s opt-in `system-metrics` feature; the
`SystemMetrics` type itself always compiles, feature or not.
The decision to add `windows-sys` and `embed-resource` as direct dependencies of
the elevated helper for the Windows firewall allowance (Issue #219 stage 2) is
[ADR-0021](adr/0021-firewall-elevated-helper.en.md) (the third; pinned to the
versions already in `Cargo.lock` transitively, so no crate is added to the
build; limited to the helper and its launcher module; Proposed).
The decision to add `@types/node`, `typescript` and `axe-core` to the root
devDependencies so `e2e/` can be type-checked is
[ADR-0032](adr/0032-root-e2e-typecheck-devdeps.en.md) (the fourth; types only, no
runtime effect; `typescript` and `axe-core` match versions already in the
lockfile, so `@types/node` is the only new package).
The decision to add `fast-check` to the devDependencies of `@banto/dock-svelte` for
its property tests (Issue #782) is
[ADR-0033](adr/0033-dock-svelte-fast-check-devdep.en.md) (the fifth; tests only,
nothing under `src/` imports it; the lockfile gains `fast-check` and `pure-rand`).
For the hidden password entry of `banto-serve create-admin` (Issue #866) `rpassword` is not added; `admin-template-core`
takes `windows-sys` (`SetConsoleMode` on Windows) and `libc` (`termios` on Unix) as direct dependencies and confines about
60 lines of `unsafe` to one binary-private file, `password_input.rs` (the sixth; both are versions already in `Cargo.lock`, so no crate
enters the build, whereas `rpassword` adds two new crates and a second `windows-sys` version).
For the pop-out panel window plugin `banto-tauri-panel` (Issue #1006), `tauri-plugin` is added as a build dependency:
[ADR-0037](adr/0037-tauri-panel-plugin.en.md) (the seventh; the standard Tauri way to generate a plugin's permissions.
`Cargo.lock` gains only `tauri-plugin`, whose own dependencies already come in through `tauri-build`. It sits inside the
crate's `tauri` feature, so a headless build without tauri does not get it. `tauri-plugin-window-state`, which remembers
window positions, is not added; that part is hand-written).
To open external URLs in the default browser (Issue #1071), `apps/admin-template/src-tauri` adds the official
`tauri-plugin-opener`: [ADR-0039](adr/0039-external-url-opener.en.md) (the eighth; handing a URL to the OS is not
hand-written, and the capability scope is the second line of defence. Only the scoped `opener:allow-open-url` is allowed.
`Cargo.lock` gains 33 crates; the Windows build gets two of them, `tauri-plugin-opener` and `open`, and the rest belong to
the `zbus` family on Linux. The npm package `@tauri-apps/plugin-opener` is not added).
To hide save and print in the viewer of the document window (local PDFs, Issue #1071), `apps/admin-template/src-tauri`
takes `webview2-com` and `windows-core` as direct, Windows-only dependencies:
[ADR-0040](adr/0040-local-pdf-document-window.en.md) §9 (the ninth; needed to reach the WebView2 settings that Tauri's
`with_webview` hands over. Both match the versions tauri and wry already pull in, so `Cargo.lock` gains no crate. They are
used in one place, `apply_viewer_settings` in `local_documents.rs`, which is also the only place with `unsafe`).
To draw PDFs inside a screen (Issue #1189), the optional package `@banto/pdf-viewer-svelte` takes `pdfjs-dist` as a runtime
dependency: [ADR-0041](adr/0041-pdf-viewer-package.en.md) (the tenth; **the only `@banto/*` package allowed to have
`dependencies`**. It adds one named allowance to "dependencies are empty" in §4 and "the only bare import is `svelte`" in
§5. The grounds: several downstream apps use it, interpreting PDFs is too large to hand-write and is a security boundary,
and the browser's own viewer cannot be used with the CSP and bearer tokens. pdf.js is loaded by dynamic import when needed,
and the caller passes the URLs of the worker, CMaps and standard fonts. The lockfile gains only `pdfjs-dist`. The ADR has
the measured size increase and how this differs from the case where ADR-0040 did not choose the same pdf.js. It is not
added to the core or to the template app).
To share users between several apps (Issue #1195), the crate `banto-identity` takes `ed25519-dalek` as a direct dependency:
[ADR-0042](adr/0042-shared-identity-assertion.en.md) (the eleventh; Accepted; the crate and the dependency arrived in stage
B1). It signs and verifies the assertions with Ed25519; the cryptography is not hand-written. The version is 3.x with
`default-features = false` and only the `zeroize` feature (the ADR first said 2.x, but the `curve25519-dalek` 4.1.3 that 2.x
pulls in has RUSTSEC-2026-0620; see "changes in stage B1" in decision §2 of the ADR). Five crates enter the build
(`ed25519-dalek`, `ed25519`, `signature`, `curve25519-dalek`, `curve25519-dalek-derive`). `Cargo.lock` also names
`fiat-crypto`, which is used only with another backend and enters no build. `sha2` stays at the single 0.11 version already
there, and no C code is added. base64url and hex are hand-written inside the crate. `banto-identity` touches no IO, clock or
random numbers and has no `unsafe`. Only `banto-identity` has the direct dependency; `banto-admin-services` and
`banto-server` use it only inside the `identity` feature, which is off by default (wired in stages B2 and B3; machine-checked
by the `identity-pure` rule of `verify:architecture`). The app supplies the communication with the issuer, and no TLS or HTTP
client is added (ADR-0003 is unchanged). The comparison with `ring`, `aws-lc-rs`, `ed25519-compact` and the JWT crates is in
the ADR.
For the search folding of Issue #1357, `banto-storage` takes `libsqlite3-sys` as a direct dependency to register the
function `banto_fold` on SQLite connections: [ADR-0046](adr/0046-sqlite-search-function.en.md) (the twelfth;
Accepted). sqlx has no safe API for registering an SQL function, so the raw handle and
`sqlite3_create_function_v2` are used. The version is the one sqlx pulls in (0.40.0), so `Cargo.lock` gains no crate; it
sits inside the `sqlite` feature, so a PostgreSQL-only build does not get it. Because of `links = "sqlite3"`, move it
together with sqlx (a mismatch fails the build). `unsafe` is confined to one private module,
`crates/banto-storage/src/sqlite_search_fn.rs`: the crate's `lib.rs` has `#![deny(unsafe_code)]` and only that module
allows it. Only safe functions are exported (`banto_storage::sqlite::register_search_functions`). The function is
never used in a table definition (index, generated column, trigger, view, `CHECK`).
The decision for `banto-desktop-tray`, the crate with the tray-resident parts, to add `tauri` (`tray-icon`),
`tauri-plugin-dialog` and `tauri-plugin-notification` is [ADR-0047](adr/0047-desktop-tray.en.md) (the thirteenth.
Accepted). It is a separate opt-in crate that does not enter the template app's build. `Cargo.lock` gains 8 crates
(6 of them enter a Windows build), all behind the `tauri` feature, so none enters a headless build. The dialog plugin
must be registered through `register_dialog` (registering it directly makes `window.confirm` asynchronous).

## 4. No reverse dependency from core → options [machine-checked]

Core (`admin-core` / `grid-svelte` / `forms` / `theme` / `ui`) does not import
options. The dependency direction is "shell → option allowed, option → core
allowed, **core → option not allowed**". **The canonical core/option list is
the table in [template-scope.md §3](template-scope.md)** (do not duplicate the
enumeration here — duplication is a drift source; machine checks rule 2/6 walk
`packages/` dynamically, so new packages are covered automatically).

Current guarantees:

- The `dependencies` / `peerDependencies` of all `packages/@banto/*` are empty. **One exception**:
  `pdfjs-dist` in the `dependencies` of `@banto/pdf-viewer-svelte` (the tenth "add it" exception of §3 in the
  Japanese text, [ADR-0041](adr/0041-pdf-viewer-package.en.md)). The machine check (rule `empty-deps`) allows only
  the dependencies named in `PACKAGE_DEPENDENCY_ALLOWLIST` in `scripts/verify-architecture.mjs` (it fails when one is
  added, and when the dependency is gone but the entry stays), and only
  `packages/pdf-viewer-svelte/src/pdfjs.ts` may import it (rule `package-bare-imports`). `peerDependencies` stay
  empty without exception. Core packages take no dependency; only an optional package may, and it needs an ADR.
- There are zero `from '@banto/...'` imports between packages.
  When several core packages need the same rule, do not hand-copy it: keep one original and a
  generated copy in each package. The date/time string rules have `packages/ui/src/datetime-core.ts` as the
  original; the `datetime-core.ts` in forms and grid-svelte are copies written by `pnpm sync:datetime-core`
  (do not edit them by hand; CI's `pnpm check:datetime-core` fails if they differ from the original; Issue #811).
  `packages/admin-core/src/search-fold.ts`, which folds spelling variants for search, works the same way: the
  grid-svelte copy is written by `pnpm sync:search-fold` (`pnpm check:search-fold`; Issue #1357).
- Notes like "charts/dock consume this token" in `theme/banto.css` are comments,
  not imports.
- The app layer's **`apps/admin-template/src/lib/resource/`** (the shared parts of
  the resource screens, such as `ResourceDetail`,
  [ADR-0030](adr/0030-resource-page.md)) is treated like core. It stays in every
  preset, so it does not import optional assets (attachments, reports, the
  command palette, ...) or the items demo. Options are plugged in from the route
  files through snippets (`after`, `actions`) wrapped in `[scaffold:<tag>]`
  markers. Machine check: `verify:architecture` rule `resource-no-optional` —
  `@banto/*` imports are core packages only, and `#lib` / relative imports do not
  point at a file any scaffold preset removes (the removed files come from every
  preset's `--dry-run --list-touched`; that part runs only in banto itself).

When you bundle an option, add a row to the table in template-scope §3 and take
on **the obligation to document its removal procedure (the list of files to
pull out)**. Keep a structure where deleting it does not break the rest (§6
checklist ②③).

## 5. Packages hold no app-specific imports [machine-checked: `#lib` (formerly `$lib`) import only]

Components in `packages/@banto/*` **do not import app-specific symbols** such as
`sessionStore` or the `ProviderError` of `@banto/admin-core`. The transport is
injected, as in `client: XxxClient` (e.g., `AttachmentsPanel` receives an
`AttachmentsClient` and never imports `attachmentsAdmin.ts` (the app-side layer
you copy and rewrite) from the package).

Machine check: `verify:architecture`'s rule `no-app-import` greps `packages/` for
imports of the app alias (SvelteKit 3's subpath import `#lib`; SvelteKit 2's `$lib`
is still detected too) (#325). Only imports of that alias are machine-checked; the
shape of the transport injection is upheld by review.

State ownership: loading/empty/error states are owned inside the component and
do not leak branching to the host page (the same rule as grid-svelte).

## 6. Security invariants (cross-cutting) [machine-checked: partial (no mime / settings symmetry)]

These are the kind of rules that "become vulnerabilities if not upheld." Items
without a runtime guard are **upheld by reviewing every call site**.

- **Detect MIME by magic bytes. Do not use the client's declaration.**
  `banto-attachments` `detect_mime` limits to four formats via the magic bytes
  of `image::guess_format`, plus `application/pdf` when the body starts with
  `%PDF-` (#1144; no thumbnail, downloads stay `attachment`); UTF-8 bodies starting with an SVG root tag are preview candidates (#1297, download the original as binary and display only a PNG rendered in image mode). Anything else is
  `application/octet-stream`.
  `NewAttachment` has no `mime` field (it does not even receive a declaration).
  **[machine-checked: `NewAttachment` has no mime field (rule 9)]**
- **The text of an internal failure does not go into a response (Issue #1328).**
  `BantoError::Storage` holds text written by the database, a library or the OS.
  A response body (a REST 500, a Tauri command's error) carries only the fixed
  sentence `internal error (id: 1a2b3c4d)`; the text is written to stderr as one
  line under the same id (ADR-0004, `banto: internal error id=...: ...`). The body
  is made in one place, `banto-core`'s `ErrorBody::from`, which both REST's
  `ApiError` and Tauri's `Serialize` go through. So **convert once, when
  answering**, and a handler does not `eprintln!` the same failure itself (one
  failure, one line). `Display` keeps the text (a CLI and the startup output
  print the cause). The desktop build on Windows (release build) has no stderr,
  so in that case only, the process's stderr goes to
  `%APPDATA%\<identifier>\logs\app.log` (Issue #1332,
  `src-tauri/src/desktop_log.rs` and `banto_admin_services::log_file`). Call
  sites stay `eprintln!`, and every line goes through the same redaction.
  - `BantoError::Other` is a sentence written for the person at the screen (why
    it was refused, what to do next) and arrives as written. Do not put a
    library's or the OS's error text in `Other` (use `Storage`). A sentence that
    quotes its cause writes `format!("... ({})", err.public_text())` (a `Storage`
    cause becomes the fixed sentence and its id).
  - Never in the record: the credentials of a connection URL (written as
    `scheme://***@host`), a `password=` value, line breaks (turned into spaces),
    PostgreSQL's `detail` (it quotes the row), and text that can quote a value
    (the message of a PostgreSQL SQLSTATE class 22 error, the source of a decode
    failure). Kept: the kind of failure, the SQLSTATE / SQLite extended code,
    the names of tables, columns and constraints. `banto_storage::storage_error`
    does this selection for database errors, so convert a `sqlx::Error` with it
    and not with `e.to_string()` (a `Storage` built from `e.to_string()` still
    gets the fixed body, but skips the selection of values).
  - The audit `detail` rows that carry a failure's text (a failed backup, a
    failed apply of the server settings) keep the text as before (only an admin
    who can read `audit_log` sees it).
- **Do not use user input in file paths.** The attachment body is named by the
  row id, and `file_name` is display-only. For backups, `safe_backup_path`
  rejects all separators, `..`, and anything outside `[A-Za-z0-9._-]` (which
  also simultaneously blocks Content-Disposition injection and Windows reserved
  names). Attachments have the same kind of check in `validate_file_name`.
- **Throttle before heavy verification (argon2).** `auth/state.rs`
  `login_rate_limited` passes a two-dimensional throttle, per-(IP+username) and
  per-IP, **before** the argon2 verifier (a DoS countermeasure against a
  username-rotation flood). The regression test
  `per_ip_dimension_bounds_a_username_rotation_flood` verifies that "argon2 is
  not called during a lockout." The check also **reserves a verification slot
  atomically before the verifier is awaited** (Issue #279): attempts in flight
  count like recorded failures against the per-account and per-IP thresholds,
  and `MAX_IN_FLIGHT_PER_IP` (4) / `MAX_CONCURRENT_VERIFICATIONS` (8) cap
  concurrency outright. Over a cap the answer is the usual `RateLimited` (no
  queue). The slot is an RAII guard released on success, failure, error and
  future cancellation. The verifier hashes on tokio's blocking pool. Scope:
  this is the REST network boundary (`POST /api/auth/login`); the Tauri
  `auth_login` command is local input and stays unthrottled (see §1).
- **`DefaultBodyLimit` sits above the service-layer check.** The ordering is
  that the transport limit only needs to be "comfortably above" the service
  layer's actual check (`MAX_ATTACHMENT_BYTES`, etc.) (the doc of `rest/mod.rs`
  and various places in the router).
- **Apply the security-headers middleware at the outermost layer (LAST).** By
  attaching it after merging `/api/*` and the static fallback, the structure
  ensures headers do not leak even if a new route forgets to opt in
  (`security_headers.rs`).
- **Do not put secrets in audit detail.** Never put password / hash / bearer
  token into `detail`. There is no runtime guard; **upheld by review**. The
  key/value store records only the key and does not include the value
  (`settings_set`).
- **Raw key/value reads of settings are admin-symmetric.** `settings_get` is
  admin-gated symmetrically with `settings_set` (being able to read an arbitrary
  key is of equal privilege to being able to write it). Only UI settings are
  split into a separate command `ui_settings_get` (viewer-allowed, limited to
  their own namespace). "Do not create an asymmetry of privilege within the same
  store." **[machine-checked: `settings_get`/`settings_set` share the same Admin
  gate (rule 9)]**
- **The shared views of a list are written only through their own routes (Issue
  #1312).** `settings` key `list.shared_views.<resource>` (resource
  `[A-Za-z0-9_-]{1,64}`). Every session of `viewer` or above reads them
  (`GET /api/list-views/{resource}` / `list_views_get`), the public-viewing grant
  included, so view names and filter values are visible to it. Only `admin`
  writes (`PUT` / `list_views_set`), with a required `ifRevision` (SHA-256 of the
  stored value, `"0"` when there is none); the check and the write are one
  decision (one statement conditioned on the old value). The revision is a hash
  of the content, not a generation: it matches again when the value went back to
  the same content. The generic `settings_set` refuses the prefix. Audited as `update` / `list_views` with the
  resource name as the target id, recording view names only (never filter
  values). **A derived app that limits who may read a resource must add its own
  check to both GET paths (REST and Tauri).** If it limits administrators too, the
  desktop's `settings_get` (admin only) needs it as well: it can read the same key. So does the write (`PUT` / `list_views_set`): its 409
  answers with the content as it is now (`current`).
- **The owner of a UI setting is made by the wiring from the kind of the session
  it authorized (Issue #786, [ADR-0034](adr/0034-owner-identity-builtin-admin.en.md)
  decision §8).** The values live in the `ui_settings` table and the owner is a
  `UiSettingsOwner` (an account by its `users.id`, a grant by its kind, the
  desktop's no-login session as `local`). REST builds it from the
  `AuthenticatedSession` that `require_auth` attached (the grant, or the stamp's
  `users.id`); Tauri from the `DesktopSession` variant. **Never from a name
  (username, `Identity.id`) and never from the request.** An account session that
  is not bound to an account row is refused (401). The audit-attribution mark
  (`audit_as_builtin_admin`) is not looked at (the values of a marked grant or of
  the no-login session are not the `admin`'s). **A conditional write
  (`ifRevision`) checks and writes in ONE statement** (never read-then-write:
  `UPDATE ... WHERE revision = ?` / `INSERT ... ON CONFLICT DO NOTHING`). The
  revision is a random string the service layer makes on every write, not a
  counter (so an old revision never matches after a restore or a delete). An
  account's rows are tied to `users` by the foreign key, so no orphan row is
  created. Tests: `apps/admin-template/core/tests/ui_settings_cases` (the same
  cases on both dialects, from two separate pools).
  **In a joining app ([ADR-0042](adr/0042-shared-identity-assertion.en.md) step
  B6d) a person's owner is `sub:<account_uid>`** (`UiSettingsOwner::Subject`, the
  assertion's `sub`). Whether the accounts are external is decided by the wiring
  from the state of the `AuthState` that authorized the session
  (`SessionValidation::External`), never from what the session carries: a joining
  state uses `Identity::account_id` (401 when missing or empty), a state with its
  own accounts stays on the stamp's `users.id` (it never makes `sub:`). `sub:` and
  `acct:` are different owners and are never translated into each other. The
  joiner set's table has no foreign key to a user, so the rows stay when the
  issuer deletes the user (`account_uid` is never reused, so nobody else reads
  them). **The editor of config drafts (`editor_of` of `/api/config/*`) asks the
  same function who the session is** (a lock's holder is `acct:<users.id>`,
  `sub:<account_uid>` or `grant:<kind>`; there is no second rule).
- **Settings key names follow two conventions; existing keys are not renamed (Issue #814).** Operational
  settings (the `settings` table) are dot-separated, lowercase, with snake_case item names (`server.viewer_public`,
  `auth.autologin.enabled`, `first_boot.seeded`). The `auth.` and `server.` prefixes are rejected by Tauri's
  `settings_set` by contract. UI settings (logical keys in `ui_settings`) are dot-separated and item names may be
  camelCase (`shell.navLayout`, `dock.threePane.workspace`; wire contract spec M12; the server validates
  `[A-Za-z0-9._-]{1,64}`). New keys follow these conventions. Renaming an existing key is a breaking change
  (stored values, e2e, the FOUC script), so it is not done.
- **SQL columns only through the whitelist.** Field names originating from the
  frontend must always be resolved to SQL columns via `ColumnMap`
  (`list_query.rs`), and values must always be bound (never string-interpolated).
  Sort on an unknown field is ignored; filter is a hard error. Services that
  accept `ListParams` (currently items / audit) have a `column_map()` (services
  with a fixed ORDER BY only do not need one).
  **`ORDER BY` always ends with a unique key** (Issue #243): `append_order_by`
  appends the `ColumnMap`'s unique key (by default the registered `id`; declare
  another with `ColumnMap::unique_key`, or none with `without_unique_key`) in the
  direction of the last sort key (ascending when unsorted), so `LIMIT`/`OFFSET`
  paging neither repeats nor skips tied rows. Map `id` in `column_map()` **only
  to a unique column**.
  **This ordering contract is shared by three implementations** (#243 review):
  SQL (`banto-storage`), the InMemory `DataProvider` (`idField`, default `id`)
  and the grid's client sort (the row's `id`, else `getRowId`) all **first drop
  unknown sort fields** (not in the `ColumnMap` / not a grid column / not a
  field of any InMemory row), then break ties by the unique key in the
  direction of the last remaining sort key, put NULLs last in both
  directions, and order an unsorted list by the unique key ascending (only the
  grid's client sort keeps the order of the array it was given). One fixture,
  `crates/banto-storage/testdata/list-order-parity.json`, is read by all three
  test suites - change the fixture and all three together.
  **The `between` filter (the half-open `[from, to)` compared as text,
  date-time-pickers §5.9) is shared by the same three implementations**: one
  fixture, `crates/banto-storage/testdata/filter-between-parity.json`, is read
  by the SQL (SQLite and PostgreSQL), InMemory and grid client-filter tests.
  **The quick search (`ListParams.search`, #555) is shared the same way**
  (fixture `crates/banto-storage/testdata/list-search-parity.json`; see the
  Japanese text for the rule). **Folded columns
  (`ColumnMap::folded_text_column`, #1357)**: only the quick search,
  `contains` and `starts_with` on such a column compare both the column and
  the term folded by the rule of `banto_core::search_fold::fold` (half-width
  and full-width, hiragana and katakana; case only for ASCII and full-width
  letters). The term is folded in Rust, then `%` `_` `\` are escaped, then it
  is bound (the other order would let the full-width `％` `＿` `＼` act as
  wildcards). The column is folded by the function `banto_fold` on SQLite and,
  on PostgreSQL, by a `translate` / `replace` expression generated from
  `banto-core`'s tables (never copied by hand). The cases are a fixture of
  their own, `crates/banto-storage/testdata/list-search-fold-parity.json`,
  read by the SQL (SQLite and PostgreSQL), InMemory and grid tests. On the
  client side the InMemory provider marks fields with
  `InMemorySeed.foldedFields` and the grid marks columns with
  `GridColumn.searchFold` (both use the TypeScript `searchFold`; as on the
  server, a `foldedFields` field is also a quick-search field). Mark the same
  columns as on the server (kept by hand; nothing checks it).
  **Lists with a boundary (`asOfId`)** (Issue #248,
  [ADR-0015](adr/0015-snapshot-list-resource.en.md)): a list whose rows come
  and go without change events (the audit log) is read with
  `@banto/admin-core`'s `SnapshotListResource`, and the server side keeps
  these rules - pick the boundary, read the rows and count them in **one read
  transaction** (PostgreSQL `REPEATABLE READ`; the default `READ COMMITTED`
  reads each statement at its own point in time), count inside the boundary,
  let `id` grow monotonically without reuse and never update rows, **have
  anything that deletes rows advance a deletion epoch in the same transaction
  (the audit log's is `audit.deletion_epoch` in `settings`) and return it as
  `deletionEpoch`, read in the same read transaction as the rows and count**
  (on PostgreSQL a late commit of a lower `id` plus a deletion of the same
  size leaves the count unchanged; #256 review), and **run
  no deleting side effect (such as retention pruning) on a bounded read** (the
  page treats a deletion inside the boundary as an expired snapshot, so
  deleting on every read would expire every generation at its second block).
  A read without `asOfId` returns the same result as before.
- **Keep the two CSP definitions in sync.** Desktop uses `app.security.csp` in
  `tauri.conf.json`; LAN uses `CONTENT_SECURITY_POLICY` in `banto-server`'s
  `security_headers.rs`. **The only intended delta is connect-src** (Tauri
  IPC); everything else must match directive-by-directive (the rationale, and
  why `unsafe-inline` is required, live in the doc comment at the top of
  `security_headers.rs`). Editing is manual, but **drift in any directive other
  than connect-src is caught in CI by `verify-architecture.mjs` rule 12**
  ([ADR-0008](adr/0008-machine-check-stop-gate.md); src-tauri does not compile,
  so it guards against one side silently loosening). In addition,
  `apps/admin-template/core/tests/tauri_window_csp.rs` compares the window CSP
  as a string against `SecurityHeaders::new().extra_connect_src(TAURI_IPC_CONNECT_SRC)`'s
  `content_security_policy()` — whenever you change one, update both.
- **Only `with_security_headers_using` widens connect-src on LAN responses.**
  When an app's own desktop shell navigates its Tauri webview to its own HTTP
  UI (e.g. banto-industrial's banto-hub shell), that page runs under the
  response CSP, not the window CSP, so Tauri IPC is blocked by
  `connect-src 'self'`. In that case add `TAURI_IPC_CONNECT_SRC` via
  `SecurityHeaders` and **restrict it to requests whose peer and authority
  (`Host` / `:authority`) are both loopback** with
  `request_is_loopback_local` (2026-10-06; LAN browsers keep the strict
  policy). Only connect-src can be widened; every other directive and header
  stays the same. Do not select on request headers, the query or `Host`
  **alone** (the other party controls them; ANDed with a loopback peer they
  can only narrow). Do not use the peer-only `request_from_loopback_peer`:
  **behind a same-host reverse proxy that connects over loopback, every
  request is a loopback peer, so LAN viewers get the widened policy too**
  (their own machine's port 80 (http) and port 443 (https; in CSP an `http:`
  source also matches `https:`) become reachable). `request_is_loopback_local`
  is defeated too if the proxy rewrites `Host` to the upstream address (Caddy
  `header_up Host {upstream_hostport}`, nginx's default
  `proxy_set_header Host $proxy_host`), so keep `Host` preserved there or
  leave the widening off. Also, "a forged `Host` only affects the forger's own
  response" holds only if no shared cache reuses responses across `Host`s
  (e.g. nginx `proxy_cache` + `proxy_cache_valid`, whose default
  `proxy_cache_key` omits the incoming Host): do not put a shared cache in
  front, or key it per incoming Host (include `$host` in `proxy_cache_key`);
  reject unexpected Hosts on the public side, or override the CSP to the strict
  value at the proxy. The impact analysis lives in the doc comment at the
  top of `security_headers.rs`.
- **Grants (credential-less session issuance, ADR-0017; public viewing is the
  first kind, `publicViewer`).** A client without credentials is issued a
  session with a **fixed identity** of a registered kind
  ([ADR-0017](adr/0017-credential-less-grant.en.md); public viewing:
  [ADR-0012](adr/0012-lan-public-viewer-synthetic-session.en.md),
  [viewer-public-plan §2.2](design/viewer-public-plan.md)). No auth-bypassing public
  router is created — the issued token rides the existing `require_auth` +
  `RoleGuard` + audit + SSE revalidation unchanged. The rules below are
  guaranteed by review:
  - **The only issuing route is `POST /api/auth/grant/{kind}`, which issues a
    fixed identity from a registered `GrantSpec` (e.g.
    `GrantSpec::public_viewer`).** The route takes no identity or role from the
    client (**there is no escalation path** — look here first in review). An
    unregistered kind is 404; a false condition is 403 `forbidden`.
  - **The condition is evaluated on every request** (for public viewing,
    `server.viewer_public`; no restart needed; banto-serve and the Tauri
    embedded server behave identically). Status `grants.<kind>` and issuance
    share `GrantRegistry::availability`.
  - **Concurrent sessions are capped per kind by `max_sessions` (default 256),
    FIFO.** Issuance needs no credentials, so a cap (not a rate limit) bounds
    unlimited growth. Reaching the cap never fails issuance — it **revokes the
    oldest token of that kind**, so a wall display reloading its page never
    loses its view. Other kinds and real login sessions are never evicted.
  - **Lifetime defaults to 8h absolute / 1h idle, and is never remembered.**
  - **Admin-equivalent kinds set `require_loopback_peer`;** an unknown peer is
    refused.
  - **Closing a condition is "persist the condition, THEN
    `revoke_grant_tokens(kind)`" in the same function** (the generation
    serialises it against a parked issuance; `revokedGrants: n` may go into the
    audit detail). Real login sessions are unaffected.
  - **Issuance is not audited** (it is not a credential check, and a tablet
    re-issuing on every reload would bury the log in `login` entries). A
    `denied` entry is still recorded by the existing `RoleGuard` (actor
    `public`, etc.) when a grant session attempts a mutation.
  - **`POST /api/auth/logout` revokes only its own token** (other devices are
    unaffected).
  - **`change-password` explicitly rejects grant sessions**, even if a normal
    account has the same username. The frontend shows no account UI in a grant
    session.
  - **The kind names `account` and `local` are reserved** (they appear as the
    identity `kind`).
  - **Reverse-proxy caveat (ADR-0017 §6).** Behind a same-host proxy every peer
    looks like loopback, so `require_loopback_peer` protects nothing. Lock
    down admin-equivalent grants before exposing the app externally, and do not
    expose `/api/auth/grant/{kind}` from the proxy even during a re-commissioning.
    This is an operating rule; banto cannot enforce it technically.
  - "auth disabled + LAN enabled" is allowed **only when public viewing is
    ON** (guarded from both directions in `SettingsService`, viewer-public-plan
    §2.3). With it OFF the exclusivity is unchanged from the 2026-07-08
    decision.
- **Allowing a login, issuing a token and authorizing with one are serialized
  with the auth-mode switch by the mode's generation**
  ([ADR-0034](adr/0034-owner-identity-builtin-admin.en.md) decision §6).
  `AuthState` holds the current mode (`AuthMode::LoginRequired` /
  `AuthMode::NoLogin`) and a generation that advances on every switch, under
  the same lock as the token table. The contract: once a switch has finished,
  nothing of an earlier generation is issued or used. Enforced by review
  (tests: the "ADR-0034 section 6" part of `auth/tests.rs`, and `adr0034_*` in
  `src-tauri`):
  - **`AuthState::switch_auth_mode` is the only way to switch.** Under one
    lock it advances the generation and revokes every account token (login
    required -> no-login, and the lock-down back, alike). Grant tokens are not
    touched; their per-kind generation and `revoke_grant_tokens` guard them.
  - **The side that changes the setting does "persist, THEN
    `switch_auth_mode` in the same function, with no `.await` in between"**
    (the same shape as a grant's "persist, then revoke"). The Tauri app does it
    in `auth_config_apply` under `auth_config_lock` (`apply_mode_to_session`,
    the same step that re-binds the webview session) and copies the stored
    mode at start-up before any listener exists. The number revoked may go
    into the audit detail as `revokedSessions: n`.
  - **Issuance**: a login reads the generation on entry and, after awaiting
    the credential check, inserts the token only if - under the table's lock -
    the generation is unchanged AND the mode is login-required. Otherwise
    nothing is issued even for right credentials (`LoginOutcome::LoginDisabled`;
    `Unavailable` when the mode went there and back). In no-login mode the
    login is refused on entry and the verifier does not run (nothing counted,
    nothing audited - the same treatment and the same text,
    `LOGIN_DISABLED_MESSAGE`, as Tauri's `auth_login`). A new issuing path
    that awaits must pass its entry generation the same way.
  - **Authorization**: an account token carries the generation it was issued
    in and is valid only while that is the current one.
    `AuthState::authenticate` checks AFTER the account lookup. Reading the
    permissions is one more await after that, so **anything that reads both a
    token and its permissions goes through
    `AuthState::authenticate_with_permissions`** (it compares the entry
    generation once more after the permissions read): `require_auth`,
    `GET /api/auth/identity`, and a `PermissionGuard` stacked without
    `require_auth`. Do not pair `authenticate` and `session_permissions` by
    hand. A request still being authorized when a switch finishes is
    unauthenticated (401 from `require_auth`, `null` from identity).
  - **Writes in progress**: a write that passed the guard (it holds its actor
    snapshot) is not interrupted by a switch and runs to the end as the actor
    it was authorized as (the same as §1's "authorization is decided when the
    guard is passed"; the switch does not wait).
  - **The Tauri webview session** keeps the same serialization with the slot's
    `seq` and `auth_config_lock` (`install_account_unless_auth_disabled`,
    `settle_session`; S-94, S-95, S-99). A guard that reads both the session
    and its permissions goes through `authorized_session`
    (`require_permission`, `session_permissions`,
    `require_role_with_permissions`). It takes the settled
    session together with the `seq` from the settle's own lock (never a later
    `read_slot`) and compares that `seq` after the permissions read. If it
    moved - during its first store read as well - the guard **ends as
    unauthenticated** (it does not authorize again
    from the slot as it is now: a request that had not passed its guard would
    run with another subject's permissions and audit name). Only
    `auth_identity`, which is for display, may read again
    (`displayed_session`); `auth_resolve` reports the same window as `stale`.
  - **While no login is needed (`auth.disabled` on), REST is read-only**
    (ADR-0034 §6). This is not a separate rule; it follows from copying the
    mode: account logins are refused and account tokens are not accepted, so
    what gets through is public viewing (viewer: reads, and a PUT of its own
    kind's ui-settings) and the grants a derived app registered explicitly
    (with the role and permissions of their `GrantSpec`). Therefore **do not
    add a route that changes business or admin data over REST in no-login
    mode** (no new unauthenticated route, no route that is open "while there
    is no account". The first-run setup route was removed in v8.0.0).
  - **Both wirings copy the stored mode at startup**, before the first
    request. Tauri calls `apply_mode_to_rest_sessions`; `banto-serve` calls
    `switch_auth_mode` with the value `startup::check` read. `banto-serve`
    has no way to switch the mode at run time (only a Tauri command saves the
    auth mode). If you add a REST route that saves it, call
    `switch_auth_mode` right after the save, in the same function ("persist,
    then revoke", above).
  - **What stops a startup is written in one place,
    `admin_template_core::startup::check`** (ADR-0034 §2, §4-§6, §9): the
    built-in row, a reserved-name collision, `auth.disabled` missing or not
    `true` / `false`, `auth.disabled_role` missing or unknown in no-login
    mode, login required with no administrator account, and for
    `banto-serve` (`Wiring::Headless`) also "no login and no public viewing"
    (it does not listen). **Never fill a missing or unreadable key with a
    default, and never fall back to no-login silently** (either would let
    whoever can edit the database turn authentication off). The same
    function runs on a restore candidate (`sqlite_restore_manifest(wiring)`,
    on a working copy after the migrations and the first-boot seed; the
    wiring that will start decides: a candidate with no login and no public
    viewing is accepted by Tauri and refused by `banto-serve` before the
    swap).
  - **Requiring login (lock-down) goes through only while an administrator
    account that can log in exists.** For local accounts, `SettingsService::set_auth_config` checks this.
    A joiner uses `JoinerAdminLoginProbe::require_login` to verify a fresh issuer login and the authority
    to administer this app before `SettingsService::require_joiner_login` writes the settings. A wiring calls the save under
    `auth_config_lock` and `switch_auth_mode` after it (keep the order). Do
    not write the auth-mode keys with `settings.set("auth.disabled", ..)`
    (that skips the check). The last-administrator guard holds in no-login
    mode too.
  - **The only way to create the first account without the screen is
    `banto-serve create-admin`** (`admin_template_core::first_account`,
    ADR-0034 §7). It does not listen, stops with nothing written when a
    restore is staged, and writes "the first-boot seed (when the marker is
    missing; the same function as a start) -> the administrator -> login
    required -> audit" in one transaction. Do not add an "account only" or a
    "lock-down only" route, never make it a network route, do not put it in
    the Tauri executable, and never take the password as an argument.
- **Sessions are re-checked against the account on every request (Issue
  #204).** A session carries the account's row id + `auth_epoch` from when it
  was established; REST's `require_auth` (`AuthState::authenticate`) and
  Tauri's `require_role` (`current_session`) re-read the `users` row each time,
  revoke the session if the account is gone or either value differs, and
  otherwise authorize with the role stored **now**
  ([ADR-0014](adr/0014-account-bound-session-revocation.en.md)). Reviewed by
  hand:
  - **Every write that must end sessions advances `auth_epoch` in the same
    `UPDATE`** (role change, password change, password reset, disabling an
    account). A new such operation must do the same. Ending every session of
    an account (#1363, `UsersService::end_sessions`) advances `auth_epoch` and
    nothing else, and the caller's own session is kept only when the new epoch
    is exactly one past the epoch its request was validated with (never by
    reading the epoch again). Only the asking session is kept: a desktop window
    whose slot `seq` moved since the authorization (a new login in between) is
    not (the same for a password change; `rebind_own_session`). The session list never shows a token or a part
    of one, and the client address is never written to the audit log, a log
    or the database. A screen that calls a command which may re-bind the desktop
    slot goes through `TauriAuthProvider.runSessionCommand`, not a bare `invoke`,
    so the answered `seq` reaches the screen's credential revision.
  - **A disabled account (`users.disabled_at` set, #1351) cannot log in and is
    nobody to the re-check.** `UsersService::verify` refuses it (after the same
    argon2 work as a wrong password); `get_by_username` (used by REST's
    `user_session_lookup` and Tauri's `current_session`) and the shared-identity
    review do not find it. The answer is the one of a wrong password; the reason
    (`reason: account_disabled`) goes only into the audit detail of
    `login_failed` / `issue_failed`. It is not "an administrator that can log
    in" either (`has_admin`, and the last-administrator guard of a demotion,
    deletion or disabling). Any new SQL of your own that reads `users` to
    authorize or to count administrators must carry `disabled_at IS NULL`.
  - **The last login (`users.last_login_at`, #1351) is written only where a
    password login succeeds.** Never inside `verify` / `verify_login`; it does
    not move `version`, `updated_at` or `auth_epoch`, and a write that fails or
    waits on a lock neither refuses nor holds up the login (`record_login_or_warn`
    waits for a bounded time).
  - **A session whose account must change its password
    (`users.must_change_password`, #1351) is let through by
    `GET /api/auth/check`, `GET /api/auth/identity`,
    `POST /api/auth/change-password` and `POST /api/auth/logout` only.**
    Everything else refuses it (`require_auth` answers `403` with the body
    `{ kind: "password_change_required", message }`). The public
    `AuthState::authenticate` / `authenticate_with_permissions` do not pass such
    a session (`Err(BantoError::Forbidden)`), and `revalidate` /
    `revalidate_with_permissions` return `Ok(None)` (an open stream ends; the
    session is kept). The three routes that pass it use the crate-internal
    entries (`authenticate_gated` / `authorize_gated` with
    `Authorized::allowing_password_change`); logout does not check the session.
    Do not add another one (`auth/tests.rs`'s
    `only_the_named_routes_let_a_pending_password_change_through` fails). The
    mark is read from the database on every request; if it cannot be read the
    request is refused and the session is kept. While the mark is set the
    permissions are not read and `identity` reports none. A write that sets the
    mark on an existing account advances `auth_epoch` in the same `UPDATE` (a
    marked session always starts from a new login; reading the mark before
    looking the row up relies on this). The account's own change carries the
    `auth_epoch` it verified against and `disabled_at IS NULL` in the `UPDATE`'s
    condition, and clears the mark in that `UPDATE`. The reader is
    installed by `user_auth_state` and, on a state that has none, by
    `users_router`, whose routes set the mark. An app that sets the mark
    without either needs `with_password_change_reader`.
    A route added later is picked up from the sources by the template's
    `a_pending_password_change_is_refused_on_every_route_but_the_named_ones`
    (`rest/tests.rs`).
  - **On the desktop (Tauri) such a session is let through by `auth_check`,
    `auth_identity`, `auth_resolve`, `auth_change_password` and `auth_logout`
    only.** The entries that validate the session (`current_session`,
    `current_session_at`, `authorized_session`, and on top of them
    `require_role`, `require_role_with_permissions`, `require_permission`,
    `require_config`, `session_permissions`) refuse it with
    `BantoError::Forbidden` (no `denied` audit row). The entries that pass it
    are `session_allowing_password_change` (`auth_check`,
    `auth_change_password`), `displayed_session` (`auth_identity`) and
    `resolve_body` (`auth_resolve`); only these three call
    `Gated::allowing_password_change`. Logout does not check the session.
    `read_session_source` reads the mark before the account's row (do not swap
    the two). The no-login session has no mark. The events for the screen
    (`banto://event`, `forward_events`) go through `current_session` too: none
    is delivered without a session or while the mark is set, nor sent later. A
    command added later is picked
    up from `generate_handler!`'s list by
    `a_pending_password_change_is_refused_by_every_command_but_the_named_ones`
    (`src-tauri/src/tests.rs`); another entry or caller that passes such a
    session fails
    `only_the_named_functions_take_a_session_with_a_pending_password_change`.
  - **On screen, `routes/(app)/+layout.ts`'s load sends a marked session to the
    form (`routes/password-change`)** before it reads any setting; a route
    outside `(app)` that uses the account's session (`panel/[id]`) must hide its
    own content.
  - **Access decisions never use the synchronous `verify`/`identity_for`**;
    they go through `authenticate` (`require_auth`). Routes not behind
    `require_auth` (`check`/`identity`/`change-password`) call the
    crate-internal `authenticate_gated` / `authorize_gated` themselves.
  - **REST `AuthState`s for real accounts are built with
    `SessionValidation::Lookup`** (`user_auth_state`). `SessionValidation` is a
    required constructor argument with no default; `DisabledNoRevocation` is only
    for tests and public-viewer-only servers with no account store. With a lookup,
    create-and-login paths use `issue_account_token` (unstamped tokens are
    rejected).
  - **The Tauri window's session is a `DesktopSession` enum** (`Account` /
    `AuthDisabledLocal`). It is read only through `current_session`, and
    synthetic sessions are never recognized by a value such as their `id`.
  - A store failure fails the request; it neither revokes nor passes.
  - **Joined sessions read these two rules differently
    ([ADR-0042](adr/0042-shared-identity-assertion.en.md) decisions 6 and 7, Issue #1195 stage B3).**
    Only for the sessions of a joining app's `AuthState` (`SessionValidation::External`, built with
    `banto_server::identity::JoinerRole::auth_state`, feature `identity`). Sessions of local accounts
    (`Lookup`) are unchanged.
    - "Re-checked against the account on every request" becomes "**checked against the issuer within
      60 seconds**". The session is bound to the last assertion the issuer signed, not to a `users` row.
      When to refresh, the retry gap and the limits live in `banto_identity::RefreshPolicy` only; a result
      is applied at the time the answer was **received**, to the token as it is after the wait. One
      refresh per session at a time.
    - "A store failure" becomes the four outcomes of a refresh: (1) a new assertion that verifies ->
      replace role and permissions; (2) the issuer said "revoked" (only `200` with `result:"revoked"`)
      -> end the session; (3) **the issuer cannot be reached** (no connection, timeout) -> **pass with
      the last assertion**, up to the session's expiry for a regular session and 24 hours since the last
      successful refresh for a remembered one, then end it; (4) **an answer came but cannot be verified**
      (401, any non-200 status, an unreadable body, an assertion whose signature, `aud` or `nonce` does
      not match) -> **fail that request**, change no permission, keep the session, and tell operations
      (`JoinerAlertSink`, stderr by default).
    - **Only (3) passes. Never fold (4) into (3)** (that would let a forged or mixed-up answer
      through). The transport (`IssuerTransport`) may return `Unreachable` only for "no connection" and
      "timeout". Recovery (advancing the refresh time) is decided by a verified answer only.
    - A new login is 503 for both (3) and (4). **Never fall back to a local account table.** The login
      throttle (`RateLimitPolicy`) runs before the relay to the issuer.
    - An account token with no assertion behind it is rejected. Assertions, nonces and passwords never
      reach a log, an alert or `Debug`.
- **An app's own SSE stream uses `SseContext` + `sse_response` (Issue #935,
  [sse-stream-design](design/sse-stream-design.md), [recipe](recipes/app-sse-stream.md), both Japanese).**
  Streams other than `/api/events` (current values and the like) are not hand-built with a bare
  `Sse`. So that the re-check (a revoked session is closed every 15 s, ADR-0014), the stop signal,
  the keepalive and the connection count do not diverge per stream, the rules live in one place,
  `banto_server::sse`: the app takes an `SseContext` (obtainable only inside `require_auth`) and
  hands a stream to `sse_response`. Guaranteed by review:
  - **Put it inside `require_auth`.** Outside, `SseContext` answers 500 (a stream never opens on an
    unchecked token).
  - **A stream guarded by a permission carries both the `PermissionGuard` layer and
    `context.require_permission(..)` (`reauthorize_with` for a finer condition).** The layer looks
    only when the stream opens; without `require_permission` a stream that is open stays open after
    the permission is taken away. `verify-architecture` rule 8 catches a forgotten one, for
    handlers in the same file only.
  - **A stream that could not be re-checked is closed** (a conditioned stream closes when the
    session / permission re-check fails or times out; an unconditioned one and `/api/events` stay
    open, #230). From the permission being taken away to the close: 20 s at most.
  - **The producer sends every cycle and puts a stamp of when it made the value into it.** The
    foundation never re-sends a value (that would hide a stopped producer). The reader is
    `createSseStream`; `onSessionChange` / `onForbidden` drop the value on display.
  - **One stream per screen**, kinds told apart by `event:` name. The "n connections" count is off
    by default; only the one stream of a screen that does not open `/api/events` calls
    `counted_as_client()`.

## 7. `{@html}` only with self-generated, fully escaped output [machine-checked: allowlist of use sites]

Keep the use of `{@html}` to a minimum, limited to **safe strings that are
self-generated and fully escaped**. The current two sites:

- `report/src/ReportView.svelte`: only the output of the own engine
  `renderHtml`. `html.ts` escapes all text/attributes without exception and
  also blocks `javascript:` src ("no 'trusted' string anywhere in this
  module").
- `settings/ConnectivitySection.svelte`: the SVG generated by the `qrcode` crate (the LAN
  connection QR).

Do not feed externally-sourced, unescaped strings into `{@html}`.

## 8. Pitfalls of Svelte 5 runes

Traps that are easy to fall into in `@banto/*` components.
`AttachmentsPanel.svelte` is a live example:

- **`$effect` tracks only the intended dependencies; wrap side effects in
  `untrack`.** If state that you read and write inside an effect becomes a
  tracking target, you get `effect_update_depth_exceeded` (an infinite loop).
  Wrap the synchronous prefix of reload logic in `untrack()`.
- **The owner revokes the object URL.** A URL created via `createObjectURL` must
  always be revoked in the `finally` of reload / teardown / download
  (`attachmentsAdmin.ts`: "Callers own the returned URL's lifetime").
- **Invalidate async races with a request owner.** admin-core, and apps that can
  import it, use `createRequestOwner` (`request.svelte.ts`,
  shared-primitives-upstream-plan §3.1): a stale request's result and error are not
  applied, an old request's `finally` does not clear the new request's busy flag,
  temporary resources are `hold`-ed and released exactly once on every path
  (success, failure, staleness), and the ones taken into the model are `adopt`-ed.
  Packages that cannot import admin-core (§4) keep the same contract internally and
  run the contract table (`packages/admin-core/tests/contracts/request-owner.json`)
  in their own tests. `AttachmentsPanel.svelte`'s `++loadToken` (discard a
  superseded result and revoke its URL) is a hand-written instance of this
  contract and is not replaced.

## 9. Theme tokens only; raw values consolidated in the theme [machine-checked: color values in packages; font sizes and border widths in packages and admin-template]

UI CSS uses only `var(--banto-*)` tokens and **does not write raw values of
color or dimension into components**. Raw values are consolidated in
`packages/theme/src/css/banto.css`. The glass preset is applied opt-in, as in
`backdrop-filter: var(--banto-backdrop, none)` (visual-refresh-design.md).

**Write `-webkit-backdrop-filter` first and the standard `backdrop-filter` after it**
(rule `backdrop-filter-order`; the matcher is `scripts/lib/backdrop-filter-order.mjs`,
with examples in `scripts/backdrop-filter-order.test.mjs`). In the other order the
production minifier (lightningcss) drops the standard declaration, and Chromium and
Firefox lose the blur (not visible in dev). The standard one alone is fine too: the
minifier adds the prefix. A blurred element is the containing block of the
`position: fixed` elements in it, so a container that can open a modal inside
(`SurfaceCard`, `OverlayPanel`, the dock's panes and windows) sets
`backdrop-filter: none` while `:has([aria-modal='true']:not([popover]))` holds. For a
menu at screen coordinates use `Menu`'s `openAt()` (top layer).

Scope note: the machine check (rule 5, raw-colors) walks `packages/` only. Raw
values in the app layer (`apps/admin-template/src`) are tolerated **only as
deliberate exceptions with a justification comment** (existing examples: the
login brand pane, the static theme-preview swatches; never write a raw value
without a reason comment).

**Font sizes and border widths are machine-checked** (rule `raw-dimensions`,
theme-dimension-tokens.md §7 D8; dimension tokens are described in the Japanese
original of this section). In `<style>` blocks of `.svelte` files and in `.css`
files under `packages/*/src` and `apps/admin-template/src`, `font-size` / `font`
and `border`, `border-*` (including `-width`), `outline` and `outline-width`
must not carry raw absolute values (`px`, `rem`, `pt`, `mm`, `vw`, …, or keywords
such as `small` / `thin`). Allowed: `0`, `none`, `inherit` and other keywords,
relative values (`em`, `%`), `var(--banto-*)` (with its fallback), `calc()` /
`min()` / `max()` / `clamp()` that use a `--banto-*` token, and `3px` / `4px` on
`border` properties (accent edges are part of the component's shape; not for
`outline`). Non-width properties (`border-radius`, `border-color`,
`border-style`, `border-collapse`, `outline-offset`, …), spacing (not checked:
too many false positives) and shapes (`width` / `height`) are out of scope. The
matcher is `scripts/lib/raw-dimensions.mjs`, with examples in
`scripts/raw-dimensions.test.mjs`. Exceptions: write a reason comment next to the
declaration and add "file → allowed values" with the reason to
`RAW_DIMENSION_ALLOWLIST` in `scripts/verify-architecture.mjs` (same style as
rule 5). Keep the list small; an allowed value that no longer occurs fails the
check, so remove the entry then.

## 10. 3-way provider branching + demo explicitly refuses

Environment branching is decided by `getBantoMode()` across the three kinds
`tauri` / `server` / `demo`, and is **confined to the provider layer
(`*Admin.ts` / setup)**. UI components hold no environment branching. Demo mode is handled as follows (#712):

- Business resources (items, etc.) may use the InMemory `DataProvider` in demo.
- Admin features are explicitly refused with `demoModeMessage()` (`lib/banto/clientText.ts`) by default (do not let a standalone browser use backend features).
  The only exception is **reading the user list and the audit log**, which return fixed, demo-only sample data
  (`providers/demoUsers.ts`, `providers/demoAuditLog.ts`). **Writes stay explicitly refused with `demoModeMessage()`.**
  Backups, system settings, attachments and CSV import also stay refused.
- Screens do not look at the environment. Whether to show a "this is sample data" notice is answered by the provider (`isUsersAdminWritable()`, etc.).

Mode restrictions on some operations (download/upload are server-only, folder is tauri-only, etc.)
are also expressed in the provider layer.

LAN public viewing (#189) adds no fourth mode. `publicViewer` is **session-layer
state** (the issuer-provided `identity.kind === 'publicViewer'`) that distinguishes "logged in" from
"synthetic viewer session" *within* `server` mode; it does not affect which
provider is selected (grant kinds are not provider modes) — a public viewing device uses the ordinary http provider
and its bearer token against the existing APIs
([ADR-0012](adr/0012-lan-public-viewer-synthetic-session.en.md), the reason
alternative B was rejected).
Normal accounts may also use the username `public`, so never infer a synthetic
session from identity id, name, or role. Providers without the marker represent
ordinary sessions.

## 11. The migration style

- Sequentially-numbered file names (`0001_items.sql` … `0009_items_updated_at_index.sql`)
  are embedded and run by `sqlx::migrate!`. Since V2 "full PostgreSQL support
  for the app," they branch into two lines per dialect:
  `apps/admin-template/core/migrations-sqlite/` (the existing DDL kept
  byte-equivalent for backward compatibility) and `.../migrations-postgres/`
  (the strict-type Postgres version of the same schema: `BIGINT GENERATED BY
  DEFAULT AS IDENTITY` / `BOOLEAN` / TEXT time columns default to `now()::text`,
  etc.). `db::run_migrations` dispatches based on the connection's backend.
  **Filename/sequence parity between the two dialects is caught in CI by
  `verify-architecture.mjs` rule 11** ([ADR-0008](adr/0008-machine-check-stop-gate.md);
  Postgres CI is smoke-only and each `sqlx::migrate!` embeds its dir
  independently, so adding to one dialect only would go silently missing; type
  differences within a same-named pair stay review-guaranteed per the intended
  divergence above).
- **Released migrations are append-only** (not a single byte changes, comments
  included; no deletes or renames). SQLx records a checksum of each applied
  migration's full text, comments included, in the DB and verifies it at
  startup, so editing one makes any DB created with that release or earlier
  fail to start with `VersionMismatch(<version>)`. Make changes as a new
  numbered migration. **That the files under `migrations*/` in the latest `v*`
  tag reachable from HEAD are unchanged in the working tree is caught in CI by
  `pnpm verify:migrations`** (`scripts/verify-migrations-frozen.mjs`; guards
  against the near-miss in #312, where moving docs rewrote a path inside a
  migration comment).
  - **Exception (once only): rebuilding the baseline in v8.0.0**
    ([ADR-0034](adr/0034-owner-identity-builtin-admin.en.md) decision §9). v8.0.0 needs no compatibility and
    databases are recreated, so `0003_users.sql` and `0005_audit_log.sql` are rewritten in both dialects and
    `0014_ui_settings.sql` is added. Databases from v7.11.0 or earlier are meant to stop with
    `VersionMismatch`, which is mapped to an explicit error (not read, not migrated).
    `pnpm verify:migrations` gets a one-time allowance for these 4 files only when comparing against tag
    `v7.11.0`. **After the v8.0.0 tag it is append-only again.**
- **The app owns the table definitions.** `banto-attachments` has no migrations
  of its own and keeps its in-test `CREATE TABLE` in sync with
  `0006_attachments.sql` ("MUST be kept in sync").
  The four config-draft tables (`0016_config_drafts.sql`, Issue #938) follow the
  same rule: the tests of `banto-admin-services` and `banto-server` re-state
  them. There are three copies (both dialects), so `verify:architecture`'s
  `config-drafts-ddl-copies` compares them with the real migrations.
- Restore validation (`REQUIRED_TABLES`) checks **only table existence** for the
  Banto-owned `settings`, `users`, `audit_log`, and `ui_settings` tables, not columns (a coarse
  but cheap "is this a Banto DB" judgment). Domain tables such as `items`, which
  derived apps replace or remove, are deliberately not required.
- **A restore candidate is also checked against the migration history**
  ([ADR-0034](adr/0034-owner-identity-builtin-admin.en.md) decision §9). The candidate's `_sqlx_migrations` is read
  read-only: (a) no failed row, (b) every row's version exists in this app's migrations with the same checksum,
  (c) the whole baseline (`0001`-`0014`, `db::BASELINE_MIGRATION_VERSION`) is applied. Migrations after the baseline
  may be pending. The check runs twice: when a restore is staged, and right before the startup apply (before the
  swap). The list of versions and checksums (`MigrationManifest`) is **passed by the wiring layer**
  (`db::sqlite_migration_manifest()` into `BackupService::with_migrations` and `apply_pending_restore_at_startup`;
  the service layer owns no migrations). A `BackupService` without it refuses to stage. A derived app's own
  migrations are in the list as long as they live in the same `migrations-sqlite/`.
- **One migration set per database** (Issue #1195 stage B6b, [ADR-0042](adr/0042-shared-identity-assertion.md)).
  The set an app runs is `db::MIGRATION_SET` (type `db::MigrationSet`; the default is the current set, `Standard`),
  chosen by one line of source (not by a feature, an environment variable or a scaffold option). The baseline
  (`MigrationSet::baseline_version`) and the required tables (`MigrationSet::required_tables`) belong to the set, and
  `MigrationSet::sqlite_manifest` hands them over inside the `MigrationManifest`
  (`MigrationManifest::with_required_tables`; without it, the four tables of the current set). A new set is added as a
  variant together with its two directories (`sqlx::migrate!` reads the directory at compile time, so the variant cannot
  come first). **An existing database is never moved to another set.** The startup apply of a restore reads the
  `_sqlx_migrations` of the existing target database read-only, and when not one applied row (version and checksum) is
  a migration of the selected set **up to its baseline version**, it treats the target as another set's database and
  **refuses to apply** (`StartupRestoreError::NotApplied`; the database, the attachments and the reservation are left
  as they are, and the normal migration run then stops the start). Rows after the baseline are not evidence (a derived
  app that adds the same migration to apps of two sets does not get another set's database replaced over that one
  row). A target that does not exist, that SQLite reports as not a usable database (`SQLITE_NOTADB`,
  `SQLITE_CORRUPT`), that has no history, or that shares at least one baseline row (the same set at another version)
  is restored over as before. When the history could not be read for any other reason (`SQLITE_BUSY`,
  `SQLITE_LOCKED`, I/O, a permission, ...) the set is unknown, so the restore is **not applied this time**
  (`NotApplied`; the reservation is kept and the next start looks again).
- **The foundation tables live in two sets. A change goes into both** (Issue #1195 stage B6c,
  [ADR-0042](adr/0042-shared-identity-assertion.en.md)). There are two sets: the standard one,
  `MigrationSet::Standard` (`migrations-sqlite/`, `migrations-postgres/`), and the foundation-only set for an app that
  leaves its accounts to another app (the issuer), `MigrationSet::Joiner` (`migrations-joiner-sqlite/`,
  `migrations-joiner-postgres/`; no `users`; its own numbering from 0001, baseline
  `JOINER_BASELINE_MIGRATION_VERSION`, required tables settings, audit_log, ui_settings). The foundation tables
  (settings, audit_log, ui_settings, message_overrides, message_languages, trash, attachments and the four config-draft tables) are defined in both.
  **A new column or index is added to both sets, under each set's own next number** (append-only in both; the numbers
  do not have to match). `verify:architecture`'s `foundation-tables-two-sets` builds the tables the migrations leave
  behind and compares, per dialect, the definitions of the same-named tables, columns, constraints and indexes, and the
  column order (the logic is in `scripts/lib/migration-sets.mjs`). The tables to compare come from the lists in that
  file (`REQUIRED_FOUNDATION_TABLES` plus the tables of the enabled optional features,
  `OPTIONAL_FOUNDATION_TABLES`): each must be in **both** sets, and the joiner set must have no other table (a new
  foundation table is added to the list too). The one exception is the domain tables a derived app that selected
  the joiner set added after the baseline: only those named in `JOINER_APP_TABLES` in that file (empty in the
  template) are allowed (step B6e; the procedure is in
  [recipes/join-shared-identity.en.md](recipes/join-shared-identity.en.md)). The only intended difference is the owner column of
  `ui_settings` (`user_id` pointing at `users(id)` in the standard set, `account_uid` in the joiner set); it is listed
  in `INTENDED_DIFFERENCES` in that file. The same check makes sure **no file has the same version and the same
  content in both sets within either set's baseline range** (telling "another set's database" apart, above, relies
  on version and checksum up to the baseline). A match at a version within the baseline of either set is refused;
  only a match after **both** baselines (the same domain migration a derived app added to both sets) is allowed.
  The crate's tests (`joiner_set_tests`) apply the same rule; the baselines are read from the constants in `db.rs`
  (when they cannot be read, every version is compared). Dialect
  parity (rule 11) and the freeze (`pnpm verify:migrations`) cover the joiner set too. `pnpm scaffold` removes the
  attachments and config-draft tables from both sets, and from the list above, together. The joiner set is for a **new database only**, which
  starts with `auth.disabled=true` and `auth.disabled_role=admin` (fixed values, `users` is not read). For a set
  without `users` (`MigrationSet::has_local_users` is `false`), the startup check `startup::check` and the
  restore-candidate check do not read `users` in either auth mode (no `check_startup`, no `has_admin`;
  `Startup.users` is `None`). The required `auth.disabled*` keys and `banto-serve`'s listening rule are the same for
  every set. Saving the auth mode goes through `SettingsService::without_local_accounts()` in such a wiring (what
  replaces `has_admin` is the wiring's own check).
- **A backup carries the attachment files too** (Issue #1162, [design/backup-attachments-design.md](design/backup-attachments-design.md)).
  Only the backup FILE gets the table `banto_backup_attachment_files` (not a migration: the app's database never has
  it, and applying a restore drops it). `BackupService` does not depend on `banto-attachments` (§2, §4); the
  attachments directory is **handed over by the wiring layer** (`startup::sqlite_attachments_dir` into
  `BackupService::with_attachments_dir` and `apply_pending_restore_at_startup_with_attachments`, the same shape as
  `with_migrations`). A wiring that hands over nothing gets database-only backups, and
  refuses to restore a backup that carries one or more files. A restore replaces the whole attachments directory, so
  it is refused when the database's folder holds another SQLite file (the files of databases that share the
  attachments directory cannot be told apart by id). Whatever the current database has no row for is not deleted
  but moved to `attachments.pre-restore-<timestamp>` (the restore is refused when it cannot be moved). The progress
  marker (`restore-in-progress`) is replaced by a rename, and an empty or damaged marker is "unknown": nothing is
  deleted. A swap that could not be undone is `StartupRestoreError::Unrecovered`, and **both entry points stop
  the start** (§1). A file without the table (a backup
  from an earlier version) is accepted: the database is restored and the attachments directory is left alone.
- **The first-boot seed runs once, guarded by a marker row** (ADR-0034 decision §5).
  `first_boot::seed_first_boot_settings` writes `FIRST_BOOT_SETTINGS` only while `settings` has no
  `first_boot.seeded` row, and writes the marker in the same transaction (also when the list is empty). It writes
  even if a migration inserted rows first, and a seeded value wins for the same key. Startup order: apply a staged
  restore, run migrations, seed, then read settings.
- Every connection opened for validation is `conn.close()`d on all paths (a
  countermeasure against lingering file locks on Windows).

## 12. Doc comments reference spec sections

The top of a module and individual design decisions cite spec sections,
maintaining the culture of tying the "why" of a design to the spec. New modules
also cite the relevant spec section at the top (measure the number of
referencing files with `rg -l 'spec §|spec M'`; as of 2026-08 roughly 40 Rust /
159 TS+Svelte files).

**Reference grammar** (prefix → target). Before consolidating, moving, or
renaming a document, count inbound references with `rg` in **both the path
form (`docs/xxx.md`) and the label/section form (`spec §N` etc.)** — measuring
only one form has produced real misjudgements (maintenance-review-2026-08 §2.1):

| Notation | Target |
| --- | --- |
| `spec §N` | §N of `ui-framework-spec.md` (**this notation is reserved for ui-framework-spec**) |
| `roadmap MN` / `spec MN` | the MN section of `roadmap.md` (M10+ live in roadmap; spec §15 only holds the initial draft M0–M9; prefer `roadmap MN` for new code) |
| `<doc> §N` / `<doc> <section label>` | The matching section of `docs/design/<doc>.md` or `docs/reviews/<doc>.md` (e.g. `attachments-plan §3.7`, `session-controller-design §5.2`, `display-preset-plan D1-c`, `choiapp-feedback-2026-09 §3.2`). `<doc>` is the file name without the extension, so the notation does not change when the directory does |
| `conventions §N` | §N of this document (section numbers are immutable) |
| `M-review YYYY-MM §N` | §N of `docs/reviews/feature-review-YYYY-MM.md` |
| `CR-N` / `AD-N` | `docs/reviews/maintainability-review-2026-07.md` (§4 and the §7 addendum) |
| `ADR-000N` | `adr/000N-*.md` |
| `Discussion #N` | GitHub Discussion (**provenance notes only** — allowed in an ADR's "Related" line and review-document context notes; never as a normative reference in code or docs body. Body text must stand alone without reading the Discussion. [ADR-0010](adr/0010-discussions-predecision-layer.en.md)) |

## 13. UI text is held through keys (Paraglide) [machine-checked: raw Japanese literals in the app layer] {#i18n-messages}

The **text version** of §9 (raw color/dimension values consolidated in the
theme). Text shown in the UI is placed under keys in `messages/{en,ja}.json`,
and components reference it **through Paraglide** (`import * as m from
'#lib/paraglide/messages.js'` → `m['key']()`; `#lib` is a subpath import from
`package.json`'s `imports`, so the extension is required). Do not hardcode raw text (Japanese
literals, etc.) into components ([ADR-0005](adr/0005-i18n-paraglide.en.md)).

- **The scope is the app layer only** (`apps/admin-template/src`). `@banto/*`
  packages hold neither dictionaries nor i18n dependencies nor `#lib` imports
  (§5); they receive text as resolved strings injected **via the layer-①
  `messages` props** (the layer-① injection method,
  [ADR-0005](adr/0005-i18n-paraglide.en.md)). Do not place `messages/*.json`
  in packages.
- The base/source locale is English (the source of truth for messages), and the
  default **display** locale is Japanese (via the custom-banto strategy in
  `locale.ts`, for zero visual regression, ADR-0005).
- Locale resolution and persistence are confined to the provider/settings layer
  (`locale.ts`) (§10). UI components hold no locale branching.
- The brand name "Banto" is not translated. Locale display names (日本語 /
  English) are held in each language's native name and not translated (a key
  with the same value in both locales).
- **Format with `formatLocale()`, switch with `switchLanguage()`** (#1266,
  [ADR-0044](adr/0044-runtime-message-overrides.md), "段階 4 で決めたこと（画面）"). For a display language an
  administrator added, Paraglide's `getLocale()` answers that language's
  **fallback locale** (`en` / `ja`). Pass `formatLocale()`
  (`#lib/banto/displayLanguage.js`) to date, number and language-name
  formatting (`Intl.*`, `toLocaleString`) and to the date inputs' `locale`
  [machine-checked: eslint refuses `getLocale()` in those three places]. Switch
  the display language with `switchLanguage(code)` (`#lib/banto/locale.js`):
  Paraglide's `setLocale()` does not know the added languages and does nothing
  when the target is the standard language the current one falls back to.

Current guarantee: that the `.svelte` and `.ts` files under `apps/admin-template/src`
(excluding tests, the generated `paraglide/` and the dictionaries `messages/*.json`;
only the sample-data and search-keyword files are allowed in the script, with a reason)
have no Japanese literals outside comments is checked by grep in
`verify:architecture` (rule `raw-jp-in-app`) (the same shape as the raw-color
check in §9). Legitimate exceptions are added to the script's allowlist with a
reason.

**The app layer may opt out per preset** (display-preset-plan.md D1-c, Issue
#190): when `apps/admin-template/package.json`'s `banto.i18n` is `"raw"`
(default `"keys"` = today's behavior), a single-language app may write UI
strings directly (for a display preset such as a kiosk/standing dashboard).
`@banto/*` packages are unaffected - the layer-① `messages`-props injection
method is unchanged. When `banto.i18n = "raw"`, both `verify:architecture`
(rule `raw-jp-in-app`) and `scripts/check-i18n-nonempty.mjs` skip themselves
and print a reason (both share `readI18nMode` from
`scripts/lib/i18n-mode.mjs`).

## 14. Exclude source-shipped `.svelte.ts` packages from the dev optimizer [machine-checked]

`@banto/*` ship source (`exports` point at `./src/index.ts`, raw `.svelte.ts`
published as-is;
[publishing.md](publishing.md) / [ADR-0007](adr/0007-derived-app-dev-optimizer-exclude.en.md)).
In a derived app they become real node_modules packages, and Vite's dev
dependency optimizer hands `.svelte.ts` to `svelte.compileModule` without
preprocessing, so TS-only syntax like `import type` throws 500 (issue #150).

Invariant: **every `@banto/*` package that source-ships a `.svelte.ts` under
`src/` and is a dependency of `apps/admin-template` MUST be listed in
`apps/admin-template/vite.config.ts`'s `optimizeDeps.exclude`** (kept in sync on
new additions). Packages with only `.svelte` components
(charts/attachments/report) go through the preprocessing path and are exempt.
`@banto/ui` is **not** exempt: it ships `createToastStore()` (`toast.svelte.ts`, #220 phase 2c), so a
derived app that adds `@banto/ui` must list it in `optimizeDeps.exclude` too.
`verify:architecture` (rule `optimizedeps-svelte-source`) machine-checks that
the exclude list matches "the `@banto/*` deps of admin-template that carry a
`.svelte.ts`". The external-consumer fixture (`fixtures/external-consumer/`,
#271) carries the same set in its dependencies, its `+page.svelte` imports and
its exclude (rule `external-consumer-fixture`, which also checks that every
crate under `crates/*` is a Git dependency of the fixture's Rust side). When
adding a new `.svelte.ts`-shipping package or a public crate, add it to the
fixture too.

---

## Process (already covered in other documents)

- **Execution process** (orchestrator design → task splitting → model
  delegation → verification → PR + CI gate):
  [roadmap.md §7](roadmap.md#7-実施プロセス).
- **Feature-addition checklist** (four-condition judgment / documenting removal
  procedure / no reverse dependency / two-path symmetry / test both admin's 403
  and UI hiding):
  [template-scope.md §6](template-scope.md#6-今後の運用ルールと宿題).
- **Form in which extensions are provided** (package + deletable demo + recipe;
  do not build a runtime plugin mechanism):
  [template-scope.md §3.1](template-scope.md#31-今後の機能拡張の提供形態2026-07-15-決定).
- **Distribution** (consumed via git tag / `path:` dependency):
  [publishing.md](publishing.md).
