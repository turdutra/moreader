-- Faster lists on a large library (ADR 0031). Nothing that is shown changes.
--
-- `works.sort_title` and `series.sort_name` are the title and the name folded for sorting
-- (`domain::link::fold`: no case, no accents). They used to be folded at every comparison of every
-- sort. SQL cannot compute them: NULL means "not computed yet", and the db crate fills them in when
-- it opens the database, like `title_key` (0015). Whoever writes a title writes its key.
ALTER TABLE works ADD COLUMN sort_title TEXT;
ALTER TABLE series ADD COLUMN sort_name TEXT;

-- What the lists of works filter, sort and count by, in the order of the default list. All of it is
-- in the index, so that a list never reads `works` itself, whose rows are long (`description`).
CREATE INDEX works_browse ON works (
    sort_title, id, gone_at, created_at, published_year, author_sort_key, series_id,
    volume_number, chapter_number, series_index, language, age_rating, genres
);

-- What similar books and recommendations compare every book of the library by, in the order of the
-- table.
CREATE INDEX works_shelf ON works (
    id, title, series_id, series_index, gone_at, age_rating, genres, tags
);

-- What a search looks through. In place of the index on the title alone, which no list uses now.
CREATE INDEX works_search ON works (title, subtitle);
DROP INDEX works_title;
-- Sorting by author goes through `works_browse` now.
DROP INDEX works_author_sort;

-- "Which items does this work have, may this user see one, in which format?", asked for every work of
-- every list. It takes the place of two narrower indexes on the same first columns.
CREATE INDEX items_browse ON items (work_id, library_id, trashed_at, missing_since, kind);
DROP INDEX items_work_library;
DROP INDEX items_work_id;
