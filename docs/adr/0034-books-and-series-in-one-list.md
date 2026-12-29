# 0034: Books and series in one list

Status: accepted (2026-12-29; the owner asked for it). Server, web and Android built.

## Context
The Library of ADR 0023 has a "Series" view next to "Books". Its books are the same books, listed a second way, with
their own orders and filters. The owner wants one list.

## Decision
**The Library is "Books · Folders"**, in place of "Books · Series · Folders" (ADR 0023). The Books list shows books and
series together. The page of a series and `GET /api/v1/series` stay.

**The rule.** A card stands for the books that match (visible to the viewer, not hidden unless `include_hidden`, and
matching search, format and filter), grouped by series:
- one matching book of a series, or a book without a series: the entry is that book, like any other;
- two or more matching books of one series: one series entry, and its books are not listed on their own.

So a series of one book is a plain book, and a search or filter that leaves one book of a series shows that book.

**The routes**, next to the old ones, which keep working for older clients:
- `GET /api/v1/library`, with the parameters of `GET /api/v1/works`. It answers `total` (entries), `work_total`
  (matching books), `limit`, `offset` and `items`, each `{"work": WorkSummary}` or `{"series": SeriesSummary}`.
- `GET /api/v1/library/ids`: the matching books in the order of the entries, the books of a series together in reading
  order, for "select all" (ADR 0028). Same shape and cap as `GET /api/v1/works/ids`.
- On these two routes only, a word of `q` may also be in the name of the book's series.
- `GET /api/v1/info` says `features.library_entries`.

**A series card says its formats** (`SeriesSummary.kinds`) in the words of a book card: ebook, audiobook, comic. They are
those of all its books the viewer may see, like the count of books.

**Selecting** (ADR 0028). Selecting a series card selects its matching books, and every count is of books. This
replaces "a series means all its volumes the user may see".

**Order of a series among the books.** It takes one value from its matching books only:

| `sort` | value of a series entry |
|---|---|
| `title` | the name of the series, against titles |
| `author` | the author of its first matching book in reading order |
| `added` | its newest matching book |
| `published` | its newest matching year |
| `rating` | the viewer's best rating |
| `last_read` | the viewer's latest read |
| `series` | series first, by name; then the books (those of no series entry), by title |

A reversed sort keeps the value and reverses the direction. Missing values are last. Every order ends with name, kind
(book before series) and id, so pages neither overlap nor skip.

## How
One query makes an entry of each group of matching books, from the index of ADR 0031 (`works_browse`), and pages it;
what the cards show is then read for the page only. The books that match come from the same conditions as
`GET /api/v1/works`, so access (ADR 0014) is decided once: a series entry counts, names and sorts only by books the
viewer may see. No migration.

## Consequences
- Every page reads all matching books to group them (the plain list of works can stop when the page is full). Times are
  measured by `api/tests/large_library.rs`.
- `total` counts cards, so it changes with the filter in another way than the number of books: clients show
  `work_total` where they mean books.

## On Android
The phone lists cards of its own (the stored library shown first and offline, "On this phone", its own books among the
server's), so it has the rule too, in one place: `data/library/LibraryEntries.kt`, tested against the orders of
`server/crates/api/tests/library_entries.rs`. A change of the rule changes both.

- The server's page does not list the books of its series cards. The app fetches them behind the list (`GET /works` with
  `{"any": [{"series": id}, ...]}`, once a run for each series that comes by), so that the stored library can put them
  together. A series whose books were not fetched yet is not on a card offline.
- Selecting a series card selects its matching books: `GET /library/ids` narrowed to that series.
- With a server without `features.library_entries` the app keeps Books · Series · Folders.
