-- PostgreSQL twin of migrations-sqlite/0022_users_disabled_at.sql (Issue
-- #1351): NULL = enabled, otherwise when the account was disabled. TEXT like
-- `created_at` (0003_users.sql), so the app decodes it into `String`.
ALTER TABLE users ADD COLUMN disabled_at TEXT;
