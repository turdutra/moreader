-- Chapters from Audnexus by ASIN (ADR 0039, slice 5). They are kept beside those of the files
-- (`source`), so that taking a match back loses nothing and a rescan cannot delete them.
CREATE TABLE chapters_new (
    id       INTEGER PRIMARY KEY,
    item_id  INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    title    TEXT    NOT NULL,
    start_s  REAL,
    href     TEXT,
    source   TEXT    NOT NULL DEFAULT 'file' CHECK (source IN ('file', 'audnexus')),
    UNIQUE (item_id, source, position),
    CHECK (start_s IS NOT NULL OR href IS NOT NULL)
);
INSERT INTO chapters_new (id, item_id, position, title, start_s, href)
    SELECT id, item_id, position, title, start_s, href FROM chapters;
DROP TABLE chapters;
ALTER TABLE chapters_new RENAME TO chapters;

-- What was asked about an audio item: once for each ASIN and length of the item.
-- `next_attempt_at` is set while a failed request waits; else the item is settled.
CREATE TABLE chapter_lookups (
    item_id         INTEGER PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
    asin            TEXT    NOT NULL,
    duration_s      REAL    NOT NULL,
    attempts        INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER
);

-- The match changes or is taken back: what was fetched for the old one goes, in the same
-- transaction, whatever code made the change.
CREATE TRIGGER chapters_follow_asin AFTER UPDATE OF asin ON works
WHEN upper(ifnull(OLD.asin, '')) <> upper(ifnull(NEW.asin, ''))
BEGIN
    DELETE FROM chapters WHERE source = 'audnexus'
        AND item_id IN (SELECT id FROM items WHERE work_id = NEW.id);
    DELETE FROM chapter_lookups WHERE item_id IN (SELECT id FROM items WHERE work_id = NEW.id);
END;

-- An item that moves to another book (merged, split) with another ASIN.
CREATE TRIGGER chapters_follow_item AFTER UPDATE OF work_id ON items
WHEN OLD.work_id <> NEW.work_id
    AND upper(ifnull((SELECT asin FROM works WHERE id = NEW.work_id), ''))
        <> upper(ifnull((SELECT asin FROM chapter_lookups WHERE item_id = NEW.id), ''))
BEGIN
    DELETE FROM chapters WHERE source = 'audnexus' AND item_id = NEW.id;
    DELETE FROM chapter_lookups WHERE item_id = NEW.id;
END;

CREATE TRIGGER chapters_follow_no_match_insert AFTER INSERT ON work_match
WHEN NEW.state = 'no_match'
BEGIN
    DELETE FROM chapters WHERE source = 'audnexus'
        AND item_id IN (SELECT id FROM items WHERE work_id = NEW.work_id);
    DELETE FROM chapter_lookups WHERE item_id IN (SELECT id FROM items WHERE work_id = NEW.work_id);
END;

CREATE TRIGGER chapters_follow_no_match_update AFTER UPDATE OF state ON work_match
WHEN NEW.state = 'no_match'
BEGIN
    DELETE FROM chapters WHERE source = 'audnexus'
        AND item_id IN (SELECT id FROM items WHERE work_id = NEW.work_id);
    DELETE FROM chapter_lookups WHERE item_id IN (SELECT id FROM items WHERE work_id = NEW.work_id);
END;
