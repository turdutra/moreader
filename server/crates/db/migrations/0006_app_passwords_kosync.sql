-- App passwords for third-party apps that cannot do the token login (OPDS readers, KOReader),
-- KOReader sync progress, and the KOReader document hash of book files.

-- One row per app password. The secret is random and shown once, so only hashes are kept:
--   secret_hash     = hex SHA-256 of the secret (HTTP Basic, used by OPDS)
--   kosync_key_hash = hex SHA-256 of the lowercase hex MD5 of the secret (what KOReader sends in
--                     `x-auth-key`: it MD5-hashes the "password" before sending it)
-- SHA-256 without salt is enough: the secret has about 100 bits of randomness (see api::appauth).
CREATE TABLE app_passwords (
    id              INTEGER PRIMARY KEY,
    user_id         INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name            TEXT    NOT NULL,
    purpose         TEXT    NOT NULL CHECK (purpose IN ('opds', 'kosync', 'any')),
    secret_hash     TEXT    NOT NULL UNIQUE,
    kosync_key_hash TEXT    NOT NULL,
    created_at      INTEGER NOT NULL DEFAULT (unixepoch()),
    last_used       INTEGER
);
CREATE INDEX app_passwords_user ON app_passwords (user_id);

-- KOReader's reading position per user and document. `document` is the hash KOReader computed
-- (by default the partial MD5 of the file). `progress` is KOReader's own position string and
-- `percentage` goes from 0 to 1.
CREATE TABLE kosync_progress (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    document   TEXT    NOT NULL,
    progress   TEXT    NOT NULL,
    percentage REAL    NOT NULL,
    device     TEXT    NOT NULL,
    device_id  TEXT    NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, document)
);

-- KOReader's partial MD5 of the file (lowercase hex). NULL: not computed yet. '': the file
-- cannot be hashed (not a regular file on disk). Cleared whenever the content of the file changes.
ALTER TABLE item_files ADD COLUMN koreader_md5 TEXT;
CREATE INDEX item_files_koreader_md5 ON item_files (koreader_md5) WHERE koreader_md5 IS NOT NULL;
