-- Settings that follow an account to every device (ADR 0025). NULL means "never chosen": each
-- device then keeps what it does on its own.
CREATE TABLE user_settings (
    user_id            INTEGER PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    ui_language        TEXT CHECK (ui_language IN ('system', 'en', 'pt-BR')),
    appearance         TEXT CHECK (appearance IN ('system', 'light', 'dark')),
    translation_target TEXT,
    -- JSON array of dictionary language codes.
    dictionaries       TEXT NOT NULL DEFAULT '[]',
    setup_done         INTEGER NOT NULL DEFAULT 0 CHECK (setup_done IN (0, 1)),
    updated_at         INTEGER NOT NULL DEFAULT (unixepoch())
);

-- Accounts that already exist are not walked through the first-login setup.
INSERT INTO user_settings (user_id, setup_done) SELECT id, 1 FROM users;
