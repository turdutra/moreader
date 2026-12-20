-- Reading and listening progress (PLAN.md F4/F9) and listening sessions (stats, phase 4).
-- Progress belongs to the item, not the work (ADR 0006): positions differ per format.

-- One row per user and item. `locator_json` is a Readium Locator for EPUB/PDF
-- ({href, type, locations{progression, totalProgression, position, ...}, text}) and
-- {file_id, position_s, total_s} for audio. `percent` is 0..100 over the whole book.
-- `updated_at` is the client's time of the position (unix seconds): the newer position wins,
-- so an offline device can sync later. `changed_at` is when the server stored the row: it is
-- what `GET /api/v1/progress?since=` filters on, so a late upload is still seen by other devices.
CREATE TABLE progress (
    user_id      INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    item_id      INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    locator_json TEXT    NOT NULL CHECK (json_valid(locator_json)),
    percent      REAL    NOT NULL CHECK (percent >= 0 AND percent <= 100),
    position_s   REAL    CHECK (position_s IS NULL OR position_s >= 0),
    updated_at   INTEGER NOT NULL,
    changed_at   INTEGER NOT NULL,
    device_id    INTEGER REFERENCES devices (id) ON DELETE SET NULL,
    PRIMARY KEY (user_id, item_id)
);
CREATE INDEX progress_user_changed ON progress (user_id, changed_at);
CREATE INDEX progress_user_updated ON progress (user_id, updated_at DESC);

-- Chunks of time spent listening, appended by the player (every ~15 s of playback or on pause).
-- `client_id` makes a retried upload harmless: the same client_id of a user is stored once.
CREATE TABLE listening_sessions (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    item_id    INTEGER NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    started_at INTEGER NOT NULL,
    seconds    INTEGER NOT NULL CHECK (seconds >= 1 AND seconds <= 3600),
    device_id  INTEGER REFERENCES devices (id) ON DELETE SET NULL,
    client_id  TEXT
);
CREATE INDEX listening_user_started ON listening_sessions (user_id, started_at);
CREATE INDEX listening_item ON listening_sessions (item_id);
CREATE UNIQUE INDEX listening_client_id ON listening_sessions (user_id, client_id)
    WHERE client_id IS NOT NULL;
