# 0029: Manga metadata from AniList

Status: accepted (2026-12-22, v0.2.0). Amends ADR 0012 ("Matching") and extends ADR 0022 and 0027.

## Context
Comics know only what their files say (`ComicInfo.xml`, names, folders), and the book providers would take a manga
volume for a novel. Arthur wants the same for manga as for books: description, genres, author, similar titles.

AniList has a free GraphQL API without a key. Read on 2026-12-22: non-commercial use is free; no mass collection or
use as data storage; not for competing manga list or tracker services; 90 requests a minute, 30 while "degraded" (the
case now), with a burst limit; clients that ignore `429` and `Retry-After` are blocked. An account changes none of
this. MangaDex has descriptions in more languages, but its search put another series first in our try: not now.

## Decision
- **One match per series.** A comic series is looked up once and the answer goes to all its volumes, also to those that
  arrive later. A comic without a series is looked up by itself. AniList knows manga, manhwa and manhua; other comics
  simply stay without a match, and are not marked "needs review" for it.
- **What it fills**, never over a field a person edited (locked) or a value the file has: genres (mapped, ADR 0026),
  tags (rank 60 or more, no spoilers), authors by role (story, art), description, and the year on the series only. **Volume titles,
  numbers, covers, language and reading direction stay as the files say.** Identifying again replaces what the earlier
  match had filled. A title AniList marks as adult gets the age rating 18 when it has none, so that age limits
  (ADR 0014) work.
- **Automatic only when sure:** the folded series title equals one of AniList's titles or synonyms, no second entry fits
  as well, the author agrees when the file has one, and the volume numbers are possible. Edition words ("Deluxe",
  "Omnibus", "(Digital)") are ignored. Without an author in the file, a synonym of one or two words is not enough. Otherwise candidates are kept for Identify. Rather none than a wrong one.
- **Identify:** for a comic the existing routes answer with AniList's candidates, and applying one, or "no match", is
  for the whole series. Same permission and per-user quotas. Applying needs the user to see that volume; volumes in
  libraries they cannot use change too, as the series is one, but the answer never mentions them.
- **Similar** (ADR 0027): for a comic, AniList's recommendations of the series, without adult titles. Suggestions are
  series: an owned one is shown by its first volume that is not read, else its first volume.
- **Kind to AniList:** at most 20 requests a minute, one at a time, `Retry-After` and `X-RateLimit-*` respected, off for
  an hour on `403`, one request per series wherever possible, answers kept 90 days, nothing looked up that the library
  does not have. Only the title is sent, with a generic user agent. Libraries without online lookups and
  `MOREADER_AUTO_MATCH=0` are respected; `MOREADER_ANILIST=0` turns AniList off.
- **Credit:** where AniList's description is shown, "From AniList" links to its page.

## API (additions only)
- `GET /works/{id}/candidates`, `GET /works/{id}/match`, `POST /works/{id}/apply`, `POST /works/{id}/no-match`,
  `GET /candidates/cover`: unchanged, `provider` may be `anilist`. For a comic in a series `title` is the title of the
  series.
- `WorkDetail` and `SeriesDetail` gain `source`: `{provider, name, url}` or null; `provider` is `anilist`, `name`
  "AniList", `url` its https page.
- `SeriesDetail` gains `description` (plain text) and `published_year`, both nullable.
- `SimilarBook.external` gains `provider`: `hardcover` or `anilist`; `SimilarBooks.source` may be `anilist`. `url` is
  on hardcover.app or anilist.co accordingly. `id` is unique only together with `provider`; use `cover_url` as given.

## Clients
- Identify is offered for comics as for books, with the line "This changes all volumes of the series." when the work is
  in a series. It is also in the gear or menu of a comic series' page (through its first volume).
- The series page shows the description (three lines, expandable), the year and "From AniList".
- The external popup says "See on AniList" for `anilist`.
