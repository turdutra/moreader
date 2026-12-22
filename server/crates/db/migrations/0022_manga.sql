-- ADR 0029: manga metadata from AniList. One match per comic series, or per comic without one.

CREATE TABLE comic_match (
    id              INTEGER PRIMARY KEY,
    series_id       INTEGER UNIQUE REFERENCES series (id) ON DELETE CASCADE,
    work_id         INTEGER UNIQUE REFERENCES works (id) ON DELETE CASCADE,
    provider        TEXT    NOT NULL DEFAULT 'anilist',
    -- As in `work_match`. `unmatched`: to be asked (again) at `next_attempt_at`; `needs_review`:
    -- asked, and nothing was sure (the works are not marked so).
    state           TEXT    NOT NULL
        CHECK (state IN ('unmatched', 'auto_matched', 'needs_review', 'confirmed', 'no_match')),
    external_id     TEXT,
    score           REAL,
    -- The entry as the provider answered it (`metadata::Candidate` as JSON).
    candidate_json  TEXT    CHECK (candidate_json IS NULL OR json_valid(candidate_json)),
    -- The title that was looked up.
    title           TEXT    NOT NULL,
    fetched_at      INTEGER,
    attempts        INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER,
    -- Grows with every decision: works filled from an older one are filled again.
    revision        INTEGER NOT NULL DEFAULT 1,
    -- Somebody looked at an answer older than 90 days.
    refresh_wanted  INTEGER NOT NULL DEFAULT 0 CHECK (refresh_wanted IN (0, 1)),
    CHECK ((series_id IS NULL) <> (work_id IS NULL))
);
CREATE INDEX comic_match_entry ON comic_match (provider, external_id);

-- The entries a person can choose from.
CREATE TABLE comic_candidates (
    match_id       INTEGER NOT NULL REFERENCES comic_match (id) ON DELETE CASCADE,
    provider       TEXT    NOT NULL,
    external_id    TEXT    NOT NULL,
    score          REAL    NOT NULL,
    candidate_json TEXT    NOT NULL CHECK (json_valid(candidate_json)),
    PRIMARY KEY (match_id, provider, external_id)
);

-- What a match filled in a work, so that another one can replace exactly that. Genres and tags
-- are in `work_genre_sources` (`anilist`).
CREATE TABLE comic_fill (
    work_id     INTEGER PRIMARY KEY REFERENCES works (id) ON DELETE CASCADE,
    match_id    INTEGER REFERENCES comic_match (id) ON DELETE SET NULL,
    revision    INTEGER NOT NULL,
    description TEXT,
    authors     TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(authors)),
    age_rating  TEXT
);
