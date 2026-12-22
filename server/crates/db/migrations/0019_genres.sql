-- ADR 0026: genres are slugs of a fixed list (`domain::genre`) and tags are cleaned.
--
-- `work_genre_sources` keeps what each source said, unmapped: the file (`file`) and the providers
-- (`hardcover`, `audnexus`, `openlibrary`, `googlebooks`). `works.genres` and `works.tags` are
-- computed from it (`db::genres::recompute`), unless a person locked them.
CREATE TABLE work_genre_sources (
    work_id INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    source  TEXT    NOT NULL,
    terms   TEXT    NOT NULL CHECK (json_valid(terms) AND json_type(terms) = 'array'),
    PRIMARY KEY (work_id, source)
) WITHOUT ROWID;

-- So far only files filled `genres` and `tags`: keep their words as the file's.
INSERT INTO work_genre_sources (work_id, source, terms)
SELECT w.id, 'file', (SELECT json_group_array(value) FROM
    (SELECT value FROM json_each(w.genres) UNION ALL SELECT value FROM json_each(w.tags)))
FROM works w WHERE w.genres <> '[]' OR w.tags <> '[]';

-- The one-off fill of existing works. `local`: convert the file's words and take what the stored
-- provider records have. `ask`: those records had nothing, ask the provider again, slowly.
-- A row goes away when its work is done, so a restart carries on where it stopped. It has nothing
-- to do with `work_match`: no match attempt is used.
CREATE TABLE genre_backfill (
    work_id         INTEGER PRIMARY KEY REFERENCES works (id) ON DELETE CASCADE,
    stage           TEXT    NOT NULL CHECK (stage IN ('local', 'ask')),
    attempts        INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER,
    -- The providers that have answered about this book; it waits for the others.
    answered        TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(answered))
);
INSERT INTO genre_backfill (work_id, stage)
SELECT w.id, 'local' FROM works w
WHERE EXISTS (SELECT 1 FROM work_genre_sources g WHERE g.work_id = w.id)
   OR EXISTS (SELECT 1 FROM metadata_sources m WHERE m.work_id = w.id AND m.applied_at IS NOT NULL);

-- The Library's default filter of an account (ADR 0025, 0026), as JSON; NULL: no default.
ALTER TABLE user_settings ADD COLUMN library_filter TEXT
    CHECK (library_filter IS NULL OR json_valid(library_filter));

-- How the Library is sorted by default on every device (ADR 0023); NULL: by title.
ALTER TABLE user_settings ADD COLUMN library_sort TEXT;

-- The version of the mapping (`domain::genre::rules_version`) the stored lists were made with.
CREATE TABLE genre_rules (
    id      INTEGER PRIMARY KEY CHECK (id = 1),
    version INTEGER NOT NULL
);

-- The fill's own requests: how many per provider today (days since 1970, UTC), and when it asked
-- last. Kept here so that restarts do not reset the daily budget.
CREATE TABLE genre_fill_usage (
    provider TEXT    PRIMARY KEY,
    day      INTEGER NOT NULL,
    requests INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE genre_fill_pace (
    id       INTEGER PRIMARY KEY CHECK (id = 1),
    last_ask INTEGER NOT NULL
);
