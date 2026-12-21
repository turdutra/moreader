-- ADR 0023, "Gone books": a gone work can be joined again by title and author. The linking rules
-- need to know what its files were (comics are never linked, and the volume and ISBN rules apply
-- within one format), so the purge remembers their kinds, as it does their libraries. A work that
-- was gone before this migration has none recorded and is not joined by title.
--
-- Only read for works with `gone_at` set; the purge rewrites a work's rows when it marks it.
CREATE TABLE gone_work_kinds (
    work_id INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    kind    TEXT    NOT NULL,
    PRIMARY KEY (work_id, kind)
) WITHOUT ROWID;

-- Deleting a library now forgets what gone works and orphaned clippings remember of it, because
-- its id can be given out again (`db::libraries::delete`). The same for any deleted before this.
DELETE FROM gone_work_libraries WHERE library_id NOT IN (SELECT id FROM libraries);
UPDATE clippings SET library_id = 0
WHERE item_id IS NULL AND library_id NOT IN (SELECT id FROM libraries);
