-- Phase 3: metadata matching and editing (PLAN.md, "Metadata providers" and "The Inbox").
--
--   * `works.published_year`: the year a provider says the book was published.
--   * `works.locked_fields`: a JSON array of the field names a person edited by hand (`title`,
--     `subtitle`, `description`, `series`, `language`, `isbn`, `asin`, `published_year`, `authors`,
--     `narrators`, `cover`). Matching never changes a locked field.
--   * `metadata_sources`: what a provider said about a work. `raw_json` is the whole candidate
--     (the provider's own record inside it), so it can be applied again without asking the
--     provider. `applied_at` is set when the record was applied to the work.
--   * `work_match`: where a work is in the matching process. A work without a row has not been
--     looked at yet (same as `unmatched`).
--   * `match_candidates`: the candidates a person can choose from in the Inbox, best first.
ALTER TABLE works ADD COLUMN published_year INTEGER;
ALTER TABLE works ADD COLUMN locked_fields TEXT NOT NULL DEFAULT '[]'
    CHECK (json_valid(locked_fields) AND json_type(locked_fields) = 'array');

CREATE TABLE metadata_sources (
    id          INTEGER PRIMARY KEY,
    work_id     INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    provider    TEXT    NOT NULL,
    external_id TEXT    NOT NULL,
    raw_json    TEXT    NOT NULL CHECK (json_valid(raw_json)),
    fetched_at  INTEGER NOT NULL,
    applied_at  INTEGER,
    UNIQUE (work_id, provider, external_id)
);

CREATE TABLE work_match (
    work_id         INTEGER PRIMARY KEY REFERENCES works (id) ON DELETE CASCADE,
    state           TEXT    NOT NULL
        CHECK (state IN ('unmatched', 'auto_matched', 'needs_review', 'confirmed', 'no_match')),
    -- The score of the match (or of the best candidate while it needs review).
    score           REAL,
    -- Failed attempts since the last success, and the last error. A failed work stays
    -- `unmatched` and is tried again at `next_attempt_at` (unix seconds).
    attempts        INTEGER NOT NULL DEFAULT 0,
    last_error      TEXT,
    next_attempt_at INTEGER,
    updated_at      INTEGER NOT NULL
);
CREATE INDEX work_match_state ON work_match (state, updated_at);

CREATE TABLE match_candidates (
    work_id        INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    provider       TEXT    NOT NULL,
    external_id    TEXT    NOT NULL,
    score          REAL    NOT NULL,
    candidate_json TEXT    NOT NULL CHECK (json_valid(candidate_json)),
    PRIMARY KEY (work_id, provider, external_id)
);
