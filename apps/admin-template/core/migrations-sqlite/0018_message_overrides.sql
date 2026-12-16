-- Message overrides (Issue #1266, ADR-0044 decision 5): the screen texts an
-- admin replaced at run time. One row per (locale, key); a text that has no
-- row is the standard one of `messages/<locale>.json`. A core table: every
-- `pnpm scaffold` preset keeps it.
--
-- `text` is the replacement, a plain string (only `{name}` is substituted).
-- `source_text` is the standard text AT THE TIME OF THE SAVE, so an update
-- of the app that rewords the standard text can be shown as "needs a look".
-- `updated_by` is a display name (a snapshot, like `config_drafts`), not a
-- foreign key: the row outlives the account.
--
-- Nothing here checks `locale` or `key`: the service
-- (`banto_admin_services::message_overrides`) validates them against the
-- catalog the wiring hands it, and rows whose key has gone are kept (ADR-0044
-- decision 8) - they are just not served.
--
-- The tests of `banto-admin-services` (`message_overrides/tests.rs` `DDL`,
-- and `PG_DDL` for the PostgreSQL port) re-state this table and MUST be kept
-- in sync with this file.
CREATE TABLE message_overrides (
    locale      TEXT NOT NULL,
    key         TEXT NOT NULL,
    text        TEXT NOT NULL,
    source_text TEXT NOT NULL,
    updated_by  TEXT NOT NULL,
    updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (locale, key)
);
