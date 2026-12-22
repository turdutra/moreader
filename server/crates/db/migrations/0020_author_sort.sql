-- Sorting by author goes by surname (ADR 0023). `sort_name` is the file's own (EPUB `file-as`,
-- `sort_from_file`) or derived by `domain::author::author_sort`; `sort_key` is it folded. Rows
-- without them are filled by the server at start (SQL cannot compute them).
ALTER TABLE authors ADD COLUMN sort_name TEXT;
ALTER TABLE authors ADD COLUMN sort_key TEXT;
ALTER TABLE authors ADD COLUMN sort_from_file INTEGER NOT NULL DEFAULT 0;

-- The key of a work's first author, kept by the triggers below so that sorting is indexed.
ALTER TABLE works ADD COLUMN author_sort_key TEXT;
CREATE INDEX works_author_sort ON works (author_sort_key);

CREATE TRIGGER author_sort_credit_added AFTER INSERT ON work_authors
BEGIN
    UPDATE works SET author_sort_key = (SELECT a.sort_key FROM work_authors wa
        JOIN authors a ON a.id = wa.author_id
        WHERE wa.work_id = works.id AND wa.role = 'author' ORDER BY wa.position LIMIT 1)
    WHERE id = NEW.work_id;
END;
CREATE TRIGGER author_sort_credit_removed AFTER DELETE ON work_authors
BEGIN
    UPDATE works SET author_sort_key = (SELECT a.sort_key FROM work_authors wa
        JOIN authors a ON a.id = wa.author_id
        WHERE wa.work_id = works.id AND wa.role = 'author' ORDER BY wa.position LIMIT 1)
    WHERE id = OLD.work_id;
END;
CREATE TRIGGER author_sort_credit_changed AFTER UPDATE ON work_authors
BEGIN
    UPDATE works SET author_sort_key = (SELECT a.sort_key FROM work_authors wa
        JOIN authors a ON a.id = wa.author_id
        WHERE wa.work_id = works.id AND wa.role = 'author' ORDER BY wa.position LIMIT 1)
    WHERE id IN (OLD.work_id, NEW.work_id);
END;
CREATE TRIGGER author_sort_name_changed AFTER UPDATE OF sort_key ON authors
BEGIN
    UPDATE works SET author_sort_key = (SELECT a.sort_key FROM work_authors wa
        JOIN authors a ON a.id = wa.author_id
        WHERE wa.work_id = works.id AND wa.role = 'author' ORDER BY wa.position LIMIT 1)
    WHERE id IN (SELECT work_id FROM work_authors WHERE author_id = NEW.id AND role = 'author');
END;
