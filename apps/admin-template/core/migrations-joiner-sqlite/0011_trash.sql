-- The joining app's set (ADR-0042): same table as the standard set's 0026_trash.sql.
-- Issue #1361: the trash (docs/design/trash-design.md section 4.1). A service
-- that uses it moves a row's copy here in the transaction that deletes the
-- row; restoring takes the copy out and inserts the row again. The table is
-- owned by the app (like every migration here); the logic lives in
-- `banto_admin_services::trash`, which documents this schema as its contract.
--
-- Deliberately NOT added to `backup.rs`'s `REQUIRED_TABLES`: a backup taken
-- before this migration existed must still be restorable.
CREATE TABLE trash (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,  -- one per deletion, never reused: restore and purge point at it
  resource    TEXT    NOT NULL,           -- e.g. 'items'
  resource_id TEXT    NOT NULL,           -- the deleted row's id as text (same shape as attachments.resource_id)
  title       TEXT    NOT NULL,           -- the name shown in the trash list (items: `name`); the search looks here
  snapshot    TEXT    NOT NULL,           -- the row's copy as JSON text (child rows included); never sent in a response
  deleted_at  TEXT    NOT NULL,           -- ISO 8601 UTC, e.g. "2026-12-30T12:34:56Z"; the retention purge compares this text
  deleted_by  TEXT,                       -- username snapshot, display only (audit already owns the real trail)
  purging_at  TEXT                        -- NULL while in the trash; ISO 8601 UTC once a purge began: not restorable, not listed, snapshot, title and deleted_by emptied
);
-- One row per record: the same record is never in the trash twice.
CREATE UNIQUE INDEX idx_trash_record ON trash(resource, resource_id);
-- The list's default order and the retention purge.
CREATE INDEX idx_trash_deleted_at ON trash(deleted_at);
