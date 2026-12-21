-- ADR 0023: the Journal and Clippings.

-- ---------------------------------------------------------------------------------------------
-- Reads: a finished read may have only a month, or no date at all ("I don't remember")
-- ---------------------------------------------------------------------------------------------

--   date_precision  day     = `finished_on` / `started_on` are what the user said (the default);
--                   month   = only the month is known: `finished_on` is its first day;
--                   unknown = a finished read with no date at all (both dates NULL). The Journal
--                             files it under "Earlier"; statistics of a year leave it out.
--
-- The old CHECK wanted a `finished_on` on every finished read, so the table is rebuilt (SQLite
-- cannot drop a CHECK). Nothing references `reads`, and ids are copied: links to a read stay good.
CREATE TABLE reads_new (
    id          INTEGER PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    work_id     INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    status      TEXT    NOT NULL CHECK (status IN ('want', 'reading', 'finished', 'abandoned')),
    started_on  TEXT    CHECK (started_on IS NULL OR date(started_on) IS started_on),
    finished_on TEXT    CHECK (finished_on IS NULL OR date(finished_on) IS finished_on),
    format_hint TEXT    CHECK (format_hint IS NULL OR format_hint IN ('ebook', 'audiobook')),
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    deleted_at  INTEGER,
    date_precision TEXT NOT NULL DEFAULT 'day'
        CHECK (date_precision IN ('day', 'month', 'unknown')),
    -- With only the month known, the start may be any day of that month or earlier.
    CHECK (finished_on IS NULL OR started_on IS NULL OR finished_on >= started_on
           OR (date_precision = 'month' AND substr(finished_on, 1, 7) >= substr(started_on, 1, 7))),
    CHECK (status <> 'finished' OR finished_on IS NOT NULL OR date_precision = 'unknown'),
    CHECK (status NOT IN ('want', 'reading') OR finished_on IS NULL),
    CHECK (status <> 'want' OR started_on IS NULL),
    CHECK (date_precision <> 'unknown'
           OR (status = 'finished' AND finished_on IS NULL AND started_on IS NULL)),
    CHECK (date_precision <> 'month' OR finished_on IS NOT NULL)
);
INSERT INTO reads_new (id, user_id, work_id, status, started_on, finished_on, format_hint,
                       created_at, updated_at, deleted_at)
SELECT id, user_id, work_id, status, started_on, finished_on, format_hint,
       created_at, updated_at, deleted_at
FROM reads;
DROP TABLE reads;
ALTER TABLE reads_new RENAME TO reads;
CREATE INDEX reads_user_work ON reads (user_id, work_id);
CREATE INDEX reads_user_updated ON reads (user_id, updated_at);
CREATE INDEX reads_user_finished ON reads (user_id, finished_on) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX reads_one_open ON reads (user_id, work_id)
    WHERE status IN ('want', 'reading') AND deleted_at IS NULL;

-- ---------------------------------------------------------------------------------------------
-- Clippings (Recortes): what the Journal keeps
-- ---------------------------------------------------------------------------------------------

-- `id` is a UUID, chosen by the client when it creates one offline. A clipping belongs to the
-- work (it outlives the file: when a missing item is purged, `item_id` becomes NULL and the text
-- and note stay) and points at the item its place is in. `library_id` is the library that item
-- was in: what the access check looks at once the item is gone (no foreign key: a library that
-- was deleted is one a restricted user does not have).
--   quote   = the words (`quote`) and a Readium Locator (`locator_json`), like a highlight;
--   region  = a rectangle of a page, `rect_*` as fractions of its width and height, with
--             `page_index` (0 is the first page; comics, PDF) or a locator (an image in an ebook);
--   page    = a whole page (`page_index`);
--   moment  = `span_s` seconds of an audiobook from `position_s` (of the whole book).
-- `search_text` is the folded quote and note, for searching without regard to case and accents.
CREATE TABLE clippings (
    id           TEXT    PRIMARY KEY CHECK (length(id) BETWEEN 8 AND 64),
    user_id      INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    work_id      INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    item_id      INTEGER REFERENCES items (id) ON DELETE SET NULL,
    library_id   INTEGER NOT NULL,
    kind         TEXT    NOT NULL CHECK (kind IN ('quote', 'region', 'page', 'moment')),
    locator_json TEXT    CHECK (locator_json IS NULL OR json_valid(locator_json)),
    quote        TEXT,
    page_index   INTEGER CHECK (page_index >= 0),
    rect_x       REAL,
    rect_y       REAL,
    rect_w       REAL,
    rect_h       REAL,
    position_s   REAL    CHECK (position_s >= 0),
    span_s       REAL    CHECK (span_s > 0),
    note         TEXT    CHECK (note IS NULL OR length(note) <= 20000),
    -- Not a foreign key: a clipping is a copy and does not care what happens to the highlight.
    source_highlight_id TEXT,
    search_text  TEXT    NOT NULL DEFAULT '',
    created_at   INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at   INTEGER NOT NULL DEFAULT (unixepoch()),
    deleted_at   INTEGER,
    CHECK (kind <> 'quote' OR (quote IS NOT NULL AND locator_json IS NOT NULL)),
    CHECK (kind <> 'region' OR (rect_x IS NOT NULL AND rect_y IS NOT NULL
                                AND rect_w IS NOT NULL AND rect_h IS NOT NULL
                                AND (page_index IS NOT NULL OR locator_json IS NOT NULL))),
    CHECK (kind <> 'page' OR page_index IS NOT NULL),
    CHECK (kind <> 'moment' OR (position_s IS NOT NULL AND span_s IS NOT NULL))
) WITHOUT ROWID;
CREATE INDEX clippings_user_created ON clippings (user_id, created_at);
CREATE INDEX clippings_user_work ON clippings (user_id, work_id);
CREATE INDEX clippings_user_updated ON clippings (user_id, updated_at);
CREATE INDEX clippings_item ON clippings (item_id);
CREATE INDEX clippings_work ON clippings (work_id);

-- An item that moves to another work (a split, a merge) takes its clippings with it, as its
-- progress and annotations do.
CREATE TRIGGER clippings_follow_item
AFTER UPDATE OF work_id ON items
WHEN NEW.work_id IS NOT OLD.work_id
BEGIN
    UPDATE clippings SET work_id = NEW.work_id, updated_at = unixepoch() WHERE item_id = NEW.id;
END;

-- Before the foreign key would do it silently: offline clients have to hear that the place is
-- gone, so `updated_at` moves (the changes feed filters on it).
CREATE TRIGGER clippings_lose_item
BEFORE DELETE ON items
BEGIN
    UPDATE clippings SET item_id = NULL, library_id = OLD.library_id, updated_at = unixepoch()
    WHERE item_id = OLD.id;
END;

-- ---------------------------------------------------------------------------------------------
-- Gone works: the purge never deletes a book somebody keeps something on
-- ---------------------------------------------------------------------------------------------

-- `gone_at` is set by the purge (`db::items::purge_missing`) on a work whose last file it removed
-- and that has a read, a review or a clipping. Such a work is in no catalogue; only the people
-- who keep something on it see it, from their Journal (`db::access`). `gone_work_libraries` are
-- the libraries its files were in, so that a library restriction still applies.
ALTER TABLE works ADD COLUMN gone_at INTEGER;

CREATE TABLE gone_work_libraries (
    work_id    INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    library_id INTEGER NOT NULL,
    PRIMARY KEY (work_id, library_id)
) WITHOUT ROWID;

-- A file for a gone work (found again by its ISBN, or merged into it): an ordinary work again.
CREATE TRIGGER gone_work_returns_on_insert
AFTER INSERT ON items
BEGIN
    UPDATE works SET gone_at = NULL, updated_at = unixepoch()
    WHERE id = NEW.work_id AND gone_at IS NOT NULL;
    DELETE FROM gone_work_libraries WHERE work_id = NEW.work_id;
END;
CREATE TRIGGER gone_work_returns_on_move
AFTER UPDATE OF work_id ON items
WHEN NEW.work_id IS NOT OLD.work_id
BEGIN
    UPDATE works SET gone_at = NULL, updated_at = unixepoch()
    WHERE id = NEW.work_id AND gone_at IS NOT NULL;
    DELETE FROM gone_work_libraries WHERE work_id = NEW.work_id;
END;

-- ---------------------------------------------------------------------------------------------
-- Reading goal: how many books a user wants to finish in a year
-- ---------------------------------------------------------------------------------------------

CREATE TABLE reading_goals (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    year       INTEGER NOT NULL CHECK (year BETWEEN 1000 AND 9999),
    books      INTEGER NOT NULL CHECK (books BETWEEN 1 AND 10000),
    updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (user_id, year)
) WITHOUT ROWID;
