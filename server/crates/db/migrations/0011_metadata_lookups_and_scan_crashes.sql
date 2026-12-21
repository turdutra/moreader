-- Per-library opt-out of external metadata lookups. Off means: the titles, authors and ISBNs of
-- works whose items are all in such libraries are never sent to a provider.
ALTER TABLE libraries ADD COLUMN metadata_lookups INTEGER NOT NULL DEFAULT 1
    CHECK (metadata_lookups IN (0, 1));

-- Files that were being read when the process died, waiting for a second time (ADR 0017): one
-- death may not be the file's fault. A scan of the library that finishes forgets its rows.
CREATE TABLE scan_crashes (
    library_id  INTEGER NOT NULL REFERENCES libraries (id) ON DELETE CASCADE,
    -- The content, not the name: the same file moved is still the same file.
    fingerprint TEXT    NOT NULL,
    crashes     INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (library_id, fingerprint)
);
