-- PostgreSQL port of migrations-sqlite/0018_message_overrides.sql (see that
-- file for the why). Type mapping:
--   DEFAULT (datetime('now')) -> DEFAULT (now()::text) (see 0003).
CREATE TABLE message_overrides (
    locale      TEXT NOT NULL,
    key         TEXT NOT NULL,
    text        TEXT NOT NULL,
    source_text TEXT NOT NULL,
    updated_by  TEXT NOT NULL,
    updated_at  TEXT NOT NULL DEFAULT (now()::text),
    PRIMARY KEY (locale, key)
);
