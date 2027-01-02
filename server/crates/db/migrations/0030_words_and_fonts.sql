-- The words a reader looked up (ADR 0039 slice 7): private, like reviews. `word_key` and `lang_key`
-- are the word and language as they are compared (`domain::words`), `search` is the word, sentence
-- and title folded, for the search box. A word outlives its book: `work_title` stays.
CREATE TABLE user_words (
    user_id      INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    id           TEXT    NOT NULL,
    word         TEXT    NOT NULL,
    language     TEXT    NOT NULL,
    word_key     TEXT    NOT NULL,
    lang_key     TEXT    NOT NULL,
    sentence     TEXT,
    known        INTEGER NOT NULL DEFAULT 0 CHECK (known IN (0, 1)),
    count        INTEGER NOT NULL DEFAULT 1,
    work_id      INTEGER REFERENCES works (id) ON DELETE SET NULL,
    item_id      INTEGER REFERENCES items (id) ON DELETE SET NULL,
    work_title   TEXT,
    locator_json TEXT,
    search       TEXT    NOT NULL,
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL,
    looked_at    INTEGER NOT NULL,
    PRIMARY KEY (user_id, id),
    UNIQUE (user_id, lang_key, word_key)
);
CREATE INDEX user_words_recent ON user_words (user_id, looked_at DESC, id);
CREATE INDEX user_words_item ON user_words (item_id);
CREATE INDEX user_words_work ON user_words (work_id);

-- Fonts a user uploaded for the reader. The file is `<config>/fonts/<user_id>/<id>.<format>`.
-- AUTOINCREMENT: an id is never used again, because clients cache a font by its address for a year.
CREATE TABLE user_fonts (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name       TEXT    NOT NULL,
    format     TEXT    NOT NULL CHECK (format IN ('ttf', 'otf', 'woff2')),
    size       INTEGER NOT NULL,
    sha256     TEXT    NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX user_fonts_user ON user_fonts (user_id);

-- "Keep the words I look up" (the account's setting).
ALTER TABLE user_settings ADD COLUMN keep_words INTEGER NOT NULL DEFAULT 1 CHECK (keep_words IN (0, 1));
