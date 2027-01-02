-- An ebook and its audiobook in step (ADR 0040): the map of one pair of items, made when it is
-- first asked for and made anew when a fingerprint no longer matches. A row without a map says
-- that none could be made of these two, so that it is not worked out at every opening.

CREATE TABLE in_step_maps (
    ebook_item_id     INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    audio_item_id     INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    -- What the map was made from: the ebook's file, and the audiobook's files and chapter list.
    ebook_fingerprint TEXT    NOT NULL,
    audio_fingerprint TEXT    NOT NULL,
    -- 1: an anchor for each chapter. 2: for each sentence (the aligner, later).
    level             INTEGER NOT NULL CHECK (level IN (1, 2)),
    -- {"anchors": [[seconds, chapter, progression]], "chapters": [href], "titles": [...]}.
    map_json          TEXT    CHECK (map_json IS NULL OR json_valid(map_json)),
    made_at           INTEGER NOT NULL,
    PRIMARY KEY (ebook_item_id, audio_item_id)
);
CREATE INDEX in_step_maps_audio ON in_step_maps (audio_item_id);
