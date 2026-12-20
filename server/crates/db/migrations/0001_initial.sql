-- Phase 1 schema (PLAN.md, "Data model"). Timestamps are INTEGER unix seconds.
-- Progress, reviews, reads, annotations, metadata_sources and match_decisions come later.

CREATE TABLE users (
    id            INTEGER PRIMARY KEY,
    username      TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    password_hash TEXT    NOT NULL,
    role          TEXT    NOT NULL CHECK (role IN ('admin', 'user')),
    created_at    INTEGER NOT NULL DEFAULT (unixepoch())
);

-- One row per signed-in device (web browser, phone). Only a hash of the refresh token is stored.
CREATE TABLE devices (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name       TEXT    NOT NULL,
    token_hash TEXT    NOT NULL UNIQUE,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    last_seen  INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX devices_user_id ON devices (user_id);

CREATE TABLE series (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

-- The abstract book (ADR 0006). Files hang off it through `items`.
CREATE TABLE works (
    id           INTEGER PRIMARY KEY,
    title        TEXT    NOT NULL,
    subtitle     TEXT,
    description  TEXT,
    series_id    INTEGER REFERENCES series (id) ON DELETE SET NULL,
    series_index REAL,
    language     TEXT,
    isbn         TEXT,
    asin         TEXT,
    created_at   INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at   INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX works_title ON works (title COLLATE NOCASE, id);
CREATE INDEX works_series ON works (series_id, series_index);
CREATE INDEX works_isbn ON works (isbn) WHERE isbn IS NOT NULL;
CREATE INDEX works_asin ON works (asin) WHERE asin IS NOT NULL;

CREATE TABLE authors (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

-- Authors, narrators and translators of a work. `position` keeps the credit order.
CREATE TABLE work_authors (
    work_id   INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    author_id INTEGER NOT NULL REFERENCES authors (id) ON DELETE RESTRICT,
    role      TEXT    NOT NULL CHECK (role IN ('author', 'narrator', 'translator')),
    position  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (work_id, author_id, role)
);
CREATE INDEX work_authors_author ON work_authors (author_id);

-- A book in one format. `root_path` is the file, or the folder of an audiobook, where it was found.
CREATE TABLE items (
    id            INTEGER PRIMARY KEY,
    work_id       INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    kind          TEXT    NOT NULL CHECK (kind IN ('epub', 'pdf', 'audio')),
    root_path     TEXT    NOT NULL,
    duration_s    REAL,
    pages         INTEGER,
    added_at      INTEGER NOT NULL DEFAULT (unixepoch()),
    missing_since INTEGER
);
CREATE INDEX items_work_id ON items (work_id);
CREATE INDEX items_root_path ON items (root_path);

-- The files of an item. Recognised by fingerprint (size + hash of first/last 64 KB), not by path
-- (ADR 0004), so a moved or renamed file keeps its item.
CREATE TABLE item_files (
    id            INTEGER PRIMARY KEY,
    item_id       INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    path          TEXT    NOT NULL UNIQUE,
    fingerprint   TEXT    NOT NULL,
    size          INTEGER NOT NULL,
    track_no      INTEGER,
    duration_s    REAL,
    missing_since INTEGER
);
CREATE INDEX item_files_item_id ON item_files (item_id);
CREATE INDEX item_files_fingerprint ON item_files (fingerprint);

-- Audiobook chapters (start_s) or EPUB table of contents entries (href).
CREATE TABLE chapters (
    id       INTEGER PRIMARY KEY,
    item_id  INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    title    TEXT    NOT NULL,
    start_s  REAL,
    href     TEXT,
    UNIQUE (item_id, position),
    CHECK (start_s IS NOT NULL OR href IS NOT NULL)
);

CREATE TABLE covers (
    work_id INTEGER PRIMARY KEY REFERENCES works (id) ON DELETE CASCADE,
    path    TEXT    NOT NULL,
    source  TEXT    NOT NULL,
    width   INTEGER,
    height  INTEGER
);
