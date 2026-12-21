-- Incremental scans (ADR 0016) and files the scanner must not read (ADR 0017).

-- What the file system said when a file was last read. A file whose size, modification time and
-- inode are as stored is not opened again. NULL (every row before this migration, and any row the
-- scanner has not finished with) means "read it". `inode` is the unsigned number reinterpreted as
-- signed: it is only ever compared for equality.
ALTER TABLE item_files ADD COLUMN mtime_ns INTEGER;
ALTER TABLE item_files ADD COLUMN inode INTEGER;

-- Files (or folders of images) that killed the process or hung a parser. Scans skip them until an
-- admin asks for another try.
CREATE TABLE scan_quarantine (
    id         INTEGER PRIMARY KEY,
    library_id INTEGER NOT NULL REFERENCES libraries (id) ON DELETE CASCADE,
    -- Relative to the library root, as the bytes of the file system (names need not be UTF-8,
    -- and a converted name would not match the file again).
    path       BLOB    NOT NULL,
    reason     TEXT    NOT NULL CHECK (reason IN ('crashed', 'timed_out')),
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE (library_id, path)
);
