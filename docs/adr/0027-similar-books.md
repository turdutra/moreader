# 0027: Similar books and recommendations

Status: accepted (2026-12-22, v0.2.0)

## Context
Arthur wants "books like this one" and suggestions from the books a person liked. Of the providers in use only
Hardcover offers this without a sign-in per user: `books.cached_similar_book_ids`, about 100 ids per book, closest
first, refreshed by them every 7 days; it can be empty. Google Books needs each user's Google account, Open Library
and Audnexus have nothing. Audible has it, but only in an unofficial API.

## Decision
- **Similar books** on the book page: books of the user's own library first, then books that are not in it.
- **For you** in the Journal: from the books the user rated 4 stars or more, without what they already read, are
  reading or gave up. Each suggestion names the liked book it comes from.
- **Source:** Hardcover when `MOREADER_HARDCOVER_TOKEN` is set and it has a list. Otherwise the user's own library:
  same series, same author, shared genres and tags. That needs no network.
- **Private:** the server asks Hardcover about books only. No rating, review, user name or count of users is sent, and
  the asking is not done per user. Nobody learns of a book in a library they cannot use: it is shown to them like any
  book that is not in the library.
- **Age limits:** a user with an age limit gets no external suggestions at all, because Hardcover does not say for what
  age a book is. They see suggestions from their library only, and the cover route answers 404.
- **Lazy, cached:** a list is fetched when a book page or the suggestions need it, never for the whole library, never
  while a request waits. Stored for 30 days and shared by all users; an empty answer or a failure is remembered too
  (7 days, 1 hour). An old list is shown while a new one is fetched. Matching and identifying go first in the quota.

## API
Both routes are under the access rules (ADR 0014): a book the user may not see is 404, hidden books and gone books
are never suggested.

- `GET /api/v1/works/{id}/similar` -> `SimilarBooks`
  `{status, source, items}`; at most 20 items, at most 10 of them in the library.
- `GET /api/v1/me/recommendations` -> `Recommendations`
  `{status, items}`; at most 20 items, at most 10 of them in the library. Empty without books rated 8 half stars or
  more.
- `status`: `ready`, or `pending` while a list is being fetched (`items` holds what is known already; a client may ask
  again once after some seconds, no polling).
- `source`: `hardcover` or `library`.
- An item is `SimilarBook` `{work, external, because}`. Exactly one of `work` and `external` is set, the other is null.
  - `work`: a `WorkSummary`.
  - `external`: `{id, title, authors: [string], published_year, description, cover_url, url}`; `id` is Hardcover's
    book id (integer), `description` plain text (at most 4,000 characters) or null, `url` its page on hardcover.app, `cover_url` a path on this server or null.
  - `because`: `[{work_id, title}]`, the liked books behind a recommendation, at most 2, strongest first; empty in
    `/similar`.
- `GET /api/v1/works/{id}/similar/{book_id}/cover`: the cover of an external book, fetched and cached by the server
  under the rules of candidate covers. 404 unless that book is in the stored list of a work the user may see. Clients
  never load pictures from other sites.
- Items come in the order to show them.

## Clients
- Book page, at the very bottom, after everything else: one row "Similar books" of small covers.
- Tapping a suggestion, here and in the Journal: a book of the library opens its book page at once. An external one
  opens a popup (sheet in the app, dialog on the web) with cover, title, authors, year, the **description**, "Not in
  your library" and "See on Hardcover". (Arthur, 2026-12-22)
- Journal, under "Reading now": one row "For you", each with "Because you liked {title}".
- A row without items is not shown at all: no empty state, spinner or error. The rows load after the page and never
  delay or move what is above them. In the app the last answer is kept for offline; phone-only books have no row.

## Rejected
- Filling the lists for the whole library: thousands of requests for books nobody opens.
- Suggestions from what other people on the server read: that would tell what they read.

## Amendment (2026-12-22, after v0.2.0): the series page
- `GET /api/v1/series/{id}/similar` -> `SimilarBooks`: the list of the series' first volume, without any volume of the
  series (in the library or not) and with one book of any other series. The library's own guess compares the authors,
  genres and tags of all its volumes together. 404 for a series the user may not see.
- The same row "Similar books" at the very bottom of the series page, on the web and in the app. An older server has
  no such route: no row.
