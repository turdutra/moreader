-- ADR 0039 slice 13: pages that scan groups repeat in many volumes.

-- The checksum and size of the first and last pages of each comic (never the cover), as the
-- directory of its archive gives them. Only what suggestions and counts are made from: which pages
-- are hidden is decided when the page list is made, from the list's own checksums.
CREATE TABLE page_marks (
    item_id    INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    page_index INTEGER NOT NULL,
    crc32      INTEGER NOT NULL,
    size       INTEGER NOT NULL,
    PRIMARY KEY (item_id, page_index)
) STRICT, WITHOUT ROWID;
CREATE INDEX page_marks_content ON page_marks (crc32, size);

-- Which file the marks of an item were made from, also when it has none (a tar, a folder).
CREATE TABLE page_mark_reads (
    item_id     INTEGER PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
    fingerprint TEXT NOT NULL
) STRICT;

-- What a person decided to hide. Either a picture (crc32 and size) in a series or in one book, or,
-- for a page without a checksum, that page of that very file.
CREATE TABLE hidden_pages (
    id               INTEGER PRIMARY KEY,
    series_id        INTEGER REFERENCES series (id) ON DELETE CASCADE,
    work_id          INTEGER REFERENCES works (id) ON DELETE CASCADE,
    crc32            INTEGER,
    size             INTEGER,
    only_item_id     INTEGER REFERENCES items (id) ON DELETE CASCADE,
    only_index       INTEGER,
    only_fingerprint TEXT,
    -- The page it was decided on: shown in the list of the series.
    sample_item_id   INTEGER REFERENCES items (id) ON DELETE SET NULL,
    sample_index     INTEGER NOT NULL,
    hidden_by        INTEGER REFERENCES users (id) ON DELETE SET NULL,
    hidden_at        INTEGER NOT NULL,
    CHECK (
        (crc32 IS NOT NULL AND size IS NOT NULL AND only_item_id IS NULL
            AND (series_id IS NULL) <> (work_id IS NULL))
        OR (crc32 IS NULL AND size IS NULL AND series_id IS NULL AND work_id IS NULL
            AND only_item_id IS NOT NULL AND only_index IS NOT NULL AND only_fingerprint IS NOT NULL)
    )
) STRICT;
CREATE UNIQUE INDEX hidden_pages_series ON hidden_pages (series_id, crc32, size)
    WHERE series_id IS NOT NULL;
CREATE UNIQUE INDEX hidden_pages_work ON hidden_pages (work_id, crc32, size)
    WHERE work_id IS NOT NULL;
CREATE UNIQUE INDEX hidden_pages_only ON hidden_pages (only_item_id, only_index)
    WHERE only_item_id IS NOT NULL;
CREATE INDEX hidden_pages_content ON hidden_pages (crc32, size);

-- Counts up with every hide and show: how a phone learns that the page lists it keeps are old.
CREATE TABLE hidden_pages_revision (
    id       INTEGER PRIMARY KEY CHECK (id = 1),
    revision INTEGER NOT NULL
) STRICT;
INSERT INTO hidden_pages_revision (id, revision) VALUES (1, 0);
