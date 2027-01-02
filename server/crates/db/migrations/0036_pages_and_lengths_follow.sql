-- What was hidden in a series (ADR 0039 slice 13) stays hidden when its books get another one: a
-- corrected name is a new series, and the pages would all come back.
CREATE TRIGGER hidden_pages_follow_series
AFTER UPDATE OF series_id ON works
WHEN OLD.series_id IS NOT NULL AND NEW.series_id IS NOT OLD.series_id
     AND EXISTS (SELECT 1 FROM hidden_pages WHERE series_id = OLD.series_id)
BEGIN
    INSERT OR IGNORE INTO hidden_pages
        (series_id, work_id, crc32, size, sample_item_id, sample_index, hidden_by, hidden_at)
    SELECT NEW.series_id, CASE WHEN NEW.series_id IS NULL THEN NEW.id END, h.crc32, h.size,
           h.sample_item_id, h.sample_index, h.hidden_by, h.hidden_at
    FROM hidden_pages h WHERE h.series_id = OLD.series_id;
    -- Other books of that series may have such a page too: phones ask for their page lists again.
    UPDATE hidden_pages_revision SET revision = MAX(revision + 1, unixepoch()) WHERE id = 1;
END;

-- The length of an audiobook whose files were replaced, added or taken away stayed that of the first
-- ones. A scan puts it right from now on, for the books it reads; this is for the others.
UPDATE items SET updated_at = unixepoch(), duration_s =
    (SELECT SUM(f.duration_s) FROM item_files f
     WHERE f.item_id = items.id AND f.missing_since IS NULL)
WHERE kind = 'audio' AND missing_since IS NULL AND trashed_at IS NULL
  AND (SELECT COUNT(*) = COUNT(f.duration_s) AND COUNT(*) > 0
              AND abs(SUM(f.duration_s) - ifnull(items.duration_s, 0)) > 1
       FROM item_files f WHERE f.item_id = items.id AND f.missing_since IS NULL);
