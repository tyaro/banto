-- Message languages (Issue #1266 stage 4, ADR-0044): the display languages
-- an admin added besides the ones the app ships with (`messages/<locale>.json`).
-- One row per language; its texts are the `message_overrides` rows whose
-- `locale` is this `code`. A core table: every `pnpm scaffold` preset keeps it.
--
-- `code` is a BCP 47 tag in its canonical case (`zh-Hans`, `pt-BR`).
-- `name` is what the language picker shows. `fallback_locale` is the shipped
-- language shown for a text that is not translated yet. `published` is 0
-- until the admin publishes the language (an unpublished one is not served).
-- `revision` is a new random value with every write (the optimistic lock of
-- an update or a removal). It is not a counter: a language removed and added
-- again would start over, and a screen opened before that would pass.
-- `updated_by` is a display name (a snapshot, like `message_overrides`).
--
-- Nothing here checks the values, and there is no foreign key from
-- `message_overrides.locale`: the service
-- (`banto_admin_services::message_overrides`) validates them and removes a
-- language together with its texts in one transaction.
--
-- The tests of `banto-admin-services` (`message_overrides/tests.rs`
-- `LANGUAGES_DDL`, and `PG_LANGUAGES_DDL` for the PostgreSQL port) re-state
-- this table and MUST be kept in sync with this file.
CREATE TABLE message_languages (
    code            TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    fallback_locale TEXT NOT NULL,
    published       INTEGER NOT NULL DEFAULT 0,
    revision        TEXT NOT NULL,
    updated_by      TEXT NOT NULL,
    updated_at      TEXT NOT NULL DEFAULT (datetime('now'))
);
