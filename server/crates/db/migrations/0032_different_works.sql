-- ADR 0039, 12: what a person looked at in "Find duplicates" and said is not one book. Each pair
-- once, the smaller id first; it goes with either of the two.
CREATE TABLE different_works (
    work_id  INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    other_id INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    PRIMARY KEY (work_id, other_id),
    CHECK (work_id < other_id)
) WITHOUT ROWID;
CREATE INDEX different_works_other ON different_works (other_id);

-- The same for two items that are the same file, which can both belong to one work.
CREATE TABLE different_items (
    item_id  INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    other_id INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    PRIMARY KEY (item_id, other_id),
    CHECK (item_id < other_id)
) WITHOUT ROWID;
CREATE INDEX different_items_other ON different_items (other_id);
