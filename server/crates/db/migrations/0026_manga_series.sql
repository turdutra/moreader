-- ADR 0039 (manga and series on the server).

-- A file can hold a range (`v01-03`): the work sorts by the first and keeps the last.
ALTER TABLE works ADD COLUMN volume_end REAL;
ALTER TABLE works ADD COLUMN chapter_end REAL;
-- `ComicInfo.xml` `Count`: how many numbers the series has.
ALTER TABLE works ADD COLUMN series_count INTEGER;

-- The reading direction a match filled, so that another one takes back exactly that.
ALTER TABLE comic_fill ADD COLUMN reading_direction TEXT;

-- `works.reading_direction` held the value of the file or of a person, and now also that of a match.
-- A person's choice is locked from now on. A file only ever said `rtl`, so `ltr` and `webtoon` were
-- chosen by somebody; an `rtl` is settled when the file is read again (below).
UPDATE works SET locked_fields = json_insert(locked_fields, '$[#]', 'reading_direction')
WHERE reading_direction IN ('ltr', 'webtoon')
  AND NOT EXISTS (SELECT 1 FROM json_each(works.locked_fields) WHERE value = 'reading_direction');

-- Fill the stored matches once more, from the stored answers: nobody is asked again.
UPDATE comic_fill SET revision = -1;

-- The names of comics are understood better now. Their files are read again at the next scan (ADR
-- 0016 reads a file without a stored time), and what they say about numbers goes into the work. A
-- row goes away when that is done.
CREATE TABLE comic_reread (
    item_id INTEGER PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE
);
INSERT INTO comic_reread (item_id) SELECT id FROM items WHERE kind = 'comic';
UPDATE item_files SET mtime_ns = NULL
WHERE item_id IN (SELECT item_id FROM comic_reread);
