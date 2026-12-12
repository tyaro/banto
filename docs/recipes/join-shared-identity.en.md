# Recipe: Turn an app into a "joining app" (share its users with another app)

> The Japanese [`join-shared-identity.md`](join-shared-identity.md) is the source of truth; this English version follows it. If they diverge, the Japanese wins.

Created: 2026-12-12 (Issue #1195, step B6e. Decision:
[ADR-0042](../adr/0042-shared-identity-assertion.en.md); migration rules:
[conventions §11](../conventions.en.md#11-the-migration-style)).

Intended reader: **developers and AI agents of a derived app**. Use this when an app that had its own
accounts (the `users` table) becomes a **joining app** that leaves its users to another app (the **issuer**).
**The template app has no joiner wiring** (ADR-0042, "Owner's decisions" 3). The derived app assembles it, and
this recipe lists what to keep in the database, the UI settings and the Tauri wiring when it does.

Terms: the **issuer** holds the users and their passwords and issues signed assertions. A **joiner** verifies
the assertion and makes a session (`banto-server` feature `identity`, `banto_server::identity::JoinerRole`).
`account_uid` is the issuer's `users.account_uid` (the assertion's `sub`; never reused).

## The whole flow

1. Switch the migration set to the joiner set (§1).
2. Start on a **new database**. The existing database is not carried over (§2).
3. Start in no-login mode, check the issuer and that an administrator can get into this app, then switch to
   login through the issuer (§3).
4. Move personal UI settings by confirmed pairs (§4).
5. Write the Tauri wiring (§5).
6. Verify (§6).

## 1. Switch the migration set to the joiner set

A joining app's database is made by the foundation-only set `MigrationSet::Joiner` (it has no `users` table).

- **Copy the set**: copy `apps/<app>/core/migrations-joiner-sqlite/` and `migrations-joiner-postgres/` from the
  template as they are (an app copied from this version of the template already has them). **Do not edit the
  copied files.**
- **Point `migrate!` at it**: change the one line in `core/src/db.rs`,
  `pub const MIGRATION_SET: MigrationSet = MigrationSet::Standard;`, to `MigrationSet::Joiner`. The start, the
  restore checks and the backup manifest pick `sqlx::migrate!("./migrations-joiner-sqlite")` (`-postgres` for
  PostgreSQL) from this constant. An app that rewrote `db.rs` and calls `sqlx::migrate!` itself points that
  call at the same directory. **One database takes one set only** (never two `migrate!` on the same database).
- **Add your domain migrations after the baseline**: the joiner set's baseline is 6
  (`JOINER_BASELINE_MIGRATION_VERSION`; `0001_settings` to `0006_config_drafts`). Add the app's domain tables
  from `0007_…` on, with the same file name in both dialects (an app that removed attachments or config drafts
  with `pnpm scaffold` also numbers from 7). The files up to the baseline are the evidence a restore tells
  "a database of the same set" by, so do not change them and do not add any among them.
  - Write the names of the domain tables you added in `JOINER_APP_TABLES` in `scripts/lib/migration-sets.mjs`
    (empty in the template). Without it, `foundation-tables-two-sets` of `pnpm verify:architecture` fails with
    "not a foundation table".
  - Write the joiner set's migrations in the forms this check reads (`CREATE TABLE`,
    `ALTER TABLE … ADD COLUMN`, `CREATE [UNIQUE] INDEX`, data statements). A domain table cannot reference
    `users` (a joiner database has none). Keep a column that names a person as `account_uid` (TEXT).
  - If you keep the standard set as well and **add the same domain migration (same version, same content) to
    both sets**, number it after **both** baselines (the standard set's baseline is 14,
    `BASELINE_MIGRATION_VERSION`). The same content at a version within either baseline would make a restore
    take another set's database for "the same set", so `pnpm verify:architecture` and the `joiner_set` tests
    refuse it.
- **A change to a foundation table (settings, audit_log, ui_settings, attachments, the four config-draft
  tables) goes into both sets** (the standard set and the joiner set, as a new migration in each). The list of
  tables the agreement check looks at, and the intended difference (the owner column of `ui_settings`), are in
  `scripts/lib/migration-sets.mjs`. The foundation tables are Banto's; changing them in a derived app is not
  recommended (you could no longer take Banto's updates).
- **Take out** (a joiner database has no `users` and no `items`, so these do not work as they are):
  - the demo seed (`seed_if_empty` in `db.rs`; there is no `items` table);
  - the account routes: REST's `users_router` and `extra_auth_router` (the one with the password change).
    Serve `GET /api/auth/status` with `banto_server::identity::joiner_auth_status_router`. The same goes for
    the Tauri user and password commands and for the users screen;
  - `banto-serve create-admin` (it creates a local account; a joining app has none);
  - `Startup.users` returned by `startup::check` is `None`. Do not call `with_builtin_admin_id` (there is no
    built-in admin row, so the audit of a no-login session has a NULL `actor_id` and `actor_kind` `local`).

## 2. The existing database is not carried over

**A joining app starts on a new database of the joiner set. Nothing converts a database of the standard set
into the joiner set** (Banto neither migrates nor detects an existing database).

- A joiner build started on a standard database stops at the migration check (the histories disagree).
- **A restore onto a database of the other set is refused**: the restore at startup is not applied when the
  target database is found to be of another set (the database, the attachments and the reservation are left
  as they are and the reason is printed; the migration check then stops the start). Importing a backup and the
  check of a restore candidate are per set too: a backup of the standard set cannot be imported into a joining
  app (and the other way round).
- The app moves its domain data to the new database by its own procedure. If you carry the audit log over,
  fill `actor_uid` in the old rows before letting go of `users` ("Owner's decisions" 7; Banto does not rewrite
  existing rows).
- Keep the old database file (§4 uses it).

## 3. It starts in no-login mode, then switches to login through the issuer

**A joining app has the no-login mode too.** A new database starts with `auth.disabled=true` and
`auth.disabled_role=admin` (the joiner set's `0004_auth_mode_defaults`; fixed values, `users` is not read).
The two keys are required in a joining app as well: a database without them does not start. Grants and the
no-login mode do not go through the issuer.

When switching to login through the issuer (saving `auth.disabled=false`):

- **Build the settings service with `SettingsService::new(db).without_local_accounts()`** (the same on every
  path: REST, Tauri and CLI). The default service asks `users` whether an administrator account exists when
  login becomes required, which is a storage error on a joiner database (it never passes silently).
- **Before the save, the wiring checks the two things below, and saves only when both pass** (the service
  cannot see the issuer, so this check is not in the service; Banto has no entry point for it either - the
  wiring writes it):
  1. **The issuer can be verified**: the issuer settings exist (the pinned key list, `aud`, the app's
     credential, the transport) and the issuer returns a **verifiable response**.
  2. **At least one operating administrator can newly log in to this app and holds this app's administration
     permission.** Through **the same path** as the logins after the switch (the same `JoinerRole`, that is the
     same `aud`, pinned keys, role list and permission catalog), have an operating administrator enter their
     user name and password of the issuer, and see that the session made from the redeemed assertion is an
     admin of this app (the role and permission that may change the auth mode).
- **"The issuer answers, but this person is not an administrator of this app" means: do not save** (the
  acceptance condition). Check 1 alone lets through a healthy issuer that issues no assertion for this app's
  `aud`, a role that is not in this app's list, or a person without this app's administration permission. The
  local "is there an administrator account" check is gone, so switching in that state leaves an app whose
  settings nobody can put back (there is no escape like `create-admin`). Being an administrator of the issuer,
  or being listed at the issuer, does not replace it. On refusal, say which of the two did not pass (the
  password and the assertion go into no log and no audit row).
  - The shape of the trial login: in no-login mode the running app's `AuthState` refuses logins (it issues
    nothing). So make a separate `AuthState` for the check from the same `JoinerRole`
    (`JoinerRole::auth_state()`; it is in login-required mode when made), log in, look at the role and
    permissions with `authenticate_with_permissions`, and throw the session away with `logout`. Use that
    session for the check only; never hand it to a screen or a request. The login's success or failure is
    written to the joiner's audit as always.
- **Keep a way back**: for the case where the switch was made with wrong issuer settings, have a procedure
  (your own CLI on the database) that stops the app and puts `auth.disabled=true` back.
- **Headless (the `banto-serve` shape)**: it does not listen in no-login mode without public viewing (the same
  rule as before; the refusal says "switch to login through the issuer, or enable public viewing"). Someone
  who came in through public viewing is a viewer and cannot make the switch from the screen. Switch before the
  start with the app's CLI (the place `create-admin` had: run the two checks above - taking the operating
  administrator's user name and password at the terminal -, save through the `without_local_accounts()`
  service, leave one audit row). On the desktop, the no-login session (admin) can
  switch from the settings screen.

- **Publish or release the config drafts being edited before the switch** (apps that use config drafts): the
  holder of a draft's editing lock is compared as a whole string (`acct:<users.id>` for an account of the
  standard set, `local` for the no-login session, `sub:<account_uid>` for a joining session). The person
  after the switch is a different holder, so **the previous holder's lock is not carried over** (the same for
  an old `acct:` lock when you move data in §2). **The draft itself stays.** Someone with the release
  permission releases a lock that was left behind, and editing continues from there.

The restart after the switch and the restore check of a backup of the same set pass without reading `users`
(checked by `joiner_set_tests` of `admin-template-core`). The check "an administrator can get into this app"
above is the wiring's job and is not in Banto's tests (the template has no joiner wiring).

## 4. Personal UI settings (dock layout and the like)

In a joining app a person's UI settings are owned by **`sub:<account_uid>`** (`UiSettingsOwner::Subject`). It
is a different owner from the standard `acct:<users.id>`, and the table column differs too (`user_id` in the
standard set, `account_uid` in the joiner set).

- REST (`ui_settings_router` of `banto-server`) makes the `Subject` itself when the `AuthState` it was given is
  a joiner's. A grant session stays `grant:<kind>`, the desktop's no-login session stays `local`.
- **If the app is switched to joining while still on the standard database, saving personal UI settings
  answers 500** (the table has no `account_uid` column; a read finds nothing). Move to a new database of the
  joiner set, as in §2.

### Moving the old settings (confirmed pairs only)

Copy the `acct:<users.id>` rows of the old database into `sub:<account_uid>` rows of the new one. **Copy only
the people whose pair of old account and issuer `account_uid` has been confirmed.**

- **The same name alone carries nothing over.** The issuer's "tanaka" is not necessarily the person behind
  this app's old account "tanaka" (names get reused, and you would hand over somebody else's layout). An
  operator confirms the pair person by person (the issuer's `users.account_uid` and the old database's
  `users.id`).
- **Old settings whose pair cannot be confirmed are preserved separately**: keep the old database file, and
  the same statement copies the ones confirmed later (the statement below does not overwrite a row that is
  already there).

An example for SQLite (stop the app and run it with `sqlite3` on the new database; `old.sqlite3` is a copy of
the old database):

```sql
ATTACH DATABASE 'old.sqlite3' AS old;

-- Only the confirmed pairs. One old account per account_uid.
CREATE TEMP TABLE ui_owner_map (
    old_user_id INTEGER PRIMARY KEY,
    account_uid TEXT NOT NULL UNIQUE
);
INSERT INTO ui_owner_map (old_user_id, account_uid) VALUES
    (2, '<the account_uid confirmed at the issuer>');

-- Copy the confirmed people's rows. A row of the same key that is already in the new database stays.
INSERT INTO ui_settings (owner, key, value, revision, account_uid, updated_at)
SELECT 'sub:' || m.account_uid, s.key, s.value, s.revision, m.account_uid, s.updated_at
FROM old.ui_settings AS s
JOIN ui_owner_map AS m ON s.user_id = m.old_user_id
WHERE true
ON CONFLICT (owner, key) DO NOTHING;

-- The rows that were not copied (no confirmed pair). They stay in the old database.
SELECT u.id, u.username, s.key
FROM old.ui_settings AS s
JOIN old.users AS u ON u.id = s.user_id
WHERE s.user_id NOT IN (SELECT old_user_id FROM ui_owner_map)
ORDER BY u.id, s.key;

DETACH DATABASE old;
```

- The table's CHECK (`owner = 'sub:' || account_uid`) refuses an owner and a column that disagree. An owner
  starting with `acct:` does not go into a joiner database.
- `local` and `grant:<kind>` rows (`user_id` is NULL) are not a person's. If you need them, copy them with the
  owner unchanged (no `account_uid`).
- PostgreSQL has no `ATTACH`. Load the old database's `ui_settings` (and `id` and `username` of `users`) into a
  working table in the new database (for example `old_ui_settings`), run the same `INSERT … SELECT`, and drop
  the working table.
- `ui_settings_move_to_a_joiner_database_only_by_a_confirmed_mapping` in `joiner_set_tests` checks this
  procedure on the two real sets.

### Rows of people removed at the issuer

**When a user is removed at the issuer, their UI settings rows stay in the joining app** (the joining app does
not learn about the removal; `account_uid` is never reused, so nobody else reads them). To remove them, run it
in your own procedure:

```sql
DELETE FROM ui_settings WHERE owner = 'sub:<account_uid>';
```

## 5. The Tauri wiring (the derived app writes it)

The template's `src-tauri` has no joiner wiring and refuses to start when `Startup.users` is `None`. A joining
desktop app is wired by the derived app, under the same rules as REST (conventions §1).

- **The owner of UI settings**: make `UiSettingsOwner::Subject(<sub>)` from **the `sub` of a session the issuer
  vouched for**. **Refuse a session with no `sub` or an empty one** (never make the owner from the user's name,
  never fall back to `Local` or a shared owner, and never to `Account`). The no-login session is `Local`, a
  grant is its kind.
- **Return permissions and `identityLink` as values of the same instant. The public entry points of today
  cannot build that in a Tauri command**: REST's `GET /api/auth/identity` returns the `permissions` and the
  `identityLink` of one response as one set read under the same lock as the check. The entry point that
  returns that set (`authenticate_external_with_link`) is internal to `banto-server` today and not public.
  The public `AuthState::identity_link(token)` returns the value **at the call** (no check, no sliding of the
  idle window), so reading it apart from the check (`authenticate_with_permissions`) lets another request's
  review come in between **in either order**, and the banner "user management cannot be reached…" goes wrong:

  | Order                       | What happens in between                                                                                                                 | Values side by side in one response                    | Banner                                            |
  | --------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ | ------------------------------------------------- |
  | check → link                | a recovery (a review passes and narrows the permissions)                                                                                | old permissions and `verified`                         | disappears wrongly                                |
  | link → check                | a recovery (the same)                                                                                                                   | new permissions and an old `unreachable`               | stays (goes away at the next reading)             |
  | **link → check**            | **healthy → the first timeout** (the check's review does not reach the issuer; within the grace period it passes on the last assertion) | the last assertion's permissions and an old `verified` | **not shown (the start of the outage is missed)** |
  | REST (the check's own lock) | either                                                                                                                                  | the one set as the check read it                       | correct                                           |

  So "read the link first" is **not a safe procedure** (it errs on the safe side for a recovery, but misses
  the start of an outage for one reading, and the banner does not show until the next one - 60 seconds later
  by default). Making the Tauri identity command the same as REST needs **a public entry point that returns
  the permissions and the link state as one set from the record the check used** (there is none today; see
  "Not included yet"). Until then, do not build the identity reading of a joining desktop app from these two
  entry points. Do not use `identity_link` in place of authorization either.

- **If you change `request_timeout`, change the screen's deadlines with it**: an app that changes the joiner's
  `JoinerConfig::request_timeout` (10 seconds by default) sets `timeoutMs` of `createIdentityLinkMonitor`
  (50 seconds by default) and `identityLinkTimeoutMs` of the HTTP provider (55 seconds by default) to
  `request_timeout × 4` plus a margin (shorter than the 60-second reading interval). Too short a deadline
  throws away the verdict the server is about to return, and the banner stays in its previous state.
- **The settings service** is built with `without_local_accounts()` as in §3. **The login and identity
  commands** return the same `kind`, wording and `IdentityLink` as REST (`banto_server::identity` exports the
  constants and types).
- Wire the screen parts (`UserManagementNotice`, `IdentityLoginNotice`, `IdentityLinkBanner` of `@banto/ui`;
  `createIdentityLinkMonitor` of `@banto/admin-core`) into your own screens after the sample `/ui-demo/joiner`.

## 6. Verify

- `cargo test -p <app>-core joiner_set` (the joiner set's start, the restart after the switch, the restore
  check, and the move of UI settings).
- `pnpm verify:architecture` (`foundation-tables-two-sets`, dialect parity) and `pnpm verify:migrations`.
- The first start on a new database (no login) → the switch to login through the issuer → a restart → a login
  as a user of the issuer.
- **The control for the switch check**: when the issuer answers but the user entered is not an admin of this
  app (this app's administration permission was removed, or the role is not in this app's list), the switch is
  **not saved** (`auth.disabled` stays `true`; on the screen and in the CLI). It is saved only when checked
  with an administrator, and that person can then log in anew.
- With the issuer stopped: the banner (unreachable) shows, and goes away after recovery. Look at both
  directions: **healthy → the first timeout** (the banner shows with the response of that very reading, not one
  reading later) and **unreachable → recovery** (old permissions never appear next to `verified` when the
  permissions were narrowed).
- Apps that use config drafts: a draft that was being edited before the switch is still there after it, and
  can be edited once the previous holder's lock is released.
- Log in as two people: the UI settings are per person. Rename a user at the issuer: the layout stays.

## Not included yet

- **A public entry point that returns the permissions and the link state (`identityLink`) as one set from the
  record the check used** (§5; the Tauri identity command needs it. REST has it in `GET /api/auth/identity`).
- The check "an administrator can get into this app" at the entry point that saves the switch (§3; the wiring
  writes it today).
- Screens for advancing `igen` and re-creating the key; a REST route that reads the identity without sliding
  the idle window.
