-- The joining app's set (ADR-0042): same table as the standard set's
-- 0027_record_comments.sql. `author_uid` is the assertion's `sub` here.
--
-- Issue #1365: the comments written on a record
-- (docs/design/record-comments-design.md section 4.1). The table is owned by
-- the app (like every migration here); the logic lives in `banto_comments`,
-- whose crate doc states this schema as its contract
-- (`comment_wiring`'s test `the_migrations_are_the_crates_table_contract`).
--
-- `id` is never reused (the paging cursor and the audit trail name a comment
-- by it). `resource` / `resource_id` name the parent record, the same pair of
-- texts as `attachments` and `trash`. `author_uid` is the writer's
-- `users.account_uid` (NULL for a session without an account);
-- `author_username` / `author_name` are copies from when it was written.
-- `created_at` / `updated_at` are ISO 8601 UTC text; `updated_at` stays NULL
-- until the comment is edited.
--
-- Deliberately NOT added to `backup.rs`'s `REQUIRED_TABLES`: a backup taken
-- before this migration existed must still be restorable.
CREATE TABLE record_comments (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    resource        TEXT    NOT NULL,
    resource_id     TEXT    NOT NULL,
    body            TEXT    NOT NULL,
    author_uid      TEXT,
    author_username TEXT    NOT NULL,
    author_name     TEXT    NOT NULL,
    created_at      TEXT    NOT NULL,
    updated_at      TEXT,
    version         INTEGER NOT NULL DEFAULT 1
);
-- One page of a record's comments, newest first, by the id cursor.
CREATE INDEX idx_record_comments_record ON record_comments (resource, resource_id, id);
