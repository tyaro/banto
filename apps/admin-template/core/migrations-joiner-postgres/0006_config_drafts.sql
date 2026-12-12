-- PostgreSQL twin of migrations-joiner-sqlite/0006_config_drafts.sql: the
-- same four tables as the standard PostgreSQL set's 0016_config_drafts.sql
-- (see that file for the type mapping).
CREATE TABLE config_published (
    target       TEXT PRIMARY KEY,
    value        TEXT NOT NULL,
    version      BIGINT NOT NULL,
    revision     TEXT NOT NULL,
    published_at TEXT NOT NULL DEFAULT (now()::text)
);

CREATE TABLE config_history (
    target         TEXT NOT NULL,
    version        BIGINT NOT NULL,
    value          TEXT NOT NULL,
    kind           TEXT NOT NULL,
    reverted_to    BIGINT,
    actor_username TEXT,
    actor_id       BIGINT,
    actor_kind     TEXT,
    origin         TEXT,
    comment        TEXT,
    published_at   TEXT NOT NULL DEFAULT (now()::text),
    PRIMARY KEY (target, version)
);

CREATE TABLE config_drafts (
    target       TEXT PRIMARY KEY,
    value        TEXT NOT NULL,
    base_version BIGINT NOT NULL,
    revision     TEXT NOT NULL,
    updated_by   TEXT NOT NULL,
    updated_at   TEXT NOT NULL DEFAULT (now()::text)
);

CREATE TABLE config_locks (
    target         TEXT PRIMARY KEY,
    holder         TEXT NOT NULL,
    holder_name    TEXT NOT NULL,
    lease          TEXT NOT NULL,
    acquired_at_ms BIGINT NOT NULL,
    expires_at_ms  BIGINT NOT NULL
);
