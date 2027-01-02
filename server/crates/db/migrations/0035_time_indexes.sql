-- The statistics and the calendar add up every chunk of time a user read and listened (a chunk a
-- minute: 30,000 in a year of half an hour a day and more). With `seconds` in the index they are
-- read from it alone, in order, and not one row at a time from all over the table. `item_id` is for
-- users who may see some libraries only.
CREATE INDEX reading_times ON reading_sessions (user_id, started_at, seconds, item_id);
DROP INDEX reading_user_started;
CREATE INDEX listening_times ON listening_sessions (user_id, started_at, seconds, item_id);
DROP INDEX listening_user_started;
