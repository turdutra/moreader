-- ADR 0014: personal organisation (hidden works, folders, smart folders, bookmarks), admin-set
-- access control (libraries, age rating) and the e-reader addresses for "send to e-reader".
-- All additive: nothing existing changes, no table is rebuilt, so it also runs on a populated 0007
-- database (see tests/migration_0008.rs).
--
-- Every table that a client syncs keeps its deleted rows as tombstones (`deleted_at`) and sets
-- `updated_at` on every write, like `reviews` and `reads` (0005): the changes feed
-- (`GET /api/v1/me/changes`) filters on `updated_at`.

-- ---------------------------------------------------------------------------------------------
-- Access control (an admin sets it; a security boundary, enforced by `db::access`)
-- ---------------------------------------------------------------------------------------------

-- `library_access`: `all` = every library; `some` = only the ones in `user_libraries` (a user with
-- `some` and no rows sees nothing). Admins always see everything, whatever these say.
-- `max_age_rating`: NULL = no limit, else one of the names of `db::access::AGE_RATINGS`
-- (validated in Rust, so the scale can grow without a migration).
-- `allow_unrated`: whether works with no (or an unknown) age rating are visible while a limit is set.
ALTER TABLE users ADD COLUMN library_access TEXT NOT NULL DEFAULT 'all'
    CHECK (library_access IN ('all', 'some'));
ALTER TABLE users ADD COLUMN max_age_rating TEXT;
ALTER TABLE users ADD COLUMN allow_unrated INTEGER NOT NULL DEFAULT 1
    CHECK (allow_unrated IN (0, 1));

CREATE TABLE user_libraries (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    library_id INTEGER NOT NULL REFERENCES libraries (id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, library_id)
) WITHOUT ROWID;
CREATE INDEX user_libraries_library ON user_libraries (library_id);

-- The access fragment asks "does this work have an item in one of these libraries?" for every row
-- of every list.
CREATE INDEX items_work_library ON items (work_id, library_id);

-- ---------------------------------------------------------------------------------------------
-- Hidden works (per user, not a security boundary: the user can unhide)
-- ---------------------------------------------------------------------------------------------

-- ADR 0014 lists (user_id, work_id, created_at); `updated_at` and `deleted_at` are added so that
-- unhiding reaches offline devices (a tombstone), like every other synced row.
CREATE TABLE hidden_works (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    work_id    INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
    deleted_at INTEGER,
    PRIMARY KEY (user_id, work_id)
) WITHOUT ROWID;
CREATE INDEX hidden_works_user_updated ON hidden_works (user_id, updated_at);

-- ---------------------------------------------------------------------------------------------
-- Folders (virtual folders, reading lists, smart folders)
-- ---------------------------------------------------------------------------------------------

--   kind        folder = holds works (`collection_works`); smart = contents are `filter_json`
--               evaluated for whoever looks (the filter language of the works list).
--   ordered     1 = a reading list: `collection_works.position` is the order.
--   visibility  shared = other users can see it, read-only (only the works *they* may access).
--   parent_id   a tree per user. `depth` is 1 for a root and at most 8; the application keeps it
--               right when it moves a folder (it needs a recursive query, which a trigger cannot
--               use). The triggers below refuse a parent of another user and a cycle.
--   position    order among siblings.
CREATE TABLE collections (
    id            INTEGER PRIMARY KEY,
    user_id       INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    parent_id     INTEGER REFERENCES collections (id) ON DELETE CASCADE,
    depth         INTEGER NOT NULL DEFAULT 1 CHECK (depth BETWEEN 1 AND 8),
    name          TEXT    NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 200),
    description   TEXT    CHECK (description IS NULL OR length(description) <= 5000),
    kind          TEXT    NOT NULL DEFAULT 'folder' CHECK (kind IN ('folder', 'smart')),
    ordered       INTEGER NOT NULL DEFAULT 0 CHECK (ordered IN (0, 1)),
    filter_json   TEXT    CHECK (filter_json IS NULL OR json_valid(filter_json)),
    visibility    TEXT    NOT NULL DEFAULT 'private' CHECK (visibility IN ('private', 'shared')),
    cover_work_id INTEGER REFERENCES works (id) ON DELETE SET NULL,
    position      INTEGER NOT NULL DEFAULT 0,
    created_at    INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at    INTEGER NOT NULL DEFAULT (unixepoch()),
    deleted_at    INTEGER,
    CHECK (parent_id IS NULL OR parent_id <> id),
    CHECK ((kind = 'smart') = (filter_json IS NOT NULL)),
    CHECK (kind = 'folder' OR ordered = 0)
);
CREATE INDEX collections_user_parent ON collections (user_id, parent_id, position);
CREATE INDEX collections_user_updated ON collections (user_id, updated_at);
CREATE INDEX collections_shared ON collections (visibility, user_id)
    WHERE visibility = 'shared' AND deleted_at IS NULL;

CREATE TRIGGER collections_parent_owner_insert
BEFORE INSERT ON collections
WHEN NEW.parent_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'the parent folder belongs to another user')
    WHERE (SELECT user_id FROM collections WHERE id = NEW.parent_id) IS NOT NEW.user_id;
END;

-- A folder cannot move under itself or under one of its own descendants: walk up from the new
-- parent (at most 8 levels, `depth` is capped) and refuse when the folder itself is on the way.
CREATE TRIGGER collections_parent_update
BEFORE UPDATE OF parent_id ON collections
WHEN NEW.parent_id IS NOT NULL
BEGIN
    SELECT RAISE(ABORT, 'the parent folder belongs to another user')
    WHERE (SELECT user_id FROM collections WHERE id = NEW.parent_id) IS NOT NEW.user_id;
    SELECT RAISE(ABORT, 'a folder cannot be moved into itself or into one of its subfolders')
    WHERE EXISTS (
        SELECT 1 FROM collections c1
        LEFT JOIN collections c2 ON c2.id = c1.parent_id
        LEFT JOIN collections c3 ON c3.id = c2.parent_id
        LEFT JOIN collections c4 ON c4.id = c3.parent_id
        LEFT JOIN collections c5 ON c5.id = c4.parent_id
        LEFT JOIN collections c6 ON c6.id = c5.parent_id
        LEFT JOIN collections c7 ON c7.id = c6.parent_id
        LEFT JOIN collections c8 ON c8.id = c7.parent_id
        WHERE c1.id = NEW.parent_id
          AND NEW.id IN (c1.id, c2.id, c3.id, c4.id, c5.id, c6.id, c7.id, c8.id)
    );
END;

-- A work in a folder. `position` is the reading order of an ordered folder (kept for the others
-- too, as the order they were added in). Removal is a tombstone (see the top of the file).
CREATE TABLE collection_works (
    collection_id INTEGER NOT NULL REFERENCES collections (id) ON DELETE CASCADE,
    work_id       INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    position      INTEGER NOT NULL DEFAULT 0,
    added_at      INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at    INTEGER NOT NULL DEFAULT (unixepoch()),
    deleted_at    INTEGER,
    PRIMARY KEY (collection_id, work_id)
) WITHOUT ROWID;
CREATE INDEX collection_works_order ON collection_works (collection_id, position, added_at);
CREATE INDEX collection_works_work ON collection_works (work_id);
CREATE INDEX collection_works_updated ON collection_works (updated_at);

-- ---------------------------------------------------------------------------------------------
-- Annotations (PLAN.md F11): comic page bookmarks now, EPUB highlights and notes later
-- ---------------------------------------------------------------------------------------------

-- `id` is a UUID chosen by the client (offline creation). `locator_json` is the locator of the
-- format: {"type":"comic","page":n,"pages":count} for a comic.
CREATE TABLE annotations (
    id           TEXT    PRIMARY KEY CHECK (length(id) BETWEEN 8 AND 64),
    user_id      INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    item_id      INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    kind         TEXT    NOT NULL CHECK (kind IN ('highlight', 'note', 'bookmark')),
    locator_json TEXT    NOT NULL CHECK (json_valid(locator_json)),
    text_before  TEXT,
    text         TEXT,
    text_after   TEXT,
    color        TEXT,
    note         TEXT    CHECK (note IS NULL OR length(note) <= 20000),
    created_at   INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at   INTEGER NOT NULL DEFAULT (unixepoch()),
    deleted_at   INTEGER
) WITHOUT ROWID;
CREATE INDEX annotations_user_item ON annotations (user_id, item_id);
CREATE INDEX annotations_user_updated ON annotations (user_id, updated_at);

-- ---------------------------------------------------------------------------------------------
-- E-reader addresses (send to e-reader)
-- ---------------------------------------------------------------------------------------------

CREATE TABLE user_ereaders (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name       TEXT    NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 100),
    email      TEXT    NOT NULL CHECK (length(email) BETWEEN 3 AND 254),
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE (user_id, email COLLATE NOCASE)
);
CREATE INDEX user_ereaders_user ON user_ereaders (user_id);
