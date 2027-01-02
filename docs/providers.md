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
"Unknown book" is `Ok(None)` / an empty list, not an error.

Keys and tokens come from environment variables only (`metadata::providers_from_env()` reads them):

| Variable | Provider | Required |
|----------|----------|----------|
| `MOREADER_GOOGLE_BOOKS_KEY` | Google Books | yes: the provider is off without it |
| `MOREADER_HARDCOVER_TOKEN` | Hardcover | yes: the provider is off without it |

The server logs at startup which providers are on, and for each one that is off the variable it
needs.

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
- Needs a key (`MOREADER_GOOGLE_BOOKS_KEY`, from the Google Cloud console: enable "Books API").
  `GET /books/v1/volumes?q=isbn:...` and `q=intitle:"..." inauthor:"..."`. The key is sent as
  `?key=`; errors never include the URL, so the key is not logged.
- **Without a key the shared anonymous quota is usually exhausted: while building this crate every
  anonymous call returned HTTP 429** (`defaultPerDayPerProject`, limit 0), and the first real
  deployment saw the same. So the server does not use Google Books without a key.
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
  and `/books/{asin}/chapters` (`MetadataProvider::chapters`, ADR 0039: asked once per audio item
  whose files have no named chapters, and only for this provider). Returns Audible's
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

## How the server uses them (`server/crates/matcher`)
- `metadata::providers_from_env()` builds the list once at startup. The matcher asks the enabled
  ones in order (Hardcover, Open Library, Google Books, Audnexus), one call at a time.
- A work with an ISBN/ASIN is looked up by it first; if a candidate scores at least
  `MOREADER_MATCH_THRESHOLD` (default 0.85) the search is skipped. Otherwise every provider is
  searched with the title and author, results are pooled, deduplicated by `(provider, id)` and
  ranked with `metadata::score`.
- **Auto-apply** needs the best score >= the threshold and a lead of 0.05 over the best candidate
  that is a *different* book (the same book from two providers, by ISBN/ASIN or by title and first
  author, is not a rival). Otherwise the top 5 (score >= 0.2) are stored in `match_candidates` and
  the work is `needs_review`.
- Errors: `Unsupported` and `InvalidInput` are ignored. A failed provider does not hold a work
  back: it is logged, and the work is decided (applied or `needs_review`, even with no
  candidates) with what the others said. It is deferred only when there is nothing to go on: no
  search was answered and no ISBN/ASIN lookup found anything. (An "unknown ISBN/ASIN" alone
  counts as an answer only when no search could be made.) A deferred work waits with a back-off
  (5 min, doubling, at most 24 h, or the rate limit's wait if longer) and after 6 failures needs
  review (a badge on the cover and the library's "Needs review" filter; the Inbox page is gone).
- **Cooldown:** a provider that answers `RateLimited` is not asked again, for any work (manual
  searches too), until its `Retry-After` has passed (at most 24 h) or, without one, for 15 min,
  doubling each time it still refuses, up to 6 h. Any answer resets it. A work that could not be
  decided because a provider was skipped waits for the cooldown and does not use up one of its 6
  attempts. The cooldown is kept in memory: a restart forgets it.
- The raw record is stored whole (`Candidate` JSON, including `raw`) in
  `metadata_sources.raw_json`, with `applied_at` set when it was applied.
- Covers are downloaded by the server only (HTTP(S), 5 s connect / 30 s total timeout, 8 MB cap,
  checked to be a JPEG, PNG, WebP or GIF and not a tiny placeholder). "Identify" shows candidate
  covers through `GET /api/v1/candidates/cover`, so the browser never contacts a provider.
- **A cover URL comes from a provider's answer, so it is untrusted** (SSRF guard,
  `matcher::ssrf`): the download refuses every address that is not a normal public one (loopback,
  private 10/8, 172.16/12, 192.168/16, link-local 169.254/16 and fe80::/10, CGNAT 100.64/10,
  unique-local fc00::/7, unspecified, multicast, broadcast, reserved and documentation ranges, and
  the IPv4-mapped, NAT64 and 6to4 forms of those). IP literals in the URL are checked first;
  names are resolved by the client's own resolver (`GuardedResolver`), which drops forbidden
  addresses, and the client connects only to what the resolver returned, so DNS rebinding between
  a check and the connection is not possible. Every redirect hop goes through the same checks, at
  most 3 hops. System proxy settings are ignored for covers (a proxy would resolve the name
  itself). Tests use `CoverGuard::Disabled`/`NamesUnchecked` to reach a mock server on 127.0.0.1;
  the server always uses `CoverGuard::Strict`. A cover on a private address (a LAN mirror of a
  provider, say) is therefore not supported.
  - Not done on purpose: an allow-list of cover hosts. Covers come from several CDNs
    (`covers.openlibrary.org` redirecting to `*.archive.org`, `books.google.com`,
    `*.googleusercontent.com`, `assets.hardcover.app`, `m.media-amazon.com`) and Open Library
    moves them between hosts; an allow-list would break covers without adding protection beyond
    the address check. Revisit if a provider is ever self-hosted by a third party.
  - Open Library record keys (`/authors/OL..A`, `/works/OL..W`) from a response are appended to
    the API base URL; the provider accepts only that shape (`is_record_key`), so a key such as
    `@host` or `.host` cannot redirect the request to another server.
  - The stored cover and the fields are written only after the lock list is read again under the
    database write lock (see "Locks while matching" below).
- There is no "get by provider id" in the trait. When a candidate is applied, the server asks its
  provider for a fresh copy only when it can: by ASIN (Audnexus) or by the ISBN the candidate
  carries, accepting only a record with the same id; otherwise it uses the candidate it has.

## Locks while matching
A match reads the work first, then talks to the providers (seconds), then writes. A person may
edit and lock fields, or merge the work into another, in between. So the write
(`db::edit::apply_unlocked`) re-reads `locked_fields` inside its `BEGIN IMMEDIATE` transaction and
drops the fields locked at that moment; a work that no longer exists gives `PatchOutcome::WorkGone`
and the matcher writes nothing for it (no cover, no `metadata_sources`, no match state; the outcome
is `MatchOutcome::WorkGone`). A downloaded cover is stored with `db::covers::store_cover_unless_locked`,
which checks the `cover` lock under the same write lock, after the download.

## Not done here
iTunes Search (audiobook covers, in PLAN.md) is not implemented in this step.

## Testing
`cargo test -p metadata` needs no network: real responses (Open Library, Audnexus, one Google 429)
and documented-shape responses (Google Books, Hardcover; see `tests/data/README.md`) are served by
a local `wiremock` server. `cargo test -p metadata --test live -- --ignored --nocapture` calls the
real services.

## Genres and tags (ADR 0026)

What is taken from each record (`metadata::terms`, as the provider writes it) and mapped to
slugs and tags by `domain::genre`:

| Provider | Genres from | Tags from | Not taken |
|---|---|---|---|
| Hardcover | search `genres`; edition `book.cached_tags.Genre` | search `tags`; `cached_tags.Tag` | moods, content warnings |
| Audnexus | `genres` of type `genre` | `genres` of type `tag` | |
| Open Library | search `subject`; edition and work `subjects`, `genres` | `subject_place(s)`, `subject_time(s)` | `subject_people` |
| Google Books | `volumeInfo.categories`, `mainCategory` | | |

A tag that the table knows as a genre counts as that genre; an unknown genre becomes a tag.
Order of sources, best first: Hardcover, Audnexus, the file, Open Library, Google Books. At most
5 genres and 15 tags. Each source's words are kept (`work_genre_sources`), so the lists can be
computed again. When a candidate is applied, other providers' candidates for the same book
(same ISBN, ASIN, or title and first author) count too.

Open Library is asked for the work also when the edition has no subjects (one request more).

**Books matched before this** are filled once: from the stored records at start-up (no network;
only records of the same book as the latest applied one), then, for records without genres, by
looking the book up again. This step is part of the matching job (`MOREADER_AUTO_MATCH=off` stops
it), skips libraries with lookups turned off and does not count as a match attempt:

- books waiting to be matched go first, and at least 20 seconds pass after the last request;
- its own daily budget, kept in the database: Google Books 300 requests, Audnexus 500, Open
  Library and Hardcover 1000;
- a provider that is rate limited, out of budget or refuses the key is waited for without using a
  try (a refused key for 6 hours); the other providers' answers are kept and only the missing one
  is asked later;
- a provider that cannot be reached or fails as a whole (network, 5xx, API errors) is waited
  for 15 minutes, doubling up to a day, without using a try;
- after 3 answers that make no sense, 1 and then 4 hours apart, a book is left as it is.
