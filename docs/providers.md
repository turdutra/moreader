# Metadata providers

Code: `server/crates/metadata`. Every provider implements `MetadataProvider`
(`lookup_isbn`, `lookup_asin`, `search`) and returns `Candidate`s that carry the provider's raw
record (`raw`), to be stored in `metadata_sources.raw_json` and re-applied later. Rank candidates
with `metadata::score(&query, &candidate)` (0..1: exact ISBN/ASIN = 1.0, otherwise 60 % title +
40 % author, beets-style).

All requests send `User-Agent: moreader/<version>` and nothing else about the user or the machine,
use rustls (no OpenSSL), a 5 s connect and 20 s total timeout, and a per-provider rate limiter
(`governor`). Errors are `metadata::Error`: `RateLimited` (with `Retry-After` when sent),
`NotFound`, `Http`, `Auth`, `Parse`, `Api` (GraphQL errors), `Unsupported`, `InvalidInput`.
"Unknown book" is `Ok(None)` / an empty list, not an error. `Error::is_retryable()` tells the
job queue what to retry.

Keys and tokens come from environment variables only (`metadata::providers_from_env()` reads them):

| Variable | Provider | Required |
|----------|----------|----------|
| `MOREADER_GOOGLE_BOOKS_KEY` | Google Books | no, but anonymous use is often rate limited |
| `MOREADER_HARDCOVER_TOKEN` | Hardcover | yes: the provider is off without it |

## Overview

| Provider | ISBN | ASIN | Search | Gives | Rate limit used |
|----------|------|------|--------|-------|-----------------|
| Open Library | yes | no | yes (works) | title, subtitle, authors, description, year, pages, language, covers | 1 req/s |
| Google Books | yes | no | yes | title, subtitle, authors, description, year, pages, language, covers | 1 req/s |
| Hardcover | yes | yes | yes | + series and position, narrators, audio length, covers | 60/min, burst 10 |
| Audnexus | no | yes | no | + narrators, series, runtime, cover, chapters | 2 req/s |

### Open Library (`openlibrary`)
- No key. `GET /isbn/{isbn}.json` (an *edition*), then `/authors/{key}.json` per author (at most 5)
  and `/works/{key}.json` only if the edition has no description. So an ISBN lookup costs 2-3
  requests. Search: `/search.json?title=&author=` returns *works*: no ISBN on those candidates
  (an ISBN belongs to an edition), and the id is the work id (`OL...W`).
- Covers: `https://covers.openlibrary.org/b/id/{cover}-L.jpg` (and `-M`). Series: not provided
  (the edition `series` field is the publisher imprint, e.g. "Penguin classics").
- Limits: asks for at most 1 request/second from clients that do not identify themselves with a
  contact e-mail; moreader never sends personal data, so it stays at 1/s. Cover requests by id
  are not counted against it. Bulk data is available as dumps if we ever need it.
- Terms: data is CC0 (public domain dedication); covers have their own rights. Open Library
  asks for a descriptive User-Agent. See <https://openlibrary.org/developers/api>.

### Google Books (`googlebooks`)
- Optional key (`MOREADER_GOOGLE_BOOKS_KEY`, from the Google Cloud console: enable "Books API").
  `GET /books/v1/volumes?q=isbn:...` and `q=intitle:"..." inauthor:"..."`. The key is sent as
  `?key=`; errors never include the URL, so the key is not logged.
- **Without a key the shared anonymous quota is usually exhausted: while building this crate every
  anonymous call returned HTTP 429** (`defaultPerDayPerProject`, limit 0). Treat Google Books as
  needing a key.
- With a key the default quota is 1000 requests/day. Covers: Google serves thumbnails (zoom 1)
  over http with a page-curl effect; we upgrade to https and drop `edge=curl`.
- No narrators, no series name. Descriptions contain HTML, which we strip. Language is the
  two-letter code Google guesses.
- Terms: <https://developers.google.com/books/terms>: show "Powered by Google" attribution if
  results are displayed to users, do not cache beyond what the terms allow (we store the raw
  record per book for the owner's own library only), respect the quota.

### Hardcover (`hardcover`)
- GraphQL at `https://api.hardcover.app/v1/graphql`, header `authorization: Bearer <token>`.
  Get a token under Hardcover account settings, "Hardcover API". Tokens can expire; a 401 is
  `Error::Auth`.
- ISBN/ASIN lookup queries `editions` (exact match) with its book,
  contributions (role empty = author, "Narrator" = narrator) and `book_series`. Search uses the
  `search(query_type: "Book")` endpoint (Typesense), whose hits carry `author_names`,
  `series_names`, `featured_series_position`, `release_year`, `pages`, `image`.
- Limits (free plan): 60 requests/minute, burst 10, 5000/day; each top-level GraphQL field counts
  as one request (we send one per call); queries time out at 30 s, searches at 2 s. HTTP 429 is
  `RateLimited`; 403 `request_exceeds_capacity` means too many fields in one request.
- Terms (<https://docs.hardcover.app/api/getting-started/>): the API is in beta and may change or
  reset tokens; you may not use it to train publicly available or commercial LLMs; do not use
  other users' data (libraries, ratings, reviews, lists) in a public or commercial product. We read
  only catalogue data. Images are user uploads: if moreader is ever exposed publicly, add a DMCA
  policy. Aggregate numbers must be labelled as Hardcover data (we do not use them).
- **Not verified against the live API in this crate**: there was no token while it was written.
  The query field names follow the published schema; run
  `MOREADER_HARDCOVER_TOKEN=... cargo test -p metadata --test live -- --ignored live_hardcover`
  to confirm, and fix `EDITION_QUERY` in `providers/hardcover.rs` if a field moved.

### Audnexus (`audnexus`)
- No key. `GET https://api.audnex.us/books/{asin}` (optional `?region=us|uk|de|fr|ca|au|it|es|jp|in`)
  and `/books/{asin}/chapters` (`Audnexus::chapters`, not part of the trait). Returns Audible's
  data: title, authors, narrators, `seriesPrimary` (name and position), release date, runtime in
  minutes, language, ISBN (if Audible knows it), cover (`m.media-amazon.com`), HTML summary.
- No search: find the ASIN first (audio file tags, another provider). `search` and `lookup_isbn`
  return `Unsupported`.
- Limits: `x-ratelimit-limit: 300` per 60 s per client; we use 2/s. Unknown ASIN: 404, or a 500
  whose message says "Response: 404" (Audible's answer passed through); both give `Ok(None)`.
  A 400 `Bad ASIN` is prevented by validating the ASIN first.
- Terms: no published terms; it is a community service run for free. Cache what you fetch (we
  keep the raw record) and do not hammer it. The project's README says new projects should look
  at its successor, AudiobookDB; revisit this provider if audnexus goes away.
- Cover URLs are Amazon CDN images: link or cache for the owner's own library; do not republish.

## Not done here
iTunes Search (audiobook covers, in PLAN.md) is not implemented in this step.

## Testing
`cargo test -p metadata` needs no network: real responses (Open Library, Audnexus, one Google 429)
and documented-shape responses (Google Books, Hardcover; see `tests/data/README.md`) are served by
a local `wiremock` server. `cargo test -p metadata --test live -- --ignored --nocapture` calls the
real services.
