# ADR-0046: Make `libsqlite3-sys` a direct dependency of `banto-storage` to register a search function on SQLite connections (confine `unsafe` to one file)

> The Japanese [`0046-sqlite-search-function.md`](0046-sqlite-search-function.md) is the source of truth; this English version follows it. If they diverge, the Japanese wins.

- Status: Proposed (the approach was decided by the owner on 2026-12-31; the dependency is added by a later PR)
- Date: 2026-12-31
- Related: Issue #1357, [design memo](../design/search-normalization-design.md) (§3 contract, §4 measurements, §7 per database),
  [conventions.md §3](../conventions.en.md), [ADR-0002](0002-minimal-dependencies.en.md)

## Context

Quick search and the "contains" / "starts with" filters should treat spelling variants (half-width and full-width kana,
full-width and ASCII letters and digits, hiragana and katakana, and so on) as the same. Stored values are not changed,
so the column has to be folded at query time. SQLite therefore needs to apply to a column the very function that folds
the search term in Rust (`banto_core::search_fold::fold`).

The only safe hook sqlx 0.9.1 offers is collation registration (`create_collation`); it has none for SQL functions.
Registering one means taking the raw handle with `lock_handle().as_raw_handle()` and calling
`sqlite3_create_function_v2` from `libsqlite3-sys`, which is `unsafe`.

## Decision

- `banto-storage` depends on `libsqlite3-sys` directly (inside the `sqlite` feature only), at the version sqlx pulls in
  (0.40.0 today; already in `Cargo.lock`, so no crate is added to the build).
- `unsafe` is confined to the one file that registers the function. Only safe functions leave it.
- The registered function only calls the folding function of `banto-core`. It is marked `SQLITE_DETERMINISTIC` and
  `SQLITE_INNOCUOUS`, returns `NULL` for `NULL`, and lets no panic reach the C side.
- The function is never used in a table definition (index, generated column, trigger, view, `CHECK`).
- PostgreSQL uses a different form (`translate` and `replace`), unrelated to this dependency.

## Alternatives considered

Measured on a file database with 100,000 rows and two text columns, `COUNT(*)`, best of 5 (development machine, release
build, SQLite 3.54.1; details in §4 of the design memo). Today's `LOWER(…) LIKE LOWER(?)` takes 107 ms for a term with
hits and 74 ms for one without.

- **Option A (adopted): a user-defined function.** 141 ms with hits, 166 ms without (1.3 to 2.2 times today). Tables and
  write paths stay as they are and the rules can change later. It is the same function as for the search term, so the two
  cannot disagree. Cost: `unsafe` and a direct dependency.
- **Option B (rejected): NFKC from `unicode-normalization`.** NFKC does not unify hiragana and katakana, and it rewrites
  characters we decided to keep apart (`①`, `㈱`, `℡`). We would still need our own table plus an exclusion table. It adds
  a crate to the default SQLite-only build, and applying it to a column inside SQLite needs function registration anyway.
- **Option C (rejected): 270 nested `replace` calls in SQL.** No `unsafe` and no dependency, but 11,064 ms with hits and
  12,240 ms without: unusable.
- **Option D (rejected): store folded values in search columns.** Fast (35 to 42 ms), but each resource needs migrations
  in two dialects and a backfill, and every write path (create, update, bulk edit, CSV import, restore from the trash,
  the generator) has to fill the columns. A row that is missed is silently never found. Changing a rule rewrites every
  row. Downstream tables need the same work.

## Consequences

- Upgrading sqlx means moving `libsqlite3-sys` with it (`links = "sqlite3"` makes a mismatch fail the build, so two
  copies of SQLite cannot slip in).
- Downstream apps that name `libsqlite3-sys` in their own `Cargo.toml` keep matching banto's version, as before.
- A folding query on a connection without the function fails with `no such function` instead of passing silently. A
  registration-only function is made public for apps that build their own pool.
- Since no table definition uses the function, the `sqlite3` command line and the backup verification connection can
  still read and write the database.
- The PR that adds the dependency also adds this ADR to the exceptions in [conventions.md §3](../conventions.en.md).

## When to revisit

When sqlx offers a safe way to register functions, move to it and drop both the direct dependency and the `unsafe`.
