-- Message overrides (Issue #1266, ADR-0044 decision 5): the same table as
-- the standard set's 0018_message_overrides.sql (see that file for the why).
-- A foundation table: it is in both sets (conventions section 11).
CREATE TABLE message_overrides (
    locale      TEXT NOT NULL,
    key         TEXT NOT NULL,
    text        TEXT NOT NULL,
    source_text TEXT NOT NULL,
    updated_by  TEXT NOT NULL,
    updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (locale, key)
);
