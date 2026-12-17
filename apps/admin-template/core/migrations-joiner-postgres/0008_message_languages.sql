-- PostgreSQL port of migrations-joiner-sqlite/0008_message_languages.sql
-- (the same table as the standard set's 0019_message_languages.sql). Type
-- mapping:
--   published INTEGER (0/1 bool stand-in) -> BOOLEAN.
--   revision INTEGER (i64 in Rust) -> BIGINT.
--   DEFAULT (datetime('now')) -> DEFAULT (now()::text).
CREATE TABLE message_languages (
    code            TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    fallback_locale TEXT NOT NULL,
    published       BOOLEAN NOT NULL DEFAULT FALSE,
    revision        BIGINT NOT NULL DEFAULT 1,
    updated_by      TEXT NOT NULL,
    updated_at      TEXT NOT NULL DEFAULT (now()::text)
);
