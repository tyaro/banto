-- #1295. Times are UTC Unix seconds. No plaintext credentials.
CREATE TABLE machine_tokens (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    role TEXT NOT NULL CHECK (role IN ('admin', 'editor', 'viewer')),
    verifier TEXT NOT NULL UNIQUE,
    expires_at INTEGER,
    last_used_at INTEGER,
    revoked BOOLEAN NOT NULL DEFAULT FALSE
);
