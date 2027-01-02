-- ADR 0039, slice 6: a reading history from Goodreads or StoryGraph.

-- A book that an import found nowhere in the library: a gone work (`gone_at` set, no items, no
-- `gone_work_libraries`) of one user, who alone may see it (ADR 0014, "Imported books"). It is
-- never the work a file joins; what its user keeps on it moves to the library's book when one
-- arrives that they may see (`db::imports`).
ALTER TABLE works ADD COLUMN imported_by INTEGER REFERENCES users (id) ON DELETE CASCADE;
CREATE INDEX works_imported ON works (imported_by) WHERE imported_by IS NOT NULL;

-- Nothing gives such a work a file; should something do it all the same, it is an ordinary book.
CREATE TRIGGER imported_work_gets_item
AFTER INSERT ON items
BEGIN
    UPDATE works SET imported_by = NULL WHERE id = NEW.work_id AND imported_by IS NOT NULL;
END;
CREATE TRIGGER imported_work_gets_item_by_move
AFTER UPDATE OF work_id ON items
WHEN NEW.work_id IS NOT OLD.work_id
BEGIN
    UPDATE works SET imported_by = NULL WHERE id = NEW.work_id AND imported_by IS NOT NULL;
END;

CREATE TABLE imports (
    -- Never given out again: an old page must not undo a newer import.
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    source     TEXT    NOT NULL CHECK (source IN ('goodreads', 'storygraph')),
    created_at INTEGER NOT NULL,
    undone_at  INTEGER,
    -- What it added.
    books      INTEGER NOT NULL DEFAULT 0,
    reads      INTEGER NOT NULL DEFAULT 0,
    reviews    INTEGER NOT NULL DEFAULT 0,
    shelved    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX imports_user ON imports (user_id, id);

-- The rows an import wrote, as long as nobody changed them: a change takes the mark away, and
-- undoing the import leaves the row alone. Moving it to another work is not a change.
ALTER TABLE reads ADD COLUMN import_id INTEGER REFERENCES imports (id) ON DELETE SET NULL;
ALTER TABLE reviews ADD COLUMN import_id INTEGER REFERENCES imports (id) ON DELETE SET NULL;
CREATE INDEX reads_import ON reads (import_id) WHERE import_id IS NOT NULL;

CREATE TRIGGER reads_changed_after_import
AFTER UPDATE OF status, started_on, finished_on, date_precision, format_hint, deleted_at ON reads
WHEN OLD.import_id IS NOT NULL AND NEW.import_id IS OLD.import_id
     AND (NEW.status IS NOT OLD.status OR NEW.started_on IS NOT OLD.started_on
          OR NEW.finished_on IS NOT OLD.finished_on
          OR NEW.date_precision IS NOT OLD.date_precision
          OR NEW.format_hint IS NOT OLD.format_hint OR NEW.deleted_at IS NOT OLD.deleted_at)
BEGIN
    UPDATE reads SET import_id = NULL WHERE id = NEW.id;
END;
CREATE TRIGGER reviews_changed_after_import
AFTER UPDATE OF rating_half_stars, body, deleted_at ON reviews
WHEN OLD.import_id IS NOT NULL AND NEW.import_id IS OLD.import_id
     AND (NEW.rating_half_stars IS NOT OLD.rating_half_stars OR NEW.body IS NOT OLD.body
          OR NEW.deleted_at IS NOT OLD.deleted_at)
BEGIN
    UPDATE reviews SET import_id = NULL WHERE user_id = NEW.user_id AND work_id = NEW.work_id;
END;

-- The folders an import made, and what it put in folders, with the time it left on them: a later
-- change moves that time.
CREATE TABLE import_folders (
    import_id     INTEGER NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
    collection_id INTEGER NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
    updated_at    INTEGER NOT NULL,
    PRIMARY KEY (import_id, collection_id)
) WITHOUT ROWID;
CREATE TABLE import_shelved (
    import_id     INTEGER NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
    collection_id INTEGER NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
    work_id       INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    updated_at    INTEGER NOT NULL,
    PRIMARY KEY (import_id, collection_id, work_id)
) WITHOUT ROWID;

-- The authors of imported books that no book of the library shares have a key of their user's own
-- (`char(1)`, the id, `:`, the name), so that no scan takes one over.
CREATE TRIGGER imported_authors_go_with_their_user
AFTER DELETE ON users
BEGIN
    DELETE FROM authors
    WHERE name_key GLOB char(1) || OLD.id || ':*'
      AND NOT EXISTS (SELECT 1 FROM work_authors wa WHERE wa.author_id = authors.id);
END;
