-- PostgreSQL twin of migrations-sqlite/0024_users_must_change_password.sql
-- (Issue #1351): FALSE = no (every existing row), TRUE = the account must
-- change its password before it may do anything else. A real BOOLEAN, like
-- `attachments.has_thumbnail` (0006).
ALTER TABLE users ADD COLUMN must_change_password BOOLEAN NOT NULL DEFAULT FALSE;
