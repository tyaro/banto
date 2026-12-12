-- PostgreSQL twin of migrations-joiner-sqlite/0004_auth_mode_defaults.sql.
-- The statements are the same in either backend (see that file for the why).
INSERT INTO settings (key, value) VALUES ('auth.disabled', 'true')
ON CONFLICT(key) DO NOTHING;

INSERT INTO settings (key, value) VALUES ('auth.disabled_role', 'admin')
ON CONFLICT(key) DO NOTHING;
