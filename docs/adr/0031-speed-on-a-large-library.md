# 0031: Speed on a large library

Status: accepted (2026-12-29)

## Context
The server had only been timed with small libraries. With 20,000 books (release build, 82 MB database) every list of
the Library took 0.3 to 0.7 seconds of CPU, sorting by "last read" or "added" 9 to 18 seconds, the series of one library
19 seconds with only 8,000. The causes were few: every list read the whole `works` table, whose rows are long because
of the descriptions; titles were folded (case, accents) at every comparison of every sort; and some conditions were
worked out again for each book, or looked through everything a reader ever read for each book. Nothing was compressed on
its way to the browser or the app.

## Decision
**Indexes that hold all a list needs** (migration 0024):
- `works_browse`: what lists of works and series filter, sort and count by, in the order of the default list.
  `works_shelf`: what similar books compare. `works_search`: titles and subtitles. `items_browse`: which formats a work
  has, in which libraries, and whether they are there.
- The queries name the index (`INDEXED BY`), so a list never falls back to reading `works` without anyone noticing:
  left to itself SQLite sometimes chose another index and took ten times as long. A query that names an index fails if
  it is dropped, and `db`'s plan tests fail if a list asks for a column that is not in it. **A new filter or sort needs
  its column in `works_browse`, or a subquery of its own.**
- `works.sort_title` and `series.sort_name` hold the folded text. Whoever writes a title writes its key (a test checks
  every way to do it); the server fills the missing ones when it opens the database.

**How queries are written:**
- A page is two steps: the ids of the page from the index, then everything a card shows for those ids only.
- What does not depend on the book (what the user hid, a folder's books, what they read) is a list SQLite makes once,
  not a question per book. The plan tests refuse a question per book that does not name the book.
- Whether a user may see the book of their own read, review or clipping is settled by that row, unless they have
  limits (`Access::kept_row_cond`; a test compares it with the full rule over every kind of limit).

**Compression:**
- The web build leaves a Brotli and a gzip copy next to its files (`precompress`), and the server sends them as they
  are, from the program's own memory.
- JSON, feeds and text of the API: gzip at a low level, when the client takes it (browsers and the app do). Never books,
  pages and covers: they are compressed already, and downloads need their length and ranges.

- A file is told by its strong `ETag` and is never compressed. An answer that is made, and has an `ETag` all the same, gives
  a weak one (`W/"..."`) and is compressed like any other (2027-01-02: the maps of ADR 0040 went out whole).

**What grows with the years** (2027-01-02). Sums over every chunk of time a user ever read or listened are made in an index that holds
`seconds` (migration 0035). What is written for a whole list (an import) goes many rows to a statement: everybody who writes
waits for it, at most 5 s. What only looks whether there is something to do looks without the write lock.

**Disk:** only a cover that a person uploads waits for the disk (`fsync`). Covers from books, thumbnails and scaled
pages can be made again. The WAL gathers 16 MB, not 4, before it is copied into the database.

**The binary** has no symbol table (46 MB; 57 with it). A panic still says what and where.

## Measured
20,000 works, one user with 2,000 reads; release build; the median of 7 requests, in ms (`api/tests/large_library.rs`).

| | before | after |
|---|---|---|
| Library, by title | 409 | 28 |
| Library, by title, far down | 10,955 | 35 |
| Library, newest first | 8,692 | 34 |
| Library, by last read | 16,945 | 37 |
| Library, a search | 298 | 46 |
| Library, a genre | 404 | 40 |
| The ids of everything (select all) | 641 | 22 |
| Facets of the filter sheet | 277 | 76 |
| Series, by name / by last read | 141 / 8,323 | 32 / 43 |
| Series of one library (8,000 works) | 19,525 | 36 to 62 |
| A smart folder | 381 | 41 |
| Similar books / recommendations | 190 / 310 | 123 / 196 |
| Journal / statistics / clippings | 234 / 153 / 63 | 52 / 69 / 9 |
| OPDS, all books | 438 | 45 |

Over HTTP, the same 55 requests (five times what the first screens ask): 64 s of CPU before, 4 s after; heap after them
48 MB before, 27 to 38 after. The first page of the web client: 380 KB before, 113 KB with Brotli. The answers are the
same: 2,688 answers of the two versions, for three users on the same data, were compared and none differs.

## Kept as it is
- SQLite's page cache stays 2 MB per connection and the file is not memory mapped (ADR 0018). With the indexes a list
  reads less than that; a bigger cache made little difference.
- `synchronous = NORMAL` with a WAL: a commit does not wait for the disk.
- No `ANALYZE`: without statistics SQLite plans the same way on every database, so the plan tests say something about
  the real one.

## Rejected
- An index with the Rust collation that folds: the order would follow the title by itself, but the database could not
  be opened by anything else, and a new version of the Unicode tables would silently corrupt the index.
- Moving `description` to a table of its own, which would make all scans fast without wide indexes: every query that
  reads a work would change.
- Keeping the library in memory for similar books: 10 MB or more for something used now and then.
- `tower-http` for the compression: three more crates for what 60 lines do with the `flate2` we already have.
- Link-time optimisation: "thin" with one codegen unit gave a binary 5 MB smaller and 2 to 6% less CPU, for a quarter
  more build time in every CI run.
- One transaction for each book of a first scan (about five today): it would write less, but every `db` function the
  scan calls opens its own.

## Consequences
- The indexes add about 5% to the database and a little work to each change of a book.
- The first start after the update fills the sort keys: seconds for tens of thousands of books.
- Compressing answers that mix a secret with text of an attacker would leak the secret's length (BREACH). No answer
  does: tokens are only in answers to POST requests that are too short to be compressed.
