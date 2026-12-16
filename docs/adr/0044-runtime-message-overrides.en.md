# ADR-0044: Override UI texts at run time through a hook added to Paraglide's generated code

> The Japanese [ADR-0044](0044-runtime-message-overrides.md) is authoritative.

- Status: Proposed
- Date: 2026-12-16
- Related: Issue #1266, [ADR-0005](0005-i18n-paraglide.en.md), [ADR-0042](0042-shared-identity-assertion.en.md), [conventions](../conventions.en.md) §§1, 2, 5, 10, 11, 13

## Context

In a deployed app, administrators should be able to rename terms and add display languages without a rebuild.
Texts live in `messages/{en,ja}.json` (1,720 each, 246 with placeholders). Paraglide compiles each one into a
function, and the list of languages is also fixed at build time. More than 100 files use the messages.

ADR-0005 calls for a new decision if the requirement becomes loading dictionaries at run time. This is that decision.

## Decision

**Keep Paraglide.** A build-time transform adds one step to every generated message function: if an override exists,
return it. Call sites (`m['key']()`), key types and the built-in texts do not change.

1. **Hook.** A Vite plugin transforms only `src/lib/paraglide/messages/*.js`. If the generated code does not have the
   expected shape, **the build stops**, so a Paraglide update cannot silently drop the feature.
2. **Plain text only.** Only `{name}` is replaced. A text is never treated as HTML or as an expression.
3. **Added languages.** Paraglide is given the fallback language (Japanese or English); only the hook knows the added
   one. Lookup order: the added language's text, the fallback language's override, the built-in text. Date and number
   formatting is separated from `getLocale()` and receives the added language's code (stage 4).
4. **Loading.** Overrides are read during startup (`bantoReady`) and stay fixed while a page is open. A saved change
   shows the next time a page is opened. The wait is capped at about 2 seconds. If the read is late or fails, the app
   opens with the previous copy (localStorage), or with the built-in texts when there is none.
   - The copy and the response carry a **fingerprint of the built-in texts' keys and placeholder names**, compared
     with that of the page's build. On a mismatch they are not used and the built-in texts show, so opening a new
     version offline never shows a text with old placeholders.
   - Copies are kept separately for each deployment (base path).
   - **A successful read replaces the copy even when it is empty**, so old overrides do not come back offline after a
     reset. The copy is used only when the read failed or did not finish in time.
5. **Storage.** A dedicated table, not `settings`, with one row per language and key. It keeps the override and the
   built-in text it was written against. The table is added for SQLite and PostgreSQL, in both the standard and the
   joining migration sets (§11). It is part of the database, so backup and restore need nothing extra.
6. **API.** Both REST and Tauri. Reading needs no authentication because the screens before login use it too (like
   `/api/login-notice`). Only administrators can edit, and edits are audited. The edit screen states that anyone can
   read these texts.
7. **The server validates too.** The wiring layer passes the catalog of built-in texts to the service layer (§2).
   Saving and importing refuse unknown keys, missing or extra placeholders, and texts over the length limit.
8. **App updates.** Saved overrides are never deleted. A row whose key is gone is unused, and a row whose placeholders
   no longer match is not delivered, so the built-in text shows. The edit screen marks these rows, and rows whose
   built-in text has changed, as needing review.
9. **Way back.** The edit screen and the entries leading to it cannot be overridden. Besides resetting one text or a
   whole language, "reopen with the built-in texts" (this tab only) is available as a command in the search box and as
   a URL in a browser.
10. **Placement.** Stage 3 decides, from actual use, whether the app-independent parts of validation and CSV go into
    `packages/*`. The hook, loading and edit screen stay in `admin-template` (§5). Apps with `banto.i18n` set to
    `"raw"` do not get the feature.

### Out of scope

- **Sentences made by the server**, such as input errors. They are Japanese sentences without keys and already appear
  in Japanese on an English screen. Renaming a term leaves the old term in them. Errors must first be returned as
  codes; that belongs in a separate issue.
- **The daily report template** (`reports/daily.md`). It is a file each app rewrites, not a message key.
- The single startup line that does not go through Paraglide (`app.html`), and Tauri's OS-side texts.

## Prototype results

The same main (`afcaad94`) was built three ways. Sizes are totals over all JS files; gzip is the sum per file.

| Approach                 |         JS |     gzip | Difference | Dictionary loaded separately (one language, gzip) |
| ------------------------ | ---------: | -------: | ---------: | ------------------------------------------------: |
| Current                  | 2,172.4 KB | 703.9 KB |          — |                                                 — |
| **Hook (chosen)**        | 2,297.6 KB | 717.5 KB |   +13.6 KB |                                  Only the changes |
| Run-time dictionary only | 2,077.2 KB | 653.1 KB |   −50.9 KB |                                          33–37 KB |

- One call costs the same with no overrides, about 0.1 µs with 50 overrides, and about 0.3 µs with every text
  overridden (measured in Node.js, as a guide).
- Renaming, placeholders, and a trial Chinese (`zh-Hans`, 3 texts) with Japanese fallback worked in Chromium without
  changing call sites. A text containing HTML was shown as plain characters.
- Twenty URLs were opened with every key overridden by a marker (two redirect to another settings page). No Paraglide
  text escaped the override. In a normal startup, no message was called before the screen was assembled, so the
  loading point in decision 4 is early enough.
- Type checking and 973 Vitest tests passed. Vitest uses a separate configuration and does not go through the hook.
  With the hook in the build and no overrides set, all 275 existing UI tests (`visual-ui`) also passed.
- Tauri's WebView2, the database and API, and the startup request were not tested. Stage 2 covers them. For the copy,
  these two cases are acceptance criteria:
  - Save a copy with an old version, then open a new version with changed placeholders offline: the built-in text shows.
  - Reset to the built-in texts, read the empty dictionary, then open offline: the built-in text shows.

The prototype code is on the branch [`feat/1266-i18n-overrides-prototype`](https://github.com/tyaro/banto/tree/feat/1266-i18n-overrides-prototype). It is not merged into main.

## Alternatives considered

- **A run-time dictionary only** makes the JS smaller, but nothing can be shown until the dictionary arrives. This
  affects the login screen and the guidance shown when the server cannot be reached, and it changes how existing apps
  start for a feature they may not use.
- **Replacing Paraglide** with another library or our own dictionary means rewriting more than 100 files, work in every
  derived app, and rebuilding the key type checks.
- **Rebuilding on the server after each change** needs Node.js and the sources at the customer site, and cannot work
  for Tauri apps.
- **Replacing call sites with `t('key')`** gives the same result as the hook but changes every screen of every derived
  app.

## Consequences

- Apps that do not use overrides also grow by about 14 KB (gzip). Removing the plugin restores the original output.
- We depend on the shape of Paraglide's generated code. If an update stops the build, the plugin's matching is fixed.
- In an added language, shared components (`@banto/*`) that receive no translation keep their Japanese defaults. They
  are listed and fixed before stage 4. The prototype showed that, for example, the accessible names of the tables in
  user management and the audit log are Japanese on today's English screens.
- ADR-0005 stays in force; this ADR only adds run-time overrides. After approval, ADR-0005 gets a reference to it.
