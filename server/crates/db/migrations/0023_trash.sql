-- ADR 0030: deleting books. A deleted file moves to `.moreader-trash` in its library's folder and
-- stays there for 30 days.

-- Whether the server may move and delete files in this library's folder. Off until an admin says so.
ALTER TABLE libraries ADD COLUMN allow_delete INTEGER NOT NULL DEFAULT 0
    CHECK (allow_delete IN (0, 1));

-- Set while the item is in the trash. Its `missing_since` is set too: the files are not where they
-- were. `db::access` keeps such items out of every catalogue.
ALTER TABLE items ADD COLUMN trashed_at INTEGER;
CREATE INDEX items_trashed ON items (work_id) WHERE trashed_at IS NOT NULL;

-- When the formats of a book are deleted for good one by one, `gone_work_libraries` (migration
-- 0016) already gets a row per format while the others are still in the trash. One that comes back
-- makes it an ordinary book again.
CREATE TRIGGER gone_work_returns_on_restore
AFTER UPDATE OF trashed_at ON items
WHEN OLD.trashed_at IS NOT NULL AND NEW.trashed_at IS NULL
BEGIN
    DELETE FROM gone_work_libraries WHERE work_id = NEW.work_id;
END;

-- One deleted item. `item_id` is null when the item has been deleted since (its file was found
-- again somewhere, and went missing later).
CREATE TABLE trash_entries (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    library_id INTEGER NOT NULL REFERENCES libraries (id) ON DELETE RESTRICT,
    item_id    INTEGER REFERENCES items (id) ON DELETE SET NULL,
    -- As they were when it was deleted, for the list.
    title      TEXT    NOT NULL,
    kind       TEXT    NOT NULL,
    -- `items.root_path`: a scan that finds only some of the files changes it.
    root_path  TEXT    NOT NULL,
    -- The folder under `.moreader-trash` that holds the files, each under its old path.
    dir        TEXT    NOT NULL CHECK (dir <> '' AND instr(dir, '/') = 0 AND substr(dir, 1, 1) <> '.'),
    trashed_at INTEGER NOT NULL,
    trashed_by INTEGER REFERENCES users (id) ON DELETE SET NULL,
    UNIQUE (library_id, dir)
);
CREATE INDEX trash_entries_item ON trash_entries (item_id);
CREATE INDEX trash_entries_user ON trash_entries (trashed_by);

CREATE TABLE trash_files (
    entry_id INTEGER NOT NULL REFERENCES trash_entries (id) ON DELETE CASCADE,
    -- Relative to the library folder, as in `item_files`: where it was and goes back to.
    path     TEXT    NOT NULL CHECK (path <> '' AND substr(path, 1, 1) <> '/'),
    size     INTEGER NOT NULL,
    file_id  INTEGER REFERENCES item_files (id) ON DELETE SET NULL,
    PRIMARY KEY (entry_id, path)
) WITHOUT ROWID;
CREATE INDEX trash_files_file ON trash_files (file_id);

-- Items that are gone for good, deleted or missing for 30 days: a phone that has a copy asks whether
-- the book was deleted or its user may not see it any more, which are the same 404. Also why an
-- id is never given to another item: a phone would take that one for its copy.
CREATE TABLE deleted_items (
    item_id    INTEGER PRIMARY KEY,
    -- Who may be told: as for the item. 0 once the library is deleted (then only who may use all).
    library_id INTEGER NOT NULL,
    age_rating TEXT,
    deleted_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TRIGGER items_leave_a_trace
BEFORE DELETE ON items
BEGIN
    INSERT OR REPLACE INTO deleted_items (item_id, library_id, age_rating)
    SELECT OLD.id, OLD.library_id, w.age_rating FROM works w WHERE w.id = OLD.work_id;
END;
CREATE TRIGGER deleted_items_lose_library
AFTER DELETE ON libraries
BEGIN
    UPDATE deleted_items SET library_id = 0 WHERE library_id = OLD.id;
END;
