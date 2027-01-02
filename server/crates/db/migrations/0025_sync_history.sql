-- ADR 0038: telling a phone that the database was restored from an older copy.
--
-- A phone syncs from the time the server gave it last. The database keeps which times it gave: a phone
-- that comes with another one had it from a history that this database, restored since, does not have.

-- No time later than this was given to anybody. It is moved ahead before an answer needs it, so that
-- a server in use writes it once a minute.
CREATE TABLE sync_history (
    id           INTEGER PRIMARY KEY CHECK (id = 1),
    synced_until INTEGER NOT NULL
) STRICT;
-- What was given before this migration is taken as known.
INSERT INTO sync_history (id, synced_until) VALUES (1, unixepoch());

-- The times between two runs of the server, both ends left out: nothing was given then. One row for a
-- start that came more than a minute after the last sync; kept, because a phone may come back months later.
CREATE TABLE sync_gaps (
    after_time  INTEGER PRIMARY KEY,
    before_time INTEGER NOT NULL CHECK (before_time > after_time),
    -- The highest ids of that moment: a higher one was given to another book in a history that was lost.
    known_item  INTEGER NOT NULL,
    known_work  INTEGER NOT NULL
) STRICT;
