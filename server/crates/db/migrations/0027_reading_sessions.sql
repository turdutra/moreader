-- Time spent reading (ADR 0039 slice 3), appended by the readers in chunks, like listening_sessions
-- (migration 0003). `words` is how many words the pages of the chunk had, NULL where the text is not
-- known (comics, some PDFs). `client_id` makes a retried upload harmless.
CREATE TABLE reading_sessions (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    item_id    INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    started_at INTEGER NOT NULL,
    seconds    INTEGER NOT NULL CHECK (seconds >= 1 AND seconds <= 3600),
    words      INTEGER CHECK (words >= 0 AND words <= 100000),
    device_id  INTEGER REFERENCES devices (id) ON DELETE SET NULL,
    client_id  TEXT
);
CREATE INDEX reading_user_started ON reading_sessions (user_id, started_at);
CREATE INDEX reading_item ON reading_sessions (item_id);
CREATE UNIQUE INDEX reading_client_id ON reading_sessions (user_id, client_id)
    WHERE client_id IS NOT NULL;
