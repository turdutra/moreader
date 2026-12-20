-- no-transaction
-- ADR 0012: comics, manga and more ebook formats.
--
--   * `items.kind` accepts `comic`, `mobi` and `fb2` (a CHECK cannot be widened in place, so
--     `items` is rebuilt, exactly like 0002 did: foreign keys off, own transaction, copy, drop,
--     rename, recreate the indexes). Rows that reference `items` (item_files, chapters, progress,
--     listening sessions) keep pointing at the same ids.
--   * `libraries.kind_hint` accepts `comics`: `libraries` is rebuilt the same way.
--   * `works` gain what comics need. All nullable or defaulted, so nothing existing changes:
--       volume_number / chapter_number  REAL: a file can be a whole volume (`v03`), a chapter
--                                       (`c044.5`) or both; both NULL for a one-shot or special.
--       reading_direction               'ltr' | 'rtl' | 'webtoon'; NULL means ltr.
--       age_rating                      free text from ComicInfo (`Teen`, `Mature 17+`).
--       genres / tags                   JSON arrays of strings (like `locked_fields`). Arrays, not
--                                       tables: they are only shown, never joined or counted, and
--                                       a table per list would add two joins to every work load.
--
-- See 0002 for why the file is not run in a transaction by sqlx: `PRAGMA foreign_keys` cannot
-- change inside one, and with foreign keys on, DROP TABLE of a parent would cascade-delete its
-- children. The check at the end (`PRAGMA foreign_key_check`) is done by the tests.
PRAGMA foreign_keys = OFF;

BEGIN;

ALTER TABLE works ADD COLUMN volume_number REAL;
ALTER TABLE works ADD COLUMN chapter_number REAL;
ALTER TABLE works ADD COLUMN reading_direction TEXT
    CHECK (reading_direction IN ('ltr', 'rtl', 'webtoon'));
ALTER TABLE works ADD COLUMN age_rating TEXT;
ALTER TABLE works ADD COLUMN genres TEXT NOT NULL DEFAULT '[]'
    CHECK (json_valid(genres) AND json_type(genres) = 'array');
ALTER TABLE works ADD COLUMN tags TEXT NOT NULL DEFAULT '[]'
    CHECK (json_valid(tags) AND json_type(tags) = 'array');

-- Reading order inside a series: volume, then chapter.
CREATE INDEX works_series_volume ON works (series_id, volume_number, chapter_number);

CREATE TABLE libraries_new (
    id         INTEGER PRIMARY KEY,
    name       TEXT    NOT NULL,
    root       TEXT    NOT NULL UNIQUE,
    kind_hint  TEXT    CHECK (kind_hint IN ('ebooks', 'audiobooks', 'mixed', 'comics')),
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
INSERT INTO libraries_new (id, name, root, kind_hint, created_at)
SELECT id, name, root, kind_hint, created_at FROM libraries;
DROP TABLE libraries;
ALTER TABLE libraries_new RENAME TO libraries;

CREATE TABLE items_new (
    id            INTEGER PRIMARY KEY,
    library_id    INTEGER NOT NULL REFERENCES libraries (id) ON DELETE RESTRICT,
    work_id       INTEGER NOT NULL REFERENCES works (id) ON DELETE RESTRICT,
    kind          TEXT    NOT NULL
        CHECK (kind IN ('epub', 'pdf', 'audio', 'comic', 'mobi', 'fb2')),
    root_path     TEXT    NOT NULL CHECK (substr(root_path, 1, 1) <> '/'),
    duration_s    REAL,
    pages         INTEGER,
    added_at      INTEGER NOT NULL DEFAULT (unixepoch()),
    missing_since INTEGER,
    updated_at    INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE (id, library_id)
);
INSERT INTO items_new (id, library_id, work_id, kind, root_path, duration_s, pages, added_at,
                       missing_since, updated_at)
SELECT id, library_id, work_id, kind, root_path, duration_s, pages, added_at, missing_since,
       updated_at
FROM items;
DROP TABLE items;
ALTER TABLE items_new RENAME TO items;
CREATE INDEX items_work_id ON items (work_id);
CREATE INDEX items_root_path ON items (library_id, root_path);

COMMIT;

PRAGMA foreign_keys = ON;
