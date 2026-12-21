-- Linking the formats of a book by title and author (ADR 0006, amendment "linking by title").
--
--   * `works.title_key`: the title folded for comparison (domain::link::title_key). NULL means
--     "not computed yet" (SQL cannot compute it): the db crate fills it in when it opens the
--     database.
--   * `unlinked_works`: two works a person split apart. They are never merged automatically.
--   * `unlinked_files`: a file (by content) that must not join a work automatically when it is
--     found as a new item again. It outlives the purge of the item it was split off as.
--   * `pending_tasks`: one-off work the server does at its next start, deleted when done.
ALTER TABLE works ADD COLUMN title_key TEXT;
CREATE INDEX works_title_key ON works (title_key);

CREATE TABLE unlinked_works (
    work_id  INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    other_id INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    PRIMARY KEY (work_id, other_id),
    CHECK (work_id < other_id)
) WITHOUT ROWID;
CREATE INDEX unlinked_works_other ON unlinked_works (other_id);

CREATE TABLE unlinked_files (
    fingerprint TEXT    NOT NULL,
    work_id     INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    PRIMARY KEY (fingerprint, work_id)
) WITHOUT ROWID;
CREATE INDEX unlinked_files_work ON unlinked_files (work_id);

CREATE TABLE pending_tasks (
    name TEXT PRIMARY KEY
) WITHOUT ROWID;
INSERT INTO pending_tasks (name) VALUES ('link_works');
