-- PostgreSQL port of migrations-sqlite/0019_message_languages.sql (see that
-- file for the why). Type mapping:
--   published INTEGER (0/1 bool stand-in) -> BOOLEAN (see 0006).
--   revision INTEGER (i64 in Rust) -> BIGINT.
--   DEFAULT (datetime('now')) -> DEFAULT (now()::text) (see 0003).
CREATE TABLE message_languages (
    code            TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    fallback_locale TEXT NOT NULL,
    published       BOOLEAN NOT NULL DEFAULT FALSE,
    revision        BIGINT NOT NULL DEFAULT 1,
    updated_by      TEXT NOT NULL,
    updated_at      TEXT NOT NULL DEFAULT (now()::text)
);
