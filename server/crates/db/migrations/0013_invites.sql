-- One-time invite links (ADR 0021): an admin creates an invite, whoever has its code may create
-- exactly one account with it. Only the SHA-256 of the code is stored, never the code.
--
--   created_by    the admin who made it. Their open invites go with them (CASCADE), and the
--                 application deletes them when the admin is demoted.
--   used_at       set by the one redeem that wins; `used_by` is the account it made (NULL once that
--                 account is deleted, the invite stays used).
--   library_access, max_age_rating, allow_unrated, invite_libraries
--                 what the new account may see, in the shape of `users` / `user_libraries` (0008).
--                 A library deleted meanwhile drops out: the account then sees less, never more.
CREATE TABLE invites (
    id             INTEGER PRIMARY KEY,
    token_hash     TEXT    NOT NULL UNIQUE CHECK (length(token_hash) = 64),
    created_by     INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at     INTEGER NOT NULL,
    expires_at     INTEGER NOT NULL,
    used_at        INTEGER,
    used_by        INTEGER REFERENCES users (id) ON DELETE SET NULL,
    library_access TEXT    NOT NULL DEFAULT 'all' CHECK (library_access IN ('all', 'some')),
    max_age_rating TEXT,
    allow_unrated  INTEGER NOT NULL DEFAULT 1 CHECK (allow_unrated IN (0, 1)),
    CHECK (used_by IS NULL OR used_at IS NOT NULL)
);
CREATE INDEX invites_created_by ON invites (created_by);
CREATE INDEX invites_used_by ON invites (used_by);

CREATE TABLE invite_libraries (
    invite_id  INTEGER NOT NULL REFERENCES invites (id) ON DELETE CASCADE,
    library_id INTEGER NOT NULL REFERENCES libraries (id) ON DELETE CASCADE,
    PRIMARY KEY (invite_id, library_id)
) WITHOUT ROWID;
CREATE INDEX invite_libraries_library ON invite_libraries (library_id);
