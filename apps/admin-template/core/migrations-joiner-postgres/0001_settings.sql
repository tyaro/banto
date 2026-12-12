-- PostgreSQL twin of migrations-joiner-sqlite/0001_settings.sql (see that
-- file for what this migration set is). Both columns are TEXT in either
-- backend, so the table is identical.
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
