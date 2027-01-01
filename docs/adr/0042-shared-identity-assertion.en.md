# ADR-0042: The parts for sharing users across apps live in a new crate `banto-identity` (an Ed25519-signed assertion) and in a joined app's `AuthState`

> 日本語: [0042-shared-identity-assertion.md](0042-shared-identity-assertion.md)

- Status: Accepted (step B0 of Issue #1195. The 8 items that were "Open questions" were closed by the owner's
  decisions of 2026-12-11; see "Owner's decisions" below)
- Date: 2026-12-11
- Related: Issue #1195 / the downstream design document, banto-industrial PR #1529
  (`docs/common-auth/common-auth-design.md`; D1 to D13 were decided by the downstream owner on 2026-12-11) /
  [conventions.md](../conventions.md) §1, §2, §3, §4, §6, §11 /
  [ADR-0002](0002-minimal-dependencies.en.md), [ADR-0003](0003-tls-via-reverse-proxy.en.md),
  [ADR-0013](0013-sysinfo-system-metrics-feature.en.md), [ADR-0014](0014-account-bound-session-revocation.en.md),
  [ADR-0017](0017-credential-less-grant.en.md), [ADR-0031](0031-user-permissions-separate-axis.en.md),
  [ADR-0034](0034-owner-identity-builtin-admin.en.md)

## Context

The four downstream apps (banto-industrial) run together on one PC or one LAN at a site. Today each of them keeps
its own users table through banto's authentication. Users and permissions are managed in four places, and the
audit logs cannot be matched to the same person (Issue #1195).

The downstream has decided the following (D1 to D13 in §12 of its design document). This ADR does not change it.

- One app (the **issuer**) holds the users table. The other apps (**joined**) only verify an Ed25519-signed
  **assertion** the issuer gives out. They hold no users table and no passwords.
- A joined app **exchanges** the assertion for its own session at login. The browser, Tauri and WebSocket carry
  the same session token as today.
- A joined app asks the issuer to **review** each session every 60 seconds. While the issuer is down, sessions
  that are already logged in keep working until they expire, and a new login gets 503.
- API keys are out of scope (they stay in each app).

What this ADR decides is where in banto these parts live, in what shape, and how they fit banto's conventions.
Five points need fitting.

1. **Dependencies** (conventions §3). `Cargo.lock` has no signature crate (none of `ed25519`, `ring`, `rustls`.
   It does have `sha2` 0.11, `getrandom`, `rand_core`, `zeroize`, `subtle`).
2. **TLS** (ADR-0003). banto has no TLS. `reqwest` 0.13.4 is in `Cargo.lock`, but only because `tauri` pulls it,
   and it pulls no TLS implementation (`rustls`, `native-tls`, `hyper-tls`). `banto-server` has no HTTP client.
   A joined app, however, relays the user's password to the issuer, so it needs a channel whose peer it has
   verified.
3. **Session validation** (conventions §6 "a session is checked against the account on every request",
   ADR-0014). Today's `SessionLookup` takes a username and returns the row of `users` in the app's own DB. A
   joined app has no such row. `SessionStamp.account_id` and the argument of `PermissionReader` also assume
   `users.id` (`i64`).
4. **"When the store cannot answer, fail the request"** (the same section). The downstream decision (D6) lets
   logged-in sessions through while the issuer cannot be reached.
5. **Audit** (ADR-0034 §3). `AuditActor.id` and `audit_log.actor_id` are `users.id` of the app's own DB. In a
   joined app they are always empty.

## Decision

### 1. Where: the pure parts in a new crate `banto-identity`; issuer and joined behind the feature `identity`

| Place                                            | Contents                                                                                                                                                                                                                                                                                                   |
| ------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **`crates/banto-identity`** (a new public crate) | The assertion format, signing and verifying, the key list and the handover signatures, and the rule that decides when to review. **No IO**: it touches no file, network, DB, clock or random source; key seeds, `nonce`s and elapsed time are arguments. No dependency on `tokio`, `axum`, `sqlx`, `tauri` |
| Feature `identity` of `banto-admin-services`     | The issuer service (on top of `UsersService`: issue an assertion, review one, the per-app permission lists). It does not know tauri, axum or HTTP (conventions §2)                                                                                                                                         |
| Feature `identity` of `banto-server`             | The issuer's endpoints (a `Router` **separate from** `auth_routes`; the app decides which listener serves it) and the assembly of a joined `AuthState`                                                                                                                                                     |
| The app (downstream)                             | Where the keys and the join settings are stored (a protected folder), the channel to the issuer (decision §3), subcommands such as `prepare-identity` and `join-identity`, and the listener that serves the issuer's endpoints                                                                             |

- The feature `identity` is **off by default**. A build without it contains neither `banto-identity` nor the
  signature crate (the same shape as `system-metrics`, [ADR-0013](0013-sysinfo-system-metrics-feature.en.md)).
  The core does not depend on `banto-identity` (conventions §4).
- Only `banto-identity` has the signature crate as a direct dependency. Other crates use `banto-identity`'s
  types only and do not expose the signature crate's types in their own public API.

### 2. The signature dependency is `ed25519-dalek` 2.x (an "add" exception to conventions §3, the 11th)

- `ed25519-dalek = { version = "2", default-features = false, features = ["std", "zeroize"] }`. The features
  `rand_core`, `pkcs8`, `pem`, `serde` and `fast` are not used. A key is made from a 32-byte seed, and the caller
  passes the seed from the OS random source.
- Verification uses `verify_strict` (it rejects small-order public keys and non-canonical signatures).
- `Cargo.lock` gains 6 entries: `ed25519-dalek`, `ed25519`, `signature`, `curve25519-dalek`,
  `curve25519-dalek-derive`, and a second version of `sha2`, 0.10 (`ed25519-dalek` 2.x is on the `digest` 0.10
  line; `digest` 0.10, `subtle`, `zeroize`, `cpufeatures` 0.2 and `rustc_version` are already there). No C code
  is added.
- base64url (no padding) and hex are written inside `banto-identity` (a few dozen lines together; padding,
  non-canonical trailing bits and out-of-range characters are rejected). `base64` does not become a direct
  dependency. JSON is `serde_json`, and the hash for `kid` is the `sha2` 0.11 already in use.
- The comparison of candidates and how the increase was measured are under "Alternatives considered" and
  "Increase".
- **Changed in step B1 (2026-12-11, the implementation PR)**: what went in is **`ed25519-dalek` 3.x**
  (`version = "3"`, `default-features = false`, only the `zeroize` feature; 3.x has no `std` feature).
  - Why: `curve25519-dalek` 4.1.3, which 2.x pulls, has RUSTSEC-2026-0620 (a multiplication bug in the AVX-512
    backend, fixed in 5.1.0 and later), so `cargo audit` fails. A stable-toolchain build does not hit the bug,
    but adding an ignore to `.cargo/audit.toml` while a fixed version exists goes against that file's rule.
    3.0.0 has been stable since 2026-07-06 and is on the `digest` 0.11 line, so the weakness noted under
    "Alternatives considered" (two versions of `sha2`) also goes away.
  - **5** crates enter the build: `ed25519-dalek` 3.0.0, `ed25519` 3.0.0, `signature` 3.0.0, `curve25519-dalek`
    5.1.0 and `curve25519-dalek-derive`. `Cargo.lock` also lists `fiat-crypto`, used only when another backend
    is selected (it enters no build and `cargo tree` does not show it). No second version of `sha2`. No C code
    is added.
  - The API in use is the same (a key from a seed, `verify_strict`, the small-order key check). The fixed test
    vectors were checked to be the same bytes under 2.2.0 and 3.0.0.
  - The binary sizes under "Increase" were measured with 2.2 and have not been measured again with 3.x.

### 3. banto does not own the channel to the issuer; the app injects it (ADR-0003 is unchanged)

- `banto-server` adds neither TLS nor an HTTP client. A joined `AuthState` **receives from outside an async
  function** that does one round trip to the issuer (request bytes to response bytes), the same closure
  injection as `CredentialVerifier`.
- The contract of that function: **an encrypted channel whose peer has been verified to be the pinned issuer**
  (on the same PC too, so that a hijacked port cannot receive passwords as a fake issuer). The downstream
  implements it with the pinned TLS client it already has (the `banto-hub-tls-trust` family). banto ships no
  plaintext implementation outside its tests.
- The same holds for the issuer's endpoints. `banto-server` provides only a `Router`; the app owns the TLS
  listener (the downstream Hub's loopback TLS). Terminating at a reverse proxy (ADR-0003) also works.
- The signature stays as a defense separate from the channel. It keeps the identity of an assertion (the
  issuer's key) apart from the TLS certificate, and lets the issuer review without holding a session table
  (§3.3 of the downstream design document).
- Tests inside banto inject a function that calls the issuer's `Router` directly in the same process (no
  network).

### 4. The assertion format (a custom format with a fixed algorithm; not JWT)

- The string is `bia1.<base64url of the payload>.<base64url of the signature>`. `bia1` names the version and the
  algorithm (Ed25519), and **the assertion has no field that selects an algorithm**.
- What is signed is `"banto-identity-assertion-v1\n"` followed by the payload bytes as they are. The verifier
  checks the signature of the received bytes **before** reading the JSON (no canonicalization). The key list and
  the handover signatures use other prefixes (`banto-identity-keylist-v1`, `banto-identity-handover-v1`), so a
  signature cannot be reused across purposes.
- The payload is a JSON object. **Unknown, duplicate and missing fields are rejected.** Adding a field raises the
  version (`bia2`). The whole string has a length limit (about 4 KiB), checked before decoding.

| Field        | Contents                                                                                                                                                                                                                 | What a joined app checks                                                                                                                                                                         |
| ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `iss`        | The issuer's id (a random value made when the issuer was created)                                                                                                                                                        | Equals the value pinned at join                                                                                                                                                                  |
| `kid`        | The id of the signing key (hex of the first 16 bytes of the SHA-256 of the public key)                                                                                                                                   | Is in the pinned key list                                                                                                                                                                        |
| `aud`        | The audience, `<app kind>:<instance id>`                                                                                                                                                                                 | **Equals itself exactly**                                                                                                                                                                        |
| `nonce`      | The single-use value the app sent with its request (128 random bits)                                                                                                                                                     | Equals an unused value the app issued (once only)                                                                                                                                                |
| `sub`        | The never-changing id = `users.account_uid` (ADR-0034 §1)                                                                                                                                                                | The audit key and `Identity.account_id`. Never an input to authorization (one exception: the addendum at the end)                                                                                |
| `name`, `dn` | Username and display name                                                                                                                                                                                                | Length and characters. They become `Identity.id` and `Identity.name`                                                                                                                             |
| `role`       | The role for this audience                                                                                                                                                                                               | A value not in the list the app passed is rejected (`banto-server` only carries the role as a string)                                                                                            |
| `perms`      | The permissions of this audience only (names whose first segment equals the kind in `aud`)                                                                                                                               | Keep only those in the app's `PermissionCatalog`; drop unknown ones                                                                                                                              |
| `gen`        | The issuer's `users.auth_epoch`                                                                                                                                                                                          | Not compared (the issuer compares it at review)                                                                                                                                                  |
| `igen`       | The issuer's generation (a number kept outside the DB, in the same protected place as the key; advanced when the DB is restored or replaced)                                                                             | Not compared (at review the issuer compares it with the current value; a mismatch means revoked)                                                                                                 |
| `auth_time`  | When the password was verified (the issuer's clock)                                                                                                                                                                      | A record only                                                                                                                                                                                    |
| `sx`         | **The review cut-off time** (the issuer's clock, Unix seconds). Fixed at the first exchange as `auth_time` + the session's longest lifetime (normally 8 hours; for "remember", a setting, 30 days by default downstream) | Not compared (at review the issuer compares it with its own clock). **Never extended by a review**                                                                                               |
| `iat`, `ttl` | When it was issued, and for how many **seconds it can be exchanged** (default 120)                                                                                                                                       | Used **only** at an exchange: count `ttl` seconds from receipt on its own monotonic clock. `iat` is not compared to its clock. Not used as the expiry of the previous assertion sent to a review |
| `remember`   | Whether the login asked to be remembered                                                                                                                                                                                 | Selects the session's lifetime                                                                                                                                                                   |

- **The review contract** (the fields are in the table above; the exchange is in decision §6): the expiry of a
  new exchange (`ttl`, short) and the period in which an existing session can be reviewed (until `sx`) are
  **separate contracts**. The previous assertion sent to a review has usually passed `ttl` already (idle time,
  an issuer outage), so `iat` and `ttl` are not looked at.
  - Only the **same app** that registered when it joined can ask for a review (identified by its per-app
    credential, the same `aud`; the new assertion carries the same `aud`).
  - At a review the issuer checks, besides the signature (current or retired key) and `iss`: `aud` (matches the
    registration), `gen` (the current `auth_epoch`), `igen` (the issuer's current generation) and `sx` (the
    issuer's clock is before it). If any one fails, it answers "revoked" (with a reason).
  - **`sx` is not extended.** The new assertion a review returns carries `auth_time`, `sx` and `remember`
    unchanged. Once `sx` has passed, the review is refused (revoked: expired) and the user logs in again. `sx`
    and `auth_time` are both the issuer's clock, so skew between PCs does not matter.
  - `igen` guards against restoring the issuer's DB. Even if a restore rolls `auth_epoch` back, `igen` lives
    outside the DB and stays advanced, so an assertion issued before the restore cannot be reviewed even with
    the same `sub` and `gen`.
- The names of the app kinds in `aud` (`hub`, `alarm`, ...) and the permission namespaces belong to the
  downstream. banto fixes the grammar only (the kind is `[a-z][a-z0-9_]*`, like a segment of a permission name;
  the instance id is hex) and holds no list of kinds.
- **Clock skew**: wall clocks are not compared. Freshness is the `nonce`; expiry is the monotonic clock
  (`AuthState` already uses one). A joined app remembers the `nonce`s it issued in a bounded table for `ttl`.
  When `iat` is far from its own clock it only warns in the log and the status.
- The assertion type prints nothing of its contents in `Debug`. Assertions, `nonce`s and relayed passwords go
  neither into the audit `detail` nor into logs (added to conventions §6 "no secrets in the audit detail").

**Why not JWT**: (a) a format where the token selects `alg` is a source of confusion bugs; one algorithm is
enough. (b) Both ends are banto parts; no interoperation with other products is needed. (c) JWT crates
(`jsonwebtoken` and the like) bring a crypto crate such as `ring` or `aws-lc-rs`, plus PEM and base64 crates,
for a single use of EdDSA. (d) JWT expiry (`exp`) compares wall clocks, which does not suit site PCs without
time synchronization. (e) Usual JWT readers let unknown claims through; here they must be rejected.

### 5. The key list and the handover

- The issuer's key is one Ed25519 pair. **The secret key, `iss` and `igen` go neither into the DB nor into a
  backup.** The app owns where they are stored and passes them to `banto-identity` as bytes.
- The key list (`iss`, the current key, the next key) is signed with the current key. A planned rotation keeps
  every **handover** ("previous key to next key", signed with the previous key) and returns the chain from a
  given `kid` to the current key. An app that missed several rotations verifies the chain one step at a time
  from the last `kid` it trusted. If the chain breaks, pinning starts over.
- A rotation after a leak or a loss makes no handover (it cuts the chain).
- **Per-app credentials are bound to `igen` too** (owner's decision 2026-12-11, step B2a): a credential row
  holds the `igen` it was issued under, and every check compares it with the current `igen` outside the DB; a
  mismatch is refused. If a DB restore brings back the hash of a secret from before a rotation or a revocation,
  that secret can neither request an assertion, review one, nor deliver a permission list. After `igen`
  advances (that is, after every restore), every joined app gets a new credential and joins again.
- A retired key is not used for new exchanges. It is used only by the issuer's review (verifying the signature
  of the previous assertion), for the longest time a review can still arrive (until `sx`; in practice the app cuts the session earlier at
  the limit while down).
- `banto-identity` owns only the **format, signing and verifying** of the key list and the chain. Where they
  are read from, whether the storage is protected (owner, ACL), and comparing fingerprints are the app's job.

### 6. Exchange, review, and while the issuer is down

- **Exchange**: a joined app's `POST /api/auth/login` is the same endpoint as today. Behind it, the app relays
  the credentials and a new `nonce` to the issuer, verifies the returned assertion, and creates a session in
  today's `AuthState`. The assertion never goes to the browser.
- **Telling apps apart**: at join, the issuer issues a **per-app secret**. The issuer keeps only its hash (the
  same treatment as today's API keys; no new dependency). A joined app attaches that secret to every request to
  the issuer (asking for an assertion, review, delivering a permission list). The credential is bound to the
  `aud`, so an app without a credential cannot claim that `aud`. How to reissue or revoke a credential is
  decided in step B2.
- **Throttle**: the joined app's existing limit (`RateLimitPolicy`) applies **before the relay** (the same order
  as conventions §6 "throttle before the expensive check"). The issuer has its own login-failure limit, keyed by
  **`aud` plus the user's IP**: the identified joined app relays the user's IP, and the issuer counts in two
  buckets ("`aud` + IP + username" and "`aud` + IP") and adds an overall limit per `aud`. This trusts the joined
  app's report (the credential identifies the app).
- **Review**: when a request arrives and 60 seconds (the default) have passed since that session was last
  verified, the app sends "the previous assertion and a new `nonce`" to the issuer. The issuer verifies its own
  signature (the app is identified by its per-app credential), checks that `aud` matches that credential's
  registration, that the user named by `sub` exists and is enabled, that `gen` and `igen` are still current and
  that `sx` has not passed, and if all hold it returns a new assertion with **the current role and permissions**
  (`sx` unchanged). If any fails it answers "revoked". There is no timer. Only one review
  per session runs at a time, and its wait is bounded. The periodic re-check of SSE and WebSocket
  (`revalidate`) goes through the same path.
- **Four outcomes**: (1) a new assertion: replace role and permissions. (2) The issuer clearly answers
  "revoked": end the session. (3) **The issuer cannot be reached** (cannot connect, timed out): **let the
  request through on the last assertion** (until the limit), and wait a little before the next attempt (do not
  make every request wait). (4) **An answer arrived but cannot be verified** (the peer's identity, the
  signature, `aud`, `nonce` and so on do not match): **refuse that request**, do not update permissions, and
  notify operations (log, audit and so on; the means is decided in step B3). Outcome (4) is **not mixed** with
  (3): that would open a hole for a forged answer or a mix-up. Deciding that the issuer has recovered (treating
  it as back from unreachable, advancing the last-review time) is done **only on a verified answer**.
- **Limit while down**: the time since the last successful review is bounded. By default a normal session runs
  until it expires, and a remembered session is cut after 24 hours. The app counts it on its own monotonic
  clock. This is the app-side guard and is separate from `sx` (the issuer-side cut-off); it is not the value of
  `sx` (`sx` is the longest lifetime, 30 days by default for a remembered session). If the issuer recovers
  within the limit, the review passes on the previous assertion even though its `ttl` has passed.
- **Outcomes by scenario** (acceptance conditions for B1 to B3): (a) **A planned key rotation is crossed**: the
  previous assertion is verified with the retired key, the new one is issued with the current key; the
  session continues. (b) **The issuer is down longer than `ttl` and recovers**: if the downtime is within the
  limit above and the session's expiry, the first review after recovery passes on the previous assertion whose
  `ttl` has passed, and permissions are updated; a session past the limit or expiry has already been cut by the
  app. (c) **Explicit revocation** (`gen` advanced, `igen` advanced, key rebuilt after a leak): the next review
  answers revoked and the session is cut. (d) **`sx` passes**: the review is revoked (expired) and the user
  logs in again.
- **New logins**: when the issuer cannot be reached, 503 (with a reason; the same response shape as today's
  `LoginOutcome::Unavailable`). **The app never falls back to its own users table.**
- When to review, the limit and the handling of outcomes are one pure rule in `banto-identity` that takes
  elapsed time as an argument. REST's `AuthState` and the Tauri session (the desktop build) call the same rule
  (conventions §1).
- 60 seconds, 120 seconds and 24 hours are banto's defaults (the owner's decision of 2026-12-11) and are
  configurable (§14 of the downstream design document: they are not measured values).

**How the conventions are re-read** (conventions §6 is edited in the PR of step B3):

- "A session is checked against the account on every request" becomes, for a joined session, "is checked
  against the issuer within 60 seconds".
- "When the store cannot answer, fail the request; neither revoke nor let through" is replaced, for the review
  of a joined session only, by outcome (3) (while unreachable, let through up to the limit), outcome (4) (an
  answer that cannot be verified is refused) and the limit above. Only "unreachable" is let through. Self-managed sessions (today's shape) do not
  change.

### 7. `AuthState`: a third `SessionValidation` that keys the assertion by session

`SessionLookup` is keyed by username, so it cannot tell two sessions of the same user apart (normal and
remembered, for example) and cannot hold an assertion per session. Therefore:

- `SessionValidation` gets a third form (tentatively `External`). It takes two functions: login (credentials to
  a session with an assertion, or "unreachable") and review (that session's assertion to the four outcomes of
  decision §6).
- The token record (`TokenRecord`) holds a per-session **external binding** (the last assertion, its
  permissions, `sub`, and the elapsed time of the last verification). It holds no `SessionStamp` (`users.id`
  and `auth_epoch`). An `External` state rejects an account token without a binding (the same direction as
  today's "a token without a stamp is rejected").
- Permissions are read from the binding. `PermissionReader` (whose argument is `users.id`) is not called for a
  joined session. From putting `SessionPermissions` into the request extensions onward, nothing changes.
- A review awaits, so its result is applied to **the token's state after the wait** (the same rule as today's
  `settle_lookup`: a token logged out or expired during the wait does not pass).
- The shapes of `Identity`, `SessionStamp`, `SessionLookup`, `PermissionReader` and `CredentialVerifier` do not
  change. `user_auth_state` (self-managed) stays as it is; the joined assembly is a separate function.
- Grants (ADR-0017), the auth-mode generation (ADR-0034 §6), the idle limit, logout and `SseAuthBinding` apply
  to joined sessions as they do today. Grants and no-login mode do not go through the issuer.
- A joined app does not mount `users_router` or `extra_auth_router` (password change and so on).
  `GET /api/auth/status` gains where users are managed (steps B3 and B5).

Type names and arguments are decided in the PR of step B3. What this ADR fixes is the properties above.

### 8. Audit: add `actor_uid` (`users.account_uid`)

- `AuditActor` gets `uid: Option<String>` and `audit_log` gets `actor_uid` (TEXT, nullable). The migration is a
  new number in both dialects (conventions §11; released files are not changed).
- **A self-managed account session also writes `actor_uid`** (its own `users.account_uid`), so that the audit of
  the issuer app and the audit of a joined app can be queried by the same value.
- A joined session: `actor_uid` = `sub`, `actor_id` = NULL, `actor_kind` = `account`; `actor_username` and
  `actor_role` are the snapshot of the assertion at authorization (today's "snapshot at the time of
  authorization" rule).
- Grants, the built-in `admin`, local and CLI actors have no `actor_uid` (they have no `account_uid`).
- `actor_uid` is a record only, never an input to authorization (like `actor_kind`). The one exception is the
  addendum at the end (2027-01-01, Issue #1365).
- The issuer records in its own audit that it issued or refused an assertion and that a review answered
  "revoked" (with the audience `aud`; the IP reported by the relaying app, identified by its credential, is recorded as reported).

### 9. Out of scope

- **API keys** (machine connections). They stay in each app and do not go through the issuer.
- Single sign-on, and carrying or forwarding the assertion itself (`exp` and the allowed skew are decided then).
- Change notifications (a way to take effect faster than 60 seconds).
- Where the keys and the join settings are stored, checking that the storage is protected, comparing
  fingerprints, TLS, and the subcommands (decisions §1, §3, §5).
- Importing users (the downstream `import-users`).

## Steps (a summary of the table in Issue #1195)

| Step          | Contents                                                                                                                                                                                                      | Decided by this ADR                                                                                                                                                                                                                                                                                           |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| B0            | This ADR                                                                                                                                                                                                      | —                                                                                                                                                                                                                                                                                                             |
| B1            | `banto-identity`: the assertion format, signing, verifying, the key list and chain, the review rule. Test vectors (reject another `aud`, another `iss`, an unknown field, a broken signature, a used `nonce`) | Decisions §1, §2, §4, §5. The conventions §3 list and the external-consumer fixture are updated in this PR. The review rule puts `sx` (not extended), `igen`, the `aud` check and scenarios (a) to (d) of decision §6 into the test vectors                                                                   |
| B2            | Issuer: the service (`banto-admin-services`) and the endpoints (`banto-server`). Issue, review, the key list and chain, the per-app permission lists. The login-failure limit                                 | Decisions §1, §6 (how to reissue or revoke a per-app credential is also decided here). Acceptance: after a planned rotation a review passes on a retired-key assertion; revoked if `gen` or `igen` advanced or `sx` passed; another app's `aud` is refused; the returned assertion keeps `sx` and `auth_time` |
| B3            | The joined `AuthState` (`External`), the injected channel, the rules while the issuer is down. The re-reading of conventions §6                                                                               | Decisions §3, §6, §7. **The pinned TLS client does not go into banto** (the downstream owns it). Acceptance: scenarios (a) to (d), and an unverifiable answer is refused (no permission update, operations notified)                                                                                          |
| B4            | `actor_uid` in the audit (`AuditActor`, migration)                                                                                                                                                            | Decision §8. Can proceed independently of B1 to B3                                                                                                                                                                                                                                                            |
| B5            | Screens (packages): per-app permissions on the issuer's users screen, the notice in a joined app, "cannot connect" on the login screen                                                                        | —                                                                                                                                                                                                                                                                                                             |
| B6 (optional) | Split the migrations into "authentication" and "admin base"                                                                                                                                                   | Decided in step B6a (below); implemented by B6b to B6e                                                                                                                                                                                                                                                        |

**Decided in step B4 (2026-12-11, the PR for the audit's `actor_uid`; outside the feature)**:

- **The type and the value per actor**: `AuditActor.uid: Option<String>` (no `#[non_exhaustive]`). The one function
  that decides the attribution is still `AuditActor::attribute`; its input `ActorSession` gets
  `account_uid: Option<&str>`.

  | Actor                                                       | `actor_id`          | `actor_kind`            | `actor_uid`             |
  | ----------------------------------------------------------- | ------------------- | ----------------------- | ----------------------- |
  | A session of the app's own account (REST, Tauri)            | its `users.id`      | `account`               | its `users.account_uid` |
  | A joined session (`External`)                               | NULL                | `account`               | the assertion's `sub`   |
  | A marked grant, the no-login session (the built-in `admin`) | the built-in row id | `grant:<kind>`, `local` | NULL                    |
  | An unmarked grant                                           | NULL                | `grant:<kind>`          | NULL                    |
  | The CLI (in the built-in `admin`'s name)                    | the built-in row id | `cli`                   | NULL                    |
  | An actor the app builds (an API key, ...)                   | the app decides     | the app's word          | NULL (it is no account) |
  | A row without an actor (`login_failed`, ...)                | NULL                | NULL                    | NULL                    |

  A grant has no `actor_uid` whatever its identity carries (`AuthState::audit_actor` drops it). A marked session has
  none whatever the wiring passes (`attribute` drops it).

- **`AuditActor::account` takes the `uid`** (`account(username, id, uid, role)`). The actor of a joining app's login
  row (before the session exists; there is no `users.id`) is the new `AuditActor::shared_account(username, uid, role)`.
- **Migration**: the template app's `0017_audit_log_actor_uid.sql` (both dialects). `actor_uid TEXT` (nullable, no
  foreign key) and the index `idx_audit_log_actor_uid`. **Existing rows are not rewritten** (the owner's decision 7;
  not even when the account is still there). A spooled pending write without the field reads as NULL.
- **Output**: the audit list (`POST /api/audit-log/list` and Tauri's `audit_log_list`, both returning the same
  `AuditLogEntry`) gets `actorUid`, which is also a filter / sort / search field (`column_map`). The screen's type
  (`AuditLogEntry` in `auditLogAdmin.ts`) gets it too. **What the screen shows is unchanged** (step B5). There is no
  CSV export of the audit log. The actor columns of the config drafts' history
  (`config_history`) are not extended (out of scope).
- **Login / logout audit on the joining side**: written to
  [`JoinerConfig::audit`](../../crates/banto-server/src/auth/identity_joiner.rs) (required; an argument of
  `JoinerConfig::new`) in the same shape as the own `audited_credential_verifier`.
  - The issuer issued an assertion and it verified -> `login` (the actor is a copy of the assertion; `actor_uid` =
    `sub`). Like the own login, it is written at the point "the credentials were found right".
  - The issuer answered "wrong credentials" -> `login_failed` (the tried name, bounded; the other actor columns NULL).
  - **(3) unreachable, (4) unverifiable, the issuer's 429, the app's own 429, a full `nonce` table -> nothing is
    written.** The credentials were not judged, so the attempt does not count as a failure, and while the issuer is
    down an endpoint that needs no credentials could grow the log without bound (conventions §1). (4) still goes to
    the alert sink.
  - Logout: wrap `auth_routes` in the same `audit_logout_middleware` as before (the actor is built by
    `AuthState::audit_actor` from the binding before it is dropped; a logout that ends no session writes nothing). No
    new endpoint.
- **The issuer's audit**: the actor of the `issue` row carries `actor_uid` = `sub`. The refusal (`issue_failed`) and
  the review's revocation (`review_revoked`) still have no actor (`sub` is in the detail, as decided in step B2a).
- **Version**: the new public fields of `AuditActor`, `ActorSession` and `AuditEntry` and the new argument of
  `AuditActor::account` break downstream sources that write struct literals or the call (expected: major).

**Decided in step B5a (2026-12-12, the server-side PR for what the screens are told; `banto-server`. The screen
parts are step B5c)**:

- **Owner's decision (2026-12-12)**: a joining app tells its screens (3) "the issuer is not reachable" apart from
  (4) "an answer came but cannot be verified". This replaces step B3's "a login's (3) and (4) are both
  `LoginOutcome::Unavailable`; no new variant". How (3) and (4) are handled (pass, refuse, not counted, not audited,
  alerted) does not change.
- **Two new login variants**: `LoginOutcome::IdentityUnreachable` (3) and `LoginOutcome::IdentityUnverified` (4).
  Not `Unavailable(reason)`, so that the own-account `Unavailable` (Issue #204, ADR-0034 §6) keeps its shape and
  meaning. **The variants exist in every build** (no `#[cfg]`), so an exhaustive `match` does not change with the
  feature. Only an `External` state produces them. A login turned away because the `nonce` table is full, or that
  overlapped an auth-mode switch, is neither (3) nor (4) and stays `Unavailable`.
- **The login's 503 body**: the `{kind,message}` shape of `ErrorBody`, with `kind` = `identity_unreachable` /
  `identity_unverified` (snake_case like `ErrorBody`). The wording is fixed and carries no status, cause or address
  of the issuer (the cause still goes to the alert sink). `banto_core::ErrorBody` gets no variant: these are answers
  of a joining app's auth routes only, and a new variant would reach every exhaustive reader of `ErrorBody`
  (`switch (body.kind)` in `packages/admin-core/src/errors.ts`). The kinds and messages are public constants
  (`banto_server::auth::IDENTITY_UNREACHABLE_KIND` and so on) so a downstream Tauri command can answer with the
  same values. **The own-account 503 (`kind` `other`) does not change.**
- **Frontend (`createHttpAuthProvider().login` in `packages/admin-core`)**: a body with an unknown `kind` used to
  show as "503 Service Unavailable". For the login only, a body with a `kind` and a `message` now shows its
  `message` (the minimum). Handing the `kind` to the screen, and the screen parts, are step B5c.
- **Where users are managed (`GET /api/auth/status`)**: `JoinerConfig::user_management: Option<UserManagement>`
  (default `None`). Only when set, the response carries `userManagement: { name, url? }`. The route is readable
  **without credentials**, so only what the app wrote explicitly goes out: a `UserManagement` holds a display name
  (1 to 100 characters, no control characters) and an optional URL a person opens in a browser (`https://` /
  `http://` only, refused when it has a `user:pass@` part, up to 2048 bytes), and its fields cannot be written from
  outside. Nothing is derived from `iss`, `aud`, the channel's address or the credential. A joining app does not
  mount `extra_auth_router` (it needs a `UsersService`), so it serves `status` with
  `banto_server::identity::joiner_auth_status_router(&JoinerRole, GrantRegistry, AuthStatusExtras)`
  (`{ grants, ...extras }` plus the above). **The key `userManagement` is reserved by the joiner**: the same key in
  the app's `extras` is removed first, and only then the configured value is added. When nothing is configured the
  key is absent even if the app's `extras` carry it (merely layering would leave an unchecked value in a public
  response). An app with its own `status` calls `JoinerRole::fill_status_extras(&mut extras)` last, which applies
  the same rule. **The response of an own-account app and of the issuer does not change**,
  nor does a build without the feature `identity`.
- **"Not reachable" for a logged-in session**: no new route; `GET /api/auth/identity` gains
  `identityLink: { state, verifiedSecondsAgo }` (a joining app's account session only; the key is absent for an
  own account, a grant, and a build without the feature).
  - `state` is `verified` (the last review or exchange ended with a verified answer) or `unreachable` ((3): the last
    attempt did not reach the issuer and the session passes on its last assertion, so permission changes are not
    reflected). It returns to `verified` only on a verified answer (it reads `RefreshState::last_unreachable`; no
    second state is kept).
  - `verifiedSecondsAgo` is the **elapsed seconds** since the last verified answer, on the app's monotonic clock,
    not a wall-clock time: the rules count on the monotonic clock, and the value does not depend on the server's and
    the browser's clocks agreeing.
  - **(4) never shows in a 200** (the request is refused, as decided in step B3; the identity route is not let
    through). Instead, `GET /api/auth/identity` alone answers a (4) refusal with 503 and `kind` =
    `identity_unverified` (the login's kind). `require_auth`'s 500 and "no 503-like `BantoError` variant" (step B3)
    stay. Busy (the `nonce` table is full, the wait limit) is still 500.
  - **The `permissions` and the `identityLink` of one 200 come from the same moment of the record.** The check
    reads the session, its permissions and the link **under the same lock** of the token table and returns them as
    one set, on every path (passing on the current binding, a finished review, waiting for another request's
    review). The record is not read again after the check: a second read would let another request's review (a
    recovery that also shrinks the permissions) show in the link only, mixing old permissions with `verified` and
    wrongly clearing the step B5c banner.
  - The read is `AuthState::identity_link(token)` (public; it does not authorize, review or slide the idle window,
    so it is not a substitute for authorization). A downstream app with Tauri sessions returns the same value. It
    is the value at the time of the call, not necessarily that of an earlier check's permissions.
- **REST and Tauri (conventions §1)**: nothing here is mutating (no audit row is added). The Tauri login and
  identity commands are written downstream (owner's decision 3); the constants and types are public for that.
- **Not in this step**: the screen parts (step B5c), the `@banto/admin-core` types (`AuthProvider.status()`'s
  result, the identity's `identityLink`, the login result's `kind`), and a push channel for a state change (the
  screen re-reads the identity).
- **Version**: the new `LoginOutcome` variants break downstream sources that write an exhaustive `match` (already a
  major since step B4). The additions inside the feature `identity` (a `JoinerConfig` field) change the unreleased
  step B3.

**Decided in step B5c (2026-12-12, the PR for the screen parts of a joining app; `@banto/ui` and
`@banto/admin-core`. No Rust change)**:

- **Where they live**: the visual parts are in `@banto/ui` (`UserManagementNotice`, `IdentityLoginNotice`,
  `IdentityLinkBanner`, the function `identityLoginText`); reading the values and re-reading them is in
  `@banto/admin-core` (`AuthOperationResult.errorKind`, `status()`'s `userManagement`,
  `AuthProvider.identityLink()`, `createIdentityLinkMonitor`). `@banto/ui` imports no other package (conventions
  §5), so the values arrive as props. The template's real screens (users, login, layout) are not wired (owner's
  decision 3). The sample is `/ui-demo/joiner`, on mock data.
- **Login screen**: the `kind` is handed on as `AuthOperationResult.errorKind` (`error` stays the server's words).
  A screen writes `identityLoginText(errorKind, messages) ?? error`, replacing the text with its own (i18n) only
  for outcomes 3 and 4. Every other failure gives `undefined`, so **what an own account's 503 shows does not
  change**.
- **The link to where users are managed**: the server checks the URL; the places that make a link of it
  (`parseUserManagement`, `safeManagementUrl`) also let only an `http(s)` URL without credentials through.
- **Re-reading for the banner (`createIdentityLinkMonitor`)**: nothing pushes the state, so `GET
/api/auth/identity` is re-read.
  - **Every 60 seconds** (the joiner's default review interval; reading more often shows nothing new), counted from
    the end of the previous read.
  - **Only while the tab is visible and the user did something (a key, a pointer press, coming back to the tab)
    since the previous read.** A read that is due without that runs at the next such thing. `GET
/api/auth/identity` slides the session's idle window like any request (`IdleWindow::Slide`); a timer alone
    would keep the session of a screen left open from ever idling out, so it does not read on a timer alone.
  - One read at a time. `refresh()` (a navigation, for example) does not wait for the interval.
  - **One read has a deadline of 50 seconds** (`timeoutMs`; at least 1 second, it cannot be turned off). A
    connection or a body that stalls would leave the read unsettled, and neither the next read nor `refresh()`
    would get anywhere, so the deadline ends it. The read is aborted (the `AbortSignal` handed to the reader; in
    the HTTP reader it reaches `fetch` and the reading of the body, and a reader an app plugs in - Tauri, for
    example - gets the same signal) and counts as a failed read whether or not the reader honours the signal: what
    is shown stays, the next read is due 60 seconds later as usual, and a `refresh()` that was waiting reads once,
    right then. Its answer is never applied, however late it arrives. **A deadline expiring is not something the
    user did**, so a screen left alone still sends nothing after it (the idle window is not extended). Why 50
    seconds: `GET /api/auth/identity` does not only return a held value; for a session that is due for review it
    waits for the issuer's re-check. The server cuts each round trip at `request_timeout` (default 10 seconds) and
    its waiting side is bounded by `request_timeout x 4` (`VERDICT_WAIT_ROUND_TRIPS`; a key refresh is three round
    trips) = 40 seconds by default. A shorter deadline would throw away a verdict the server is about to give and
    leave the banner on its previous state. So the deadline is **longer than those 40 seconds (10 seconds of
    slack) and shorter than the interval (60 seconds)**, so a stalled read also ends before the next one is due.
    It is a different value from a data request's deadline (20 seconds). The HTTP `identityLink()` has a deadline
    of its own as well (`identityLinkTimeoutMs`, default 55 seconds - for a caller that passes no signal; a little
    longer so the monitor's 50 seconds take effect first). If the app changed the server's `request_timeout`, set
    `timeoutMs` and `identityLinkTimeoutMs` to `request_timeout x 4` plus slack (under the interval) as well.
  - **A failed read (unreachable, a 500, a stale answer) changes nothing shown.** That the server itself is
    unreachable is the connection indicator's to say (`createConnectionMonitor`); the banner speaks only about the
    link to the issuer.
  - **Generations**: `reset()` (logout, login, another tab's change; wired to `onCredentialChanged`) and `stop()`
    (unmount) start a new generation, clear what is shown at once and abort the read in flight. An answer of an
    older generation is never applied, however late it arrives (the previous user's "unreachable" does not show on
    the next user's screen). The HTTP reader also drops an answer whose token was replaced meanwhile. Reading never
    clears the token (ending a session stays `resolve`'s alone).
  - **The time for outcome 4**: the 503 carries none, so the time read earlier in the same generation is shown if
    there is one; otherwise the time line is left out.
- **Announcing**: the banner itself is not a live region. A visually hidden `role="status"` (polite) region gets
  text **only when the state changes** (became 3 or 4, became healthy again). A re-read with the same state and the
  time are not announced. The login notice answers a submit, so it is `role="alert"`.
- **REST and Tauri (conventions §1)**: nothing is mutating. A Tauri joining app passes a `read` of the same shape
  (`IdentityLinkReading`) from its own command (`AuthState::identity_link` does not slide the idle window).
- **Not in this step**: the screens and confirmation for advancing `igen` / making the keys again, a REST route
  that reads the link without sliding the idle window (with one, it could be read whether or not the user is
  active), and `errorKind` / `identityLink` in the Tauri provider.
- **Version**: additions only (optional fields, new exports). A minor.

**Decided in step B6a (2026-12-12, an ADR-only PR on how to split the migrations; no code changes, the work is steps
B6b to B6e)**:

- **Facts**: only the template app owns migrations (`apps/admin-template/core/migrations-sqlite/` and
  `migrations-postgres/`, 0001 to 0017). `banto-admin-services` owns none (conventions §11, "table definitions are
  owned by the app"). The built-in run is one `sqlx::migrate!` in `db.rs`, and two `sqlx::migrate!` cannot be applied
  to one DB (`_sqlx_migrations` would disagree; publishing.md, `recipes/add-resource.md`). The released 0014
  (`ui_settings.user_id REFERENCES users(id)`, the `owner = 'acct:' || user_id` CHECK, the INSERT of the built-in
  admin's row) and 0015 (the default of `auth.disabled` decided by `SELECT … FROM users`) depend on the users table,
  and §11's "append only" forbids rewriting them. **So merely splitting today's set by directory or by feature cannot
  keep `users` out of a joining app's new DB.**
- **Classification**: authentication = 0003 users, 0004 user_roles, 0007 user_auth_epoch, 0012 users_version, 0013
  user_permissions. Base = 0002 settings, 0005/0008/0010/0017 audit_log, 0006 attachments, 0016 config_drafts. Mixed =
  0014 ui_settings, 0015 auth_mode_defaults. Domain = 0001/0009/0011 items.
- **Shape: add a separate base-only set of migrations.** For joining apps, add a set holding only settings, audit_log
  (up to `actor_uid`), ui_settings (in a form that does not reference `users`), config_drafts, attachments and `auth.disabled*` (fixed values), in new
  directories for both dialects with **new numbering** (from 0001). Proposed names: `migrations-joiner-sqlite/` and
  `migrations-joiner-postgres/` (covered by the symmetry check of `verify-architecture.mjs` rule 11 and by
  `verify:migrations`; details in step B6c). **The existing sets and existing DBs do not change** (§11 "append
  only").
- **Alternatives rejected**:
  - Splitting today's set by directory and composing: 0014 and 0015 depend on `users`, so taking the authentication
    side out leaves the base side unable to stand; §11 forbids rewriting 0014 and 0015.
  - Running or skipping files by feature: the same reason (0014 references `users`), and `sqlx::migrate!` fixes the
    files at embed time, so running only part of one set would disagree with the applied history
    (`_sqlx_migrations`).
  - Splitting only from 0018 on: 0001 to 0017 run first, so even a new DB gets `users`.
- **Consequence: the base tables are defined in two places.** A check that the two agree (the same kind as
  `config-drafts-ddl-copies`; added to `verify:architecture`, step B6c) is added. **From now on, changing a base table
  means adding to both sets** (today's and the joiner's; new numbers, append only in both). What is compared is the
  definition of the same-named tables, columns and indexes; the numbers are not required to match.
- **A joining app keeps per-person UI settings by `account_uid` (the assertion's `sub`).** Proposed owner form:
  `owner = 'sub:' || account_uid` (instead of today's `acct:<users.id>`; a joining app has no `users.id`), and a column
  `account_uid TEXT` in place of `user_id`. The details (column name, CHECK, how the owner function in
  `ui_settings.rs` is split) are decided in the step B6d PR.
- **Moving an existing downstream DB that has `users` to a joiner is the downstream's procedure.** banto targets new
  DBs only and neither migrates nor detects existing ones (the same direction as owner's decision 7: fill `actor_uid`,
  then drop `users`).
- **Decided by the owner (2026-12-12; the four points put to them in the PR)**:
  (1) **A joining app also has the no-login mode (`auth.disabled`)** (matching the downstream design doc §9 table, "no-login mode =
  stays per app; even when joined, that app alone can go login-free", and decision §7, "grants and the no-login mode do
  not go through the issuer"). So **the base-only set also includes `auth.disabled` and `auth.disabled_role`**. A
  joiner's new DB **starts with login off** (`auth.disabled=true`; `auth.disabled_role` is `admin` as today). Today's
  0015 reads `users` to decide the default; the joiner's set does not read `users` and inserts **fixed values**. The
  rule "will not start without `auth.disabled*`" stays as it is for joiners. The `has_admin` check (whether an
  administrator account exists; `settings.rs`'s auth-mode update) when switching to a mode that requires login is not
  used by joiners (people can log in through the issuer). Whether to put a replacement check (for example, that the
  issuer setting exists) is decided in B6c and B6e. While the no-login mode is on, the audit actor has no built-in
  admin row, so `actor_id` is NULL and `actor_kind` is `local` (`builtin_admin_id` of `AuditActor::attribute` is
  `Option<i64>`; `crates/banto-admin-services/src/audit.rs`).
  (2) **How a set is chosen**: as decided in owner's decision 3 the template is not wired, so no scaffold option; the
  downstream picks a set and copies it; `db.rs` only gets a selectable form whose default is today's set.
  (3) **The restore check's baseline version (`BASELINE_MIGRATION_VERSION`) and required tables (`REQUIRED_TABLES`,
  which today requires `users`) are held per set.**
  (4) **The directory names are `migrations-joiner-sqlite/` and `migrations-joiner-postgres/`.**
- **Split into steps**: B6b = the choice of the migration set in `db.rs` (default is today's set, behavior unchanged)
  and the restore check per set. B6c = the base-only set and the agreement check. B6d = the `account_uid` owner of
  `ui_settings`. B6e = tests for a joiner's new DB and the docs (downstream-notes, upgrading, recipes).
- **B6b acceptance: protect the existing restore target from a set mix-up, not only the restore candidate.** Today's
  startup order applies a restore before the normal DB init and migration (`init_db_from_target`, in
  `banto-serve.rs`). What the restore (`apply_pending_restore_at_startup_with_attachments` in `backup.rs`) checks
  against the manifest is the staged file (the candidate), not the set of the DB that already exists at the target.
  Merely aligning the baseline version and required tables per set means that if a joiner build mistakenly points at
  a conventional DB path while a valid joiner-set staged restore exists, the swap can proceed before the normal
  migration finds the mismatch in the existing DB (and the same in the opposite direction). This is separate from
  whether a safety backup exists.
  - **Do not apply a restore to a target known to be of a different set than the chosen one.** Refuse without
    changing the original DB or its attachments (the staged file is kept and the reason is reported; whether startup
    then continues or stops is decided in the B6b PR). This is not an automatic migration of the existing DB (a
    conventional DB is not moved to the joiner set, nor the reverse; the "downstream's procedure" policy stands).
  - Kept separate: a restore into a DB of the same set is applied as today; a restore to a new path (no DB yet) is as
    today; the rescue of a broken DB (when the existing DB cannot be opened) keeps today's behavior. Only a target
    **determined** to be of a different set is refused.
  - As acceptance tests, at least "a conventional DB + a valid joiner staged restore" and the opposite direction
    ("a joiner DB + a conventional staged restore") confirm that no restore is applied and the original DB and
    attachments are unchanged.
  - **The evidence that tells a set apart is the set's baseline migrations only** (decided in the B6b PR #1207). The
    target is another set's when its `_sqlx_migrations` holds no row (version and checksum) equal to a migration of
    the chosen set **up to its baseline version**. Rows after the baseline are not evidence (a downstream that adds
    the same business migration under the same version to apps of two sets would make that one row match). A
    persistent identifier (the set's name written into the DB) is not used: conventional DBs created by released
    versions do not have one, and adding it would change existing DBs. The baseline range can be read without changing
    an existing DB, and downstream migrations come after the baseline, so they do not break it. An older DB of the
    same set (stopped before the baseline) is the same set as long as one baseline row is equal. The acceptance tests
    add "the foundation is another set's and only a downstream-added migration matches" - still refused (**once the
    joiner set exists in B6c, run it with the two real sets too, and have B6c's check confirm that the baseline ranges
    of the two sets hold no file with the same version and the same content**).
  - **A history that cannot be read to the end is kept apart from the rescue of a broken DB** (same PR). A restore is
    applied as today only when SQLite answers that the file is not a usable database (`SQLITE_NOTADB`,
    `SQLITE_CORRUPT`), or the history table is missing, not of sqlx's shape, or empty. Any other failed read
    (`SQLITE_BUSY`, `SQLITE_LOCKED`, I/O, a permission, ...) leaves the set unknown, so the restore is **not applied
    this time**: the staged file is kept, the reason is reported and startup continues (`NotApplied`), and the next
    start looks again.
- **B6b acceptance: the joiner side must not read the local `users` at startup or in restore-candidate verification
  either.** The decision (1) is "start a joiner DB, which has no `users`, with `auth.disabled=true` and do not use
  `has_admin`". But today's startup check `startup::check` (`apps/admin-template/core/src/startup.rs`; the startup in
  `banto-serve.rs` and the restore-candidate verification `check_restore_candidate` -> `check_working_copy`'s
  `check_for(.., Remedy::Restore)` share the same `check_for`) calls `UsersService::check_startup()` (the built-in
  admin row, reserved-name collisions) even when login is off, and, on a restart after login is enabled, also calls
  `has_admin()`. Changing only the settings-update branch (`settings.rs`) would still leave a joiner DB unable to pass
  the default first startup or restore, or a restart after switching to issuer login. The branch for startup and
  restore verification sits where the set is chosen, so it **goes in B6b**.
  - **On the joiner side, in both modes (login off and login required), neither `check_startup` nor `has_admin` is
    called** (the local `users` is not read). Tell the sets apart and split only the part of `check_for` that depends
    on `users`.
  - **Kept**: the required check for `auth.disabled*` (will not start without it) and the server-exposure conditions
    (the non-users checks in `check_for`, such as the no-login x public-viewing restriction for `Wiring::Headless`)
    stay as today for joiners.
  - Acceptance tests (1 and 2 need a new joiner set, so they pass in B6c or later; B6b checks it with unit tests
    against the set selector: a joiner side passes the check on a DB with no `users` table, and the conventional side
    is as today): (1) the first startup of a new joiner DB, (2) a restart after switching to issuer login (no
    `has_admin` call), (3) verifying a restore candidate of the same set (`check_restore_candidate`).
- **Version**: additions only (a new set, a selection that does not change the default; no existing column or row
  changes). Expected to be a minor by publishing.md's rule (an added migration that changes no existing column or row
  is a minor); confirmed in each step's PR.

**Decided in step B6c (2026-12-12, the foundation-only set and the consistency check)**:

- **What the set holds**: six files in `migrations-joiner-sqlite/` and `migrations-joiner-postgres/`:
  `0001_settings`, `0002_audit_log` (the result of the standard set's 0005, 0008, 0010 and 0017 as one
  `CREATE TABLE`, same column order), `0003_ui_settings`, `0004_auth_mode_defaults` (the fixed values
  `auth.disabled=true`, `auth.disabled_role=admin`), `0005_attachments`, `0006_config_drafts`. The baseline of
  `MigrationSet::Joiner` is 6 (everything in its first release); its required tables are settings, audit_log and
  ui_settings. Attachments and config drafts come last, and `pnpm scaffold` removes them together with the standard
  set's tables.
- **The `ui_settings` column is placed in this step**: `account_uid TEXT` instead of `user_id`, with the CHECK
  "`account_uid` NULL: `owner` starts with neither `sub:` nor `acct:`; not NULL: `owner = 'sub:' || account_uid`" (the
  proposal above). SQLite cannot add a table CHECK later, so the column and the CHECK are in the first
  `CREATE TABLE`. With no `users` there is no foreign key and no index (when rows are removed, and the index, are for
  B6d). An `acct:<users.id>` owner is refused in a joiner database. The service writes `sub:` owners from B6d on. The
  one service change here: `ui_put` does not name the `user_id` column for a row whose owner is not an account, so
  `local` and `grant:<kind>` rows can be written to a table without that column. **The set is not released yet, so
  if B6d changes the column name or the CHECK, `0003` can still be edited before the release** (append-only after).
- **The consistency check**: `verify:architecture`'s `foundation-tables-two-sets`
  (`scripts/lib/migration-sets.mjs`). It does not compare file text: it builds the tables the migrations leave
  behind and compares, per dialect, the definitions of the columns, constraints and indexes of the same-named tables,
  the order of the columns both have, and the PostgreSQL function. The tables come from a list (the required
  foundation tables plus those of the enabled optional features); each must be in both sets and the joiner set must
  have no other table. Something only one set has is allowed only when it
  is listed in `INTENDED_DIFFERENCES` (the owner column of `ui_settings`). A statement that touches a foundation table
  in a form the check cannot read (`DROP COLUMN`, ...) fails with "update the check". **That no file has the same
  version and the same content in both sets** is checked there (on the files) and in a crate test (on the embedded
  checksums). The rule (a change to a foundation table goes into both sets) is in conventions §11.
- **The branch in the startup check and the restore-candidate check**: `MigrationSet::has_local_users()` (`true` for
  `Standard`, `false` for `Joiner`). For a set where it is `false`, `startup::check` does not build a `UsersService`
  (no `check_startup`, no `has_admin`, in either auth mode). The required `auth.disabled*` keys and
  `Wiring::Headless`'s "no login and no public viewing: do not listen" stay. The remedy in a refusal does not name
  `create-admin` for a joiner; it says "switch to login through the issuer, or turn public viewing on".
  **`Startup.users` is `Option<StartupUsers>`** (`None` for a joiner: there is no built-in admin row, so the audit rows
  of the no-login session have a NULL `actor_id`). The template's `banto-serve` calls `with_builtin_admin_id` only for
  `Some`, and `src-tauri` refuses to start with a reason on `None` (a joiner's Tauri wiring is written downstream,
  decision 3).
- **What replaces `has_admin` is not in the service**: `SettingsService::without_local_accounts()` only stops the
  save of "login required" from calling `has_admin`. The service cannot see the issuer, so a check such as "the issuer
  is configured and answers" is made by the wiring before the save (the procedure is for the B6e docs). The default
  (not calling it) is unchanged, and forgetting it on a database without `users` makes the save fail with a storage
  error rather than pass silently.
- **Acceptance tests** (`joiner_set_tests` in `admin-template-core`, on the two real sets): (1) the first startup of
  a new joiner database (no `users` table, no login, `Startup.users` is `None`); (2) the restart after login was
  required; (3) the restore-candidate check of the same set, and a restore from staging to apply; (4) a restore is
  refused in both directions even when one downstream migration is the same in both histories; (5) the two sets
  share no migration with the same version and content; (6) settings, audit, UI settings, config drafts and
  attachments work on a database with no `users` and no built-in admin row; (7) the PostgreSQL set runs on a real
  server, with (1), (2), audit and UI settings checked there (CI's `app-postgres`; skipped without
  `BANTO_TEST_PG_URL`).
- **Not in this step**: the service side of the `sub:` owner of `ui_settings` (B6d); the docs for selecting the
  joiner set and for what to take out of the template (the demo seed, the account routes, `create-admin`) (B6e).
- **Version**: additions only (new directories, a variant, new entry points). The type of `Startup.users` is a change
  in the template app's source (followed by copying). Expected to be a minor.

**Decided in step B6d (2026-12-12, the owner of a joining app's UI settings)**:

- **The owner is `sub:<account_uid>`** (`UiSettingsOwner::Subject(String)`; `account_uid` is the assertion's `sub`).
  Owner decision (2026-12-12): a joining app keeps UI settings (the dock layout and the like) per person, because
  today's downstream apps use per-person layouts and must not lose them by joining. The row carries the same value in
  its `account_uid` column (the CHECK of the table from B6c).
- **No migration is added, and B6c's `0003_ui_settings` is not edited**: the column (`account_uid TEXT`) and the
  CHECK are as proposed and are used as they are. No index either (reads, writes and "all rows of one person" go
  through the leading `owner` of the primary key `(owner, key)`). The intended difference of the consistency check
  (`INTENDED_DIFFERENCES`, the owner column of `ui_settings`) is unchanged.
- **The wiring decides the owner, by whether the `AuthState` that authorized the session is a joining one
  (`SessionValidation::External`)**, never by what the session carries. REST's `owner_of`: a grant is its kind (in a
  joining app too); an account session of a joining state is `Subject` from `Identity::account_id` (= `sub`), and
  401 when that is missing or empty (no fallback to the name or to a shared owner); a state with its own accounts
  stays on the stamp's `users.id` as `Account` (never `sub:`, even when the identity has an `account_uid`). The
  template has no joining Tauri wiring (decision 3), so the downstream builds `Subject(<sub>)` in its own wiring for
  a session the issuer vouched for (see the doc comment of `Caller`). The service refuses an empty `sub` with
  `Unauthorized`.
- **`sub:` and `acct:` never mix**: different prefixes, different owners, and each set's table has only one of the
  two columns. Writing a `Subject` to the standard set's table, or an `Account` to the joiner set's, fails without a
  row (a storage error). **An app that switches to joining while keeping a standard-set database cannot write a
  person's UI settings** (a read answers "nothing stored"). Moving an existing database to joining is the
  downstream's procedure (decided above), and copying the `acct:<users.id>` rows to `sub:<account_uid>` belongs to it
  (the docs are for B6e).
- **A person's rows stay when the issuer deletes the user. No entry point deletes them**: the standard set removes
  them through the foreign key (`ON DELETE CASCADE`), but a joining app has no user table and no way to learn of a
  deletion at the issuer (a review only tells that a person who holds a session right now was revoked, and a
  revocation is not necessarily a deletion - a person who is enabled again should find the layout still there).
  `account_uid` is never reused, so nobody else reads the rows left behind. They are screen memory, not secrets, and
  their size is bounded by the key and value validation. A downstream that wants to clean up can run
  `DELETE FROM ui_settings WHERE owner = 'sub:<account_uid>'` in its own procedure (served by the primary key).
- **The routes follow the same rules as in an app with its own accounts**: `/api/ui-settings/*` is `require_auth`
  only (no role floor) and is not audited (each owner's own screen memory). A joining session passes the same
  `require_auth`, which includes the review against the issuer.
- **Tests**: the service (`sub:` reads, writes, conditional writes and deletes; another person's `sub`; `sub:<n>`
  against `acct:<n>`; an empty `sub`), REST (two people and a grant in a joining state, 401, no audit row added; a
  session without a `sub`; no `acct:` even with a stamp; a state with its own accounts never makes `sub:`), and the
  real joiner set (SQLite; PostgreSQL in CI's `app-postgres`).
- **The editor of config drafts follows the same rule** (a small follow-up to B6d; owner decision 2026-12-12):
  `editor_of` of REST's `/api/config/*` asks the UI settings' `owner_of` who the session is and writes that as the
  lock's holder (`config_locks.holder`). An account session of a joining state is `sub:<account_uid>` (401 when the
  `sub` is missing or empty; no fallback to the name or to a shared holder), a grant is `grant:<kind>`, and a state
  with its own accounts stays on `acct:<users.id>` (401 without a stamp). Until then an account session without a
  stamp was refused, so a joining session could not edit drafts. Holders are compared as whole strings, so
  `sub:<n>` and `acct:<n>` are different people. **No migration is added** (`holder` is an unconstrained `TEXT` in
  both sets). The lock, conflict and audit rules are unchanged: a conflict names the holder by the display name
  only, and the audit detail of an unlock is the stored holder (`sub:<account_uid>`). `actor_id` of the history
  (`config_history`) is NULL for a joining session (there is no `users.id`; the person's `account_uid` is in the
  audit row's `actor_uid`).
- **Not in this step**: the downstream docs (B6e).
- **Version**: `UiSettingsOwner` gains a variant, which breaks downstream source with an exhaustive `match`.
  `[Unreleased]` is already a major because of B4 and B5a.

**Decided in step B6e (2026-12-12, the downstream docs and the remaining test; step B6 is complete with this)**:

- **Where the procedure lives**: switching an app to a joining app is written once, in
  [recipes/join-shared-identity.en.md](../recipes/join-shared-identity.en.md) (Japanese and English).
  [upgrading.md](../upgrading.md) §4.3 and [downstream-notes.md](../downstream-notes.md) carry the main points and
  a reference only.
- **No acceptance test was added**: ① to ③ of B6a (the first start of a new joiner database, the restart after the
  switch to login through the issuer, the restore check of a candidate of the same set - none reads `users`) are
  checked by B6c's `joiner_set_tests` on the two real sets. This step adds one test, of the documented procedure
  itself: saving a person's UI settings is a storage error when the app is switched to joining on a standard
  database; `acct:` rows are copied into `sub:` rows of the new database **only by confirmed pairs (the old
  account's `users.id` and the issuer's `account_uid`)**; a person of the same name alone gets nothing; and adding
  pairs confirmed later with the same statement does not overwrite a newer value.
- **Moving UI settings**: the same name alone carries nothing over. Old settings whose pair cannot be confirmed
  stay preserved in the old database file. Banto has no route that moves them (it stays "the downstream's
  procedure"; the SQL in the docs is the procedure).
- **The check before login becomes required** (continuing B6c): before the save, the wiring checks two things:
  (1) "the issuer settings exist and a verifiable response comes back", and (2) "at least one operating
  administrator can newly log in to this app through the same path as after the switch (the same `JoinerRole`,
  that is the same `aud`, role list and permission catalog) and holds this app's administration permission".
  (1) alone lets through a healthy issuer with nobody assigned this app's administration permission (the local
  `has_admin` check is gone, so nobody could put the setting back). **"The issuer answers, but this person is
  not an administrator of this app" means: do not save.** No entry point was added in this step either (the
  template has no caller; the procedure is in the docs. An `AuthState` in no-login mode refuses logins, so the
  trial login uses a separate `AuthState` made from the same `JoinerRole`). A headless joining app switches before the start with the downstream's CLI (the place
  `create-admin` had). The downstream also keeps the way back (to `auth.disabled=true`).
- **The range of the "same version, same content" rule is now the same in the file check and the tests**: a
  match at a version within the baseline of **either** set is refused, and only a match after **both** baselines
  is allowed (a restore takes the rows up to the selected set's baseline as evidence; a derived app that added
  the same domain migration to both sets must not fail). `sameVersionSameContent` (the baselines are read from
  the constants in `db.rs`; when they cannot be read, every version is compared) and `joiner_set_tests` apply
  the same rule, with control tests in both. The assert "every joiner migration is at or below the baseline"
  was removed (it contradicts adding domain migrations after the baseline).
- **A joining app's domain tables**: a derived app that selected the joiner set adds its domain migrations after
  the joiner set's baseline (one set per database). B6c's agreement check looks for "no table other than the
  foundation tables in the joiner set", so it would fail in the derived app's copy. `JOINER_APP_TABLES` (empty
  in the template) was added to `scripts/lib/migration-sets.mjs`, and only the tables named there are allowed
  (they are still checked for not referencing `users`; a name that is listed but missing fails; a foundation
  table is compared across the two sets even when listed). The result of the check on the template is unchanged.
- **The Tauri identity command**: the public reader `AuthState::identity_link` returns the value at the call, and
  reading it apart from the check is off in either order. Read after the check, a recovery (narrowed
  permissions) puts old permissions next to `verified`. Read before it, healthy → the first timeout (within the
  grace period, so the check passes on the last assertion) puts an old `verified` in the response and the start
  of the outage is missed. So "read the link first" is not offered as a safe procedure. **A public entry point
  that returns the permissions and the link state as one set from the record the check used is needed** (today
  there is only the `pub(crate)` `authenticate_external_with_link`; not added in this step).
- **Locks of config drafts**: a lock of the holder before the switch (an old `acct:`, the no-login `local`) is
  not carried over to the new `sub:` (holders are compared as whole strings). The draft itself stays. The docs
  say to publish or release before the switch.
- **Not in this step**: the two entry points above (the administrator check at the entry point that saves the
  switch; the public one-set entry point for Tauri).
- **Version**: docs, a test and an addition to the check's lists only (`JOINER_APP_TABLES` is empty). No effect
  on the version.

Whether each step is a major or a minor release is judged in its PR against the rules in
[publishing.md](../publishing.md). Expected: the new public field of `AuditActor` (B4) and the new form of
`SessionValidation` (B3) break downstream sources that write struct literals or exhaustive `match`es.

**Follow-up to B6e (#1212, since v13.0.0)**

- A joiner uses a persistent administrator login probe built from its production `JoinerRole`.
  The probe redeems fresh credentials, requires a verified session with the admin role and every permission
  required to change this app's auth mode, and discards the trial session. The settings service takes a check
  from trusted wiring so the service can enforce its completion before the atomic write without depending on
  the issuer transport. The ordinary joiner setters refuse an unchecked save requiring login.
- REST and downstream Tauri identity commands share `AuthState::authenticate_external_with_link`.
  The session, permissions and issuer link come from one token record under one lock, including the request
  that first detects an outage and the one that detects recovery.

## Owner's decisions (2026-12-11)

The owner decided the 8 items that were "Open questions" as follows.

1. **The signature crate is `ed25519-dalek`.** Even though the downstream `Cargo.lock` has `ring`, the choice
   follows banto's conventions (no added C code, pull only what is needed).
2. **The app injects the channel to the issuer** (decision §3). The pinned TLS client is owned by a downstream
   shared crate.
3. **The template app (`banto-serve` and `src-tauri` of `admin-template`) is not wired.** The joined session on
   the Tauri side is written by the downstream apps. There is no scaffold change.
4. **The issuer tells joined apps apart by a per-app credential** (decision §6). At join the issuer issues a
   per-app secret and keeps only its hash; the joined app attaches it to each request to the issuer. An app
   without a credential cannot claim that `aud`. Reissue and revocation are decided in step B2.
5. **The key of the issuer's login-failure limit is `aud` plus the user's IP** (decision §6). It counts in two
   buckets (`aud` + IP + username, `aud` + IP) and adds an overall limit per `aud`. It trusts the joined app's
   report of the IP (the credential identifies the app).
6. **"Unreachable" and "an answer that cannot be verified" are separated** (outcomes (3) and (4) of decision
   §6). While the issuer cannot be reached, requests pass on the last assertion up to the limit (`sx` and the
   limit while down). When an answer arrives but cannot be verified (the peer's identity, the signature, `aud`
   and so on do not match), that request is refused, permissions are not updated, and operations are notified.
   Recovery is decided only on a verified answer. (Changed by the owner on 2026-12-11 after the cross review;
   it was first "an unverifiable answer is let through like unreachable".)
7. **Old `actor_uid` rows are not filled by the migration of step B4.** The downstream does it in its procedure
   before it drops its `users` table (banto does not rewrite existing rows).
8. **The defaults (review 60 seconds, assertion 120 seconds, the 24-hour limit for remembered sessions) become
   banto's defaults.** The 24 hours is the "limit while down" the app counts; it is separate from the issuer's
   cut-off time `sx` (the session's longest lifetime).

## Alternatives considered

### The signature crate

The counts were taken by adding one candidate to an empty crate that copies banto's `Cargo.lock`, running
`cargo tree -e normal,build` for both Windows (msvc) and Linux (gnu), and counting the "name + version" pairs
that are not in the original `Cargo.lock` (2026-12-11).

| Candidate                        | Added to `Cargo.lock`                                   | Assessment                                                                                                                                                                                                                |
| -------------------------------- | ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **`ed25519-dalek` 2.2 (chosen)** | 6 (one of them a second version of `sha2`, 0.10)        | Rust only. The same foundation as the RustCrypto family already in use (`argon2`, `sha2`, `digest`, `subtle`, `zeroize`). Has `verify_strict`. Features let it pull only what is needed. The smallest binary increase     |
| `ring` 0.17                      | 2 (`ring`, `untrusted`; `cc` is already there)          | The fewest crates. It builds a large C and assembly crypto library in for one use of Ed25519. The downstream already has it for TLS, so nothing is added there. It would line up if banto took rustls (it does not today) |
| `aws-lc-rs` 1.19                 | 6 (`aws-lc-sys`, `cmake`, `fs_extra`, `jobserver`, ...) | The build needs CMake and C tools. Windows builds and CI get heavier. FIPS is not a requirement                                                                                                                           |
| `ed25519-compact` 2.6            | 1 (no dependencies)                                     | The fewest, and Rust only. Its use and third-party review are narrower than `ed25519-dalek` and `ring`. Not chosen for a part that sits on a security boundary                                                            |
| Write it ourselves               | 0                                                       | Not chosen. banto does not own cryptography (the conventions §3 criteria "security boundary" and "many edge cases")                                                                                                       |
| ECDSA P-256, JWT (EdDSA)         | —                                                       | Downstream D3 decided Ed25519 and a fixed format. The reasons against JWT are in decision §4                                                                                                                              |

Weak points of `ed25519-dalek`: 2.x is on the `digest` 0.10 line, so `sha2` is present in two versions (it can
go back to one when the next line is stable). `curve25519-dalek` has had a timing-variability advisory (fixed in
4.1.3), so `cargo audit` has more to follow.

### The channel to the issuer

| Option                                                            | Assessment                                                                                                                                                                                                                                                                   |
| ----------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **A. The app injects it (chosen)**                                | No dependency is added to banto. ADR-0003 stays as it is. The downstream already has a pinned TLS client. Weak points: banto alone cannot run a joined setup across processes (its tests run in one process), and the contract (a verified peer) cannot be enforced by types |
| B. A `tokio-rustls` and `hyper-util` client inside `banto-server` | `Cargo.lock` gains 6 (`rustls`, `rustls-pki-types`, `rustls-webpki`, `tokio-rustls`, `ring`, `untrusted`). banto would own the certificate-pinning verifier. It brings in, from the client side, the rustls that ADR-0003 put on hold                                        |
| C. Make `reqwest` a direct dependency and add a TLS feature       | `reqwest` is there only through `tauri` today, without TLS. A headless build would newly contain `reqwest` and a TLS stack. More than B                                                                                                                                      |
| D. The OS TLS (`native-tls`)                                      | Needs OpenSSL on Linux. Pinning a self-signed certificate is awkward                                                                                                                                                                                                         |
| E. Plaintext on loopback, relying on the signature alone          | The signature protects the assertion but not **the relayed password** (a hijacked port on the same PC receives it as a fake issuer). A scheme that does not send the password (PAKE) is too large                                                                            |

B is reconsidered, behind a feature, when a second downstream needs the same client (see "When to reconsider").

### Binding a session to its assertion

| Option                                                                      | Assessment                                                                                                                                                            |
| --------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **a. A third form of `SessionValidation` (chosen)**                         | The token record holds the binding. The two existing forms and their users (self-managed apps) do not change                                                          |
| b. Keep `SessionLookup` and hold a username-to-last-assertion table outside | Two sessions of the same user cannot be told apart. There is no hook to clean the table on logout or expiry                                                           |
| c. Change the argument of `SessionLookup` to a session reference            | The function shape changes for every downstream, self-managed apps included, with no gain on the self-managed side                                                    |
| d. A separate state type for joined apps                                    | The token table, grants, the auth-mode generation and the SSE binding would exist twice. `require_auth` and every endpoint take `AuthState`, so it would be a rewrite |

### How the issuer tells apps apart, and the key of the login-failure limit

| Option                                                                               | Assessment                                                                                                                                 |
| ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------ |
| **A per-app secret (only the hash kept) binding a credential to the `aud` (chosen)** | The same treatment as today's API keys, with no new dependency. An app without a credential cannot claim an `aud`                          |
| Only the `aud` registered at join                                                    | An `aud` is a public value, so merely claiming it could ask for assertions and replace permission lists. Not chosen                        |
| A key pair per app (the app signs its requests)                                      | More to store and distribute, and a second signature-verification path. A secret is enough for the relay. Not chosen                       |
| **`aud` plus the user's IP (chosen)**                                                | Naming a user cannot fill another app's or another IP's bucket. The per-`aud` overall limit contains one runaway joined app                |
| `aud` plus username                                                                  | A user of another app could lock a user out by naming them. Not chosen                                                                     |
| As it is (the IP stays the joined app's own; one bucket whichever app)               | The relaying app's IP is the same for all users, so one user's failures affect everyone, and the username becomes the only key. Not chosen |

## Increase (how it was measured, and the result)

- `Cargo.lock`: as in the table above (6 for `ed25519-dalek`). Nothing is added to a build without the feature
  `identity`.
- Binary: an executable that only makes a key from a 32-byte seed, signs and verifies was built with
  `cargo build --release` (default profile, Windows x86_64 msvc, cargo 1.100.0) and compared with an executable
  that does nothing (137,728 bytes). `ed25519-dalek` +92 KiB (231,936), `ed25519-compact` +312 KiB (457,728),
  `ring` +349 KiB (495,616). The increase in real downstream binaries is measured and written in the PR of step
  B1.

## The four template-scope criteria

| #   | Criterion      | Judgement                                                                                                                                                                                          |
| --- | -------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Cross-cutting  | Partly. A site with one app does not need it. Setups with several banto apps at one site all need it, and the four downstream apps use it                                                          |
| 2   | Easy to remove | Yes. The feature `identity` is off by default. If unused, delete `crates/banto-identity` and the feature definitions. `actor_uid` (B4) is outside the feature and stays                            |
| 3   | No substitute  | Partly. An external authentication server (an OIDC product) can also unify users, but it adds a service, and the parts that connect it to banto's sessions, permissions and audit are still needed |
| 4   | Domain-free    | Yes. It carries no industry knowledge. The names of app kinds and the permission namespaces belong to the downstream                                                                               |

Criteria 1 and 3 hold conditionally, so this is **an option, not core** (template-scope §3).

## Consequences

- One more public crate (`banto-identity`). It is added to the external-consumer fixture (rule
  `external-consumer-fixture`).
- One more exception to "do not add dependencies" (the 11th). conventions §3 announces it. `Cargo.toml` and
  `Cargo.lock` change in step B1.
- banto still has no TLS, and ADR-0003 does not change. In return, "the channel reaches the pinned peer" in a
  joined setup is the downstream's responsibility and cannot be verified by banto's tests.
- If the issuer is taken, the human permissions of every app are taken (an assertion for any user and
  permission can be made). Keeping the key out of the DB and backups and protecting its storage are the app's
  job; banto's parts cannot enforce them.
- A joined app holds the user's password in memory while relaying it (each app already does today).
- A permission change or a revocation takes up to 60 seconds to reach a joined app. While the issuer is down it
  does not take effect until the limit. An answer that cannot be verified is not let through, so a forged
  issuer's answer cannot change permissions (operations are notified).
- `audit_log` gains one column. `actor_id` is always NULL in a joined app, and the key for finding a person is
  `actor_uid`.
- **Not verified**: a `src-tauri` build with `ed25519-dalek` (it cannot be compiled in this sandbox), and the
  size in real downstream binaries.

## When to reconsider

- If the only consumer stays one downstream product family and fewer of its apps use this, remove it from banto
  and let the downstream own it.
- `ed25519-dalek` or `curve25519-dalek` leaves a serious defect unfixed or stops being maintained. Or the next
  line becomes stable and `sha2` can go back to one version (upgrade).
- banto decides to take rustls (the reconsideration condition of ADR-0003). Then reconsider moving the
  signature to `ring` as well.
- A second downstream cannot own a pinned TLS client itself (reconsider option B behind a feature).
- Single sign-on or forwarding of assertions is added (`nonce` cannot be used there, so expiry and clock skew
  are decided again, with a new version).
- Sites report that 60 seconds is too slow for a review (add the change-notification endpoint).

## Addendum (2027-01-01, Issue #1365): `sub` (`actor_uid`) decides "did I write this row", and nothing else

The decision table's `sub` and the `actor_uid` of section 8 say "never an input to authorization". Record comments
(Issue #1365, decision K6 in section 4.2 of [record-comments-design.md](../design/record-comments-design.md), in
Japanese) let only the writer edit a comment and only the writer or an admin delete it; for that, this one use is
allowed ([ADR-0034](0034-owner-identity-builtin-admin.en.md) section 1 carries the same addendum). In a joining app
the value compared is **the `sub` of the assertion the app itself verified**, the same value as the same person's
at the issuer.

- The only value compared is **the one of an account session the server authenticated** - in a joining app, the
  `sub` of the assertion it verified. It is taken from the same place as the audit actor (the `uid` of what
  `AuditActor::attribute` returns, ADR-0042 section 8); there is no second way to decide it. A UID in a request's
  body, query or headers is never read.
- The only use is "did I write this row". **The role floor and the permission on the parent record are checked
  first**, and the comparison happens only for a request that passed them. It never widens a permission: a match
  does not let through what the floor or the parent's permission refuses.
- A credential-less session (a device grant, the public viewer), `local`, the built-in `admin` and the CLI count as
  having no UID. A missing or empty value never matches, not even when both sides are missing.
- The value is still not a secret, but another person's value is not put in a response, an error, an audit `detail`
  or a log. The screen gets only what the server decided (`canEdit`, `canDelete`).
- **It is still never an input to authentication**: not to signing in, not to checking or revoking a session.
- Any other use in a decision needs this addendum extended first (the ADR changes before the code).

`banto-identity` and `banto-server` do not change: they only carry the value. The comparison is in the app's wiring,
`apps/admin-template/core/src/comment_wiring.rs`.
