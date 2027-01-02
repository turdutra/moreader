-- Follow the voice (ADR 0040, level 2): one job for one pair of items, and what it found. The
-- result holds times and places only, no text of the book.

CREATE TABLE alignments (
    ebook_item_id     INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    audio_item_id     INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    state             TEXT    NOT NULL
        CHECK (state IN ('queued', 'running', 'done', 'doubtful', 'failed')),
    -- The language of the voice model.
    language          TEXT    NOT NULL,
    -- A new number with each start: a job writes to its own only, not to one begun after it was
    -- stopped.
    run               INTEGER NOT NULL,
    -- How often it was started without an end: a job that takes the server down is given up.
    attempts          INTEGER NOT NULL DEFAULT 0,
    queued_at         INTEGER NOT NULL,
    -- The files it was made from; another file makes it stale.
    ebook_fingerprint TEXT,
    audio_fingerprint TEXT,
    -- The share of the sentences found, 0 to 1.
    matched           REAL,
    error             TEXT,
    -- {"chapters": [...], "sentences": [[chapter, start, end, offset, length]], "titles": [...]}.
    map_json          TEXT    CHECK (map_json IS NULL OR json_valid(map_json)),
    made_at           INTEGER,
    PRIMARY KEY (ebook_item_id, audio_item_id)
) STRICT;
CREATE INDEX alignments_audio ON alignments (audio_item_id);
CREATE INDEX alignments_queue ON alignments (state, queued_at);
