-- PostgreSQL port of migrations-joiner-sqlite/0007_message_overrides.sql
-- (the same table as the standard set's 0018_message_overrides.sql). Type
-- mapping:
--   DEFAULT (datetime('now')) -> DEFAULT (now()::text).
CREATE TABLE message_overrides (
    locale      TEXT NOT NULL,
    key         TEXT NOT NULL,
    text        TEXT NOT NULL,
    source_text TEXT NOT NULL,
    updated_by  TEXT NOT NULL,
    updated_at  TEXT NOT NULL DEFAULT (now()::text),
    PRIMARY KEY (locale, key)
);
