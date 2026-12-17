-- Message languages (Issue #1266 stage 4, ADR-0044): the same table as the
-- standard set's 0019_message_languages.sql (see that file for the why).
-- A foundation table: it is in both sets (conventions section 11).
CREATE TABLE message_languages (
    code            TEXT PRIMARY KEY NOT NULL,
    name            TEXT NOT NULL,
    fallback_locale TEXT NOT NULL,
    published       INTEGER NOT NULL DEFAULT 0,
    revision        INTEGER NOT NULL DEFAULT 1,
    updated_by      TEXT NOT NULL,
    updated_at      TEXT NOT NULL DEFAULT (datetime('now'))
);
