-- The libraries a user chose not to see (Settings, "Libraries"). A convenience like hidden_works,
-- not access control: `db::access` alone decides what a user may see. Additive.
CREATE TABLE user_hidden_libraries (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    library_id INTEGER NOT NULL REFERENCES libraries (id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, library_id)
) WITHOUT ROWID;
