-- no-transaction
-- Schema changes from the review of 0001 (0001 is merged and must not be edited):
--   * `libraries`: item paths are stored relative to a library root, so a moved mount point
--     changes one row. Existing absolute paths go into one library with root '/' (see below).
--   * `item_files.path` is unique only among files that are not missing, per library, so a new
--     file can take the path of a missing one.
--   * `items.work_id` is ON DELETE RESTRICT: deleting a work never silently deletes items (user
--     progress and annotations hang off items later).
--   * `authors.name` is no longer unique (two people can share a name); `authors.name_key` and
--     `series.name_key` hold the normalised name (domain::normalize_name, computed in Rust).
--   * `items` and `item_files` get `updated_at` (sync, PLAN.md "Sync").
--
-- SQLite cannot change a FOREIGN KEY or drop a UNIQUE constraint in place, so the affected tables
-- are rebuilt: https://www.sqlite.org/lang_altertable.html ("Making Other Kinds Of Table Schema
-- Changes"). The first line above makes sqlx run this file outside its own transaction, because
-- `PRAGMA foreign_keys` cannot change inside one, and with foreign keys on, DROP TABLE of a parent
-- table would cascade-delete its children. So the file turns foreign keys off, does everything in
-- its own transaction, and turns them back on (the migrator's connection is the one it changes).
PRAGMA foreign_keys = OFF;

BEGIN;

-- A library folder (a mount point). `kind_hint` is only a hint for the scanner (ADR 0004).
CREATE TABLE libraries (
    id         INTEGER PRIMARY KEY,
    name       TEXT    NOT NULL,
    root       TEXT    NOT NULL UNIQUE,
    kind_hint  TEXT    CHECK (kind_hint IN ('ebooks', 'audiobooks', 'mixed')),
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);

-- Data stored by 0001 has absolute paths. They become relative to a library with root '/':
-- one leading '/' is removed and anything else is kept as it is. (No scanner has written data
-- yet; when one does, `libraries::set_root` re-points the library without touching the paths.)
INSERT INTO libraries (id, name, root)
SELECT 1, 'Imported', '/' WHERE EXISTS (SELECT 1 FROM items);

-- authors: drop UNIQUE NOCASE, add name_key. Existing rows get '' ("not computed yet"); the db
-- crate fills it in with domain::normalize_name when it opens the database.
CREATE TABLE authors_new (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL,
    name_key TEXT NOT NULL
);
INSERT INTO authors_new (id, name, name_key) SELECT id, name, '' FROM authors;
DROP TABLE authors;
ALTER TABLE authors_new RENAME TO authors;
CREATE INDEX authors_name_key ON authors (name_key);

-- series: same.
CREATE TABLE series_new (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL,
    name_key TEXT NOT NULL
);
INSERT INTO series_new (id, name, name_key) SELECT id, name, '' FROM series;
DROP TABLE series;
ALTER TABLE series_new RENAME TO series;
CREATE INDEX series_name_key ON series (name_key);

-- items: library_id, relative root_path, ON DELETE RESTRICT on work_id, updated_at.
-- UNIQUE (id, library_id) lets item_files point at both columns, so a file cannot name another
-- library than its item.
CREATE TABLE items_new (
    id            INTEGER PRIMARY KEY,
    library_id    INTEGER NOT NULL REFERENCES libraries (id) ON DELETE RESTRICT,
    work_id       INTEGER NOT NULL REFERENCES works (id) ON DELETE RESTRICT,
    kind          TEXT    NOT NULL CHECK (kind IN ('epub', 'pdf', 'audio')),
    root_path     TEXT    NOT NULL CHECK (substr(root_path, 1, 1) <> '/'),
    duration_s    REAL,
    pages         INTEGER,
    added_at      INTEGER NOT NULL DEFAULT (unixepoch()),
    missing_since INTEGER,
    updated_at    INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE (id, library_id)
);
INSERT INTO items_new (id, library_id, work_id, kind, root_path, duration_s, pages, added_at,
                       missing_since)
SELECT id, 1, work_id, kind,
       CASE WHEN substr(root_path, 1, 1) = '/' THEN substr(root_path, 2) ELSE root_path END,
       duration_s, pages, added_at, missing_since
FROM items;
DROP TABLE items;
ALTER TABLE items_new RENAME TO items;
CREATE INDEX items_work_id ON items (work_id);
CREATE INDEX items_root_path ON items (library_id, root_path);

-- item_files: library_id, relative path, uniqueness only among files that are not missing.
CREATE TABLE item_files_new (
    id            INTEGER PRIMARY KEY,
    item_id       INTEGER NOT NULL,
    library_id    INTEGER NOT NULL,
    path          TEXT    NOT NULL CHECK (substr(path, 1, 1) <> '/'),
    fingerprint   TEXT    NOT NULL,
    size          INTEGER NOT NULL,
    track_no      INTEGER,
    duration_s    REAL,
    missing_since INTEGER,
    updated_at    INTEGER NOT NULL DEFAULT (unixepoch()),
    FOREIGN KEY (item_id, library_id) REFERENCES items (id, library_id) ON DELETE CASCADE
);
INSERT INTO item_files_new (id, item_id, library_id, path, fingerprint, size, track_no,
                            duration_s, missing_since)
SELECT id, item_id, 1,
       CASE WHEN substr(path, 1, 1) = '/' THEN substr(path, 2) ELSE path END,
       fingerprint, size, track_no, duration_s, missing_since
FROM item_files;
DROP TABLE item_files;
ALTER TABLE item_files_new RENAME TO item_files;
CREATE UNIQUE INDEX item_files_live_path ON item_files (library_id, path)
    WHERE missing_since IS NULL;
CREATE INDEX item_files_item_id ON item_files (item_id);
CREATE INDEX item_files_fingerprint ON item_files (fingerprint);

COMMIT;

PRAGMA foreign_keys = ON;
