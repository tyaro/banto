-- PostgreSQL twin of migrations-sqlite/0023_users_last_login_at.sql (Issue
-- #1351): NULL = no login recorded, otherwise when the account last logged in
-- with its password. TEXT like `created_at` (0003_users.sql), so the app
-- decodes it into `String`.
ALTER TABLE users ADD COLUMN last_login_at TEXT;
