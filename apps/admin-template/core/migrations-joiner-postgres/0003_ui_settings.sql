-- PostgreSQL twin of migrations-joiner-sqlite/0003_ui_settings.sql (see that
-- file for the why): per-owner UI settings without `users`. Type mapping:
--   updated_at DEFAULT (datetime('now')) -> DEFAULT (now()::text).
CREATE TABLE ui_settings (
    owner       TEXT NOT NULL,
    key         TEXT NOT NULL,
    value       TEXT NOT NULL,
    revision    TEXT NOT NULL,
    account_uid TEXT,
    updated_at  TEXT NOT NULL DEFAULT (now()::text),
    PRIMARY KEY (owner, key),
    CONSTRAINT ui_settings_owner_matches_account CHECK (
        (account_uid IS NULL AND owner NOT LIKE 'sub:%' AND owner NOT LIKE 'acct:%')
        OR (account_uid IS NOT NULL AND owner = 'sub:' || account_uid)
    )
);
