-- #1297: find the newest matching body on upload, including across parents.
CREATE INDEX idx_attachments_sha256_id ON attachments(sha256, id DESC);
