-- ADR 0022: identify for everyone. Additive.
--
--   * `users.can_identify`: may this user search the metadata providers and apply a result to a
--     book they can see? On for everyone, including the users that exist; an admin can turn it
--     off. Admins may whatever it says.
--   * `works.last_identified_by` / `last_identified_at`: who last applied a candidate, and when
--     (unix seconds). The library is shared, so an identification changes the book for everyone.
--     The name goes when the account is deleted, the time stays.
ALTER TABLE users ADD COLUMN can_identify INTEGER NOT NULL DEFAULT 1 CHECK (can_identify IN (0, 1));
ALTER TABLE works ADD COLUMN last_identified_by INTEGER REFERENCES users (id) ON DELETE SET NULL;
ALTER TABLE works ADD COLUMN last_identified_at INTEGER;
