-- ADR 0027: similar books and recommendations. Everything here is a cache of what Hardcover
-- said about books, shared by all users: nothing says who asked.

-- The Hardcover book id of a work, as looked up for similar books (NULL: none was found).
-- `basis` is what the look-up went by; when the work says something else now, it is redone.
CREATE TABLE similar_work_ids (
    work_id      INTEGER PRIMARY KEY REFERENCES works (id) ON DELETE CASCADE,
    hardcover_id INTEGER,
    basis        TEXT    NOT NULL,
    failed       INTEGER NOT NULL DEFAULT 0 CHECK (failed IN (0, 1)),
    checked_at   INTEGER NOT NULL
);
CREATE INDEX similar_work_ids_book ON similar_work_ids (hardcover_id);

-- One list per Hardcover book: the ids it calls similar, closest first. A failed fetch keeps the
-- ids of the last good one.
CREATE TABLE similar_lists (
    hardcover_id INTEGER PRIMARY KEY,
    fetched_at   INTEGER NOT NULL,
    outcome      TEXT    NOT NULL CHECK (outcome IN ('ok', 'empty', 'failed')),
    book_ids     TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(book_ids))
);

-- The books named by the lists.
CREATE TABLE similar_books (
    hardcover_id   INTEGER PRIMARY KEY,
    title          TEXT    NOT NULL,
    authors        TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(authors)),
    published_year INTEGER,
    description    TEXT,
    slug           TEXT    NOT NULL,
    image_url      TEXT,
    isbns          TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(isbns)),
    asins          TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(asins)),
    series         TEXT,
    series_index   REAL
);

-- Works whose list somebody is waiting for. 0: a book page; 1: the recommendations.
CREATE TABLE similar_queue (
    work_id      INTEGER PRIMARY KEY REFERENCES works (id) ON DELETE CASCADE,
    priority     INTEGER NOT NULL,
    requested_at INTEGER NOT NULL
);

-- Requests made for similar books today (days since 1970, UTC): a daily budget that restarts do
-- not reset.
CREATE TABLE similar_usage (
    id       INTEGER PRIMARY KEY CHECK (id = 1),
    day      INTEGER NOT NULL,
    requests INTEGER NOT NULL
);

CREATE INDEX metadata_sources_external ON metadata_sources (provider, external_id);
