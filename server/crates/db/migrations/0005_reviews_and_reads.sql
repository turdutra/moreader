-- Ratings, reviews and reads (phase 4, ADR 0006: they belong to the work, so the ebook and the
-- audiobook of one book share them). Timestamps are unix seconds, like everywhere else.
--
-- Both tables keep deleted rows as tombstones (`deleted_at`): a client that was offline learns
-- about a deletion from the changes feed (`GET /api/v1/me/changes`, PLAN.md "Sync"). Every write
-- sets `updated_at`, which is what the feed filters on. Reads of a tombstone never reach users:
-- every query other than the feed has `deleted_at IS NULL`.
--
-- Both cascade when a work is really deleted (`works` rows can only go once their items are gone,
-- items.work_id is RESTRICT) and when the user is deleted. A merge of two works must move them
-- with `db::reviews::move_reviews_and_reads` before deleting the old work.

-- One review per user and work: a star rating, text, or both.
--   * rating_half_stars: 1..10 (0.5 to 5 stars), NULL when the review is only text.
--   * private: 0 = the review (and rating) is shown to the other users of this server under the
--     work; 1 = only its author sees it (private notes). New reviews are NOT private: this is a
--     household server and sharing ratings is the point; the toggle is one click.
--   * A live row has a rating or some text; a tombstone has neither.
CREATE TABLE reviews (
    user_id           INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    work_id           INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    rating_half_stars INTEGER CHECK (rating_half_stars BETWEEN 1 AND 10),
    body              TEXT    NOT NULL DEFAULT '' CHECK (length(body) <= 20000),
    private           INTEGER NOT NULL DEFAULT 0 CHECK (private IN (0, 1)),
    created_at        INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at        INTEGER NOT NULL DEFAULT (unixepoch()),
    deleted_at        INTEGER,
    PRIMARY KEY (user_id, work_id),
    CHECK (deleted_at IS NOT NULL OR rating_half_stars IS NOT NULL OR body <> '')
) WITHOUT ROWID;
CREATE INDEX reviews_user_updated ON reviews (user_id, updated_at);
CREATE INDEX reviews_work_public ON reviews (work_id, updated_at)
    WHERE private = 0 AND deleted_at IS NULL;

-- One time a user read (or wants to read, or dropped) a work. A re-read is another row.
--   status: want       = on the "want to read" list (a status, not a table, so it syncs and is
--                        tombstoned like every read, and "start reading" is one PATCH that keeps
--                        the row);
--           reading    = in progress;
--           finished   = finished_on says when (always set);
--           abandoned  = dropped; finished_on is the day it was dropped, if known.
--   started_on / finished_on: calendar dates `YYYY-MM-DD` (the reader's own day, no time zone),
--     finished_on >= started_on when both are set. `want` has neither; `reading` has no end.
--   format_hint: what was read or listened to; NULL = not said (stats then infer it from the
--     formats the work has).
-- At most one open (want or reading) read per user and work: finish or drop it before starting
-- the book again.
CREATE TABLE reads (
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
    CHECK (finished_on IS NULL OR started_on IS NULL OR finished_on >= started_on),
    CHECK (status <> 'finished' OR finished_on IS NOT NULL),
    CHECK (status NOT IN ('want', 'reading') OR finished_on IS NULL),
    CHECK (status <> 'want' OR started_on IS NULL)
);
CREATE INDEX reads_user_work ON reads (user_id, work_id);
CREATE INDEX reads_user_updated ON reads (user_id, updated_at);
CREATE INDEX reads_user_finished ON reads (user_id, finished_on) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX reads_one_open ON reads (user_id, work_id)
    WHERE status IN ('want', 'reading') AND deleted_at IS NULL;
