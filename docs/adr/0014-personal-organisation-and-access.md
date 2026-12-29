# 0014: Personal organisation (hide, folders, lists, smart folders) and access control

Status: accepted (2026-12-20)

## Context
All books live in a few folders on the NAS, shared by every user. Arthur wants each user to be able
to organise them their own way without touching the files, and most of Kavita's organisation and
restriction features.

## Decision

### Per-user, never touching files (ADR 0004: libraries are read-only)
1. **Hidden works**: `hidden_works(user_id, work_id, created_at)`. A hidden work disappears from
   that user's library grid, series pages, Continue row, search, smart folders and OPDS feeds.
   `?include_hidden=true` (and a "Show hidden" switch) shows them, marked. Other users are not
   affected. Hiding is not a security boundary (the user can unhide); access control is below.
2. **Folders** ("virtual folders", Kavita's collections + reading lists in one concept):
   `collections(id, user_id, parent_id NULL, name, description, kind folder|smart, ordered BOOL,
   filter_json NULL, visibility private|shared, cover_work_id NULL, position, created_at,
   updated_at, deleted_at)` and `collection_works(collection_id, work_id, position, added_at)`.
   - A tree per user (parent_id; no cycles; max depth 8). A work can be in any number of folders.
   - `ordered = true` makes it a reading list: positions are kept and shown in that order
     (cross-series reading orders); otherwise sorted by the viewer's choice.
   - `kind = smart`: no rows in `collection_works`; contents = the saved filter (`filter_json`, the
     same filter language as the works list) evaluated for the viewer.
   - `visibility = shared`: other users can see and follow it read-only (they see only the works
     they themselves may access). Only the owner edits.
   - Soft delete (`deleted_at`) so offline Android clients sync deletions (changes feed).
3. **Filter language** (works list `filter=` and smart folders), JSON:
   `{all|any: [conditions]}` with conditions on: kind, library_id, author, narrator, series,
   genre, tag, language, age_rating, read_status (mine), rating (mine, range), finished_on range,
   added_at range, has_progress, in_collection, text. Validated server-side into parameterised
   SQL (never string-built). Sort: title, added, series order, rating, last read.
4. **Comic page bookmarks**: the `annotations` table from PLAN.md is created now
   (`annotations(id uuid, user_id, item_id, kind highlight|note|bookmark, locator_json,
   text_before, text, text_after, color, note, created_at, updated_at, deleted_at)`); comics use
   `kind = bookmark` with the comic locator. EPUB highlights reuse it later (F11).

### Access control (admin-set, a security boundary)
5. **Library access**: `users.library_access` `all|some` + `user_libraries(user_id, library_id)`.
   Admins always see all.
6. **Age rating limit**: `users.max_age_rating` (NULL = no limit) on an ordered scale mapped from
   ComicInfo `AgeRating` values (Everyone, G, Early Childhood, Kids to Adults, Everyone 10+, PG,
   Teen, MA15+, Mature 17+, M, R18+, Adults Only 18+, X18+) plus `users.allow_unrated BOOL`.
7. **Enforced everywhere data leaves the server**, through ONE function
   (`db::access::visible_works(user)` / a SQL fragment and a `can_access_work/item/file` check),
   never re-implemented per route: works/series lists and details, items, files listing and
   content, covers, comic pages, progress, reviews of others, stats, continue, search, OPDS (all
   feeds and downloads), KOReader sync, folders (shared ones show only accessible works), the
   changes feed. An inaccessible id answers 404, not 403 (no existence leak). Tests per route.

### Send to e-reader
8. Optional SMTP (`MOREADER_SMTP_HOST/PORT/USER/PASSWORD/FROM`, STARTTLS or TLS; `lettre` with
   rustls). Each user stores e-reader addresses (`user_ereaders(user_id, name, email)`);
   `POST /api/v1/files/{id}/send {ereader_id}` sends EPUB/PDF/MOBI/AZW3 (size cap, default 50 MB)
   to that address only (no arbitrary recipient), rate-limited per user. Disabled (404 on the
   route, hidden in the UI) when SMTP is not configured.

## API contract (server and web agents build against this)
- `GET/POST /api/v1/me/hidden`, `DELETE /api/v1/me/hidden/{work_id}`; works list/series/continue
  accept `include_hidden`; WorkSummary/WorkDetail gain `hidden: bool`.
- `GET /api/v1/collections?parent_id=&shared=` (mine + followed shared), `POST /api/v1/collections`
  {name, parent_id?, kind, ordered, filter?, visibility, description?},
  `GET/PATCH/DELETE /api/v1/collections/{id}`, `GET /api/v1/collections/{id}/works?limit&offset&sort`,
  `POST /api/v1/collections/{id}/works {work_ids:[...]}`, `DELETE /api/v1/collections/{id}/works/{work_id}`,
  `PUT /api/v1/collections/{id}/order {work_ids:[...]}` (ordered only), `POST /api/v1/collections/{id}/move {parent_id}`.
  WorkDetail gains `collections: [{id, name}]` (the viewer's folders containing it).
- `GET /api/v1/works?filter=<url-encoded JSON>&sort=`; `POST /api/v1/filters/validate`.
- `GET/POST /api/v1/items/{id}/bookmarks`, `PATCH/DELETE /api/v1/bookmarks/{id}`.
- Admin: `PATCH /api/v1/users/{id}` {role?, library_access?, library_ids?, max_age_rating?, allow_unrated?}.
- `GET/POST/DELETE /api/v1/me/ereaders[/{id}]`, `POST /api/v1/files/{id}/send {ereader_id}`,
  `GET /api/v1/info` gains `features.send_to_ereader`.
- `GET /api/v1/me/changes` also carries collections, collection_works, hidden_works, annotations.

Migration `0008`.

## Consequences
- Every new route must go through the access function; a test in `api/tests/routes.rs` checks that
  each operation is exercised by an access test (the same style as the existing route/schema test).
- OPDS and KOReader honour hiding and access, so a restricted user's e-reader sees the same books.
- The Android app gets folders, hiding and bookmarks in phase 7 (offline + sync).

## Implementation notes (2026-12-20, server)
The server side is built (migration `0008_organisation_and_access.sql`). What was decided while
building it, and where it differs from the text above:

### Access control
- **One module**: `db::access`. `Access` is loaded for every request (`AuthUser.access`, and
  `AppUser.access` for OPDS and KOReader), so a change by an admin applies from the user's next
  request. It renders the SQL conditions `work_cond("w")`, `item_cond("i")` and `not_hidden_cond("w")`
  (library ids are integers from the database and the rating names are constants, so nothing a user
  typed reaches them), and answers `can_access_work/item/file/series/author` and
  `visible_work_ids`. Handlers use `access::require_*` (404, "No such ..."), so an id the user may not
  see looks like one that does not exist, down to the message. Where a route used to answer `no_cover`
  for a missing work it still does, for an inaccessible one too.
- **Completeness test**: `api/tests/access.rs` has `PROBES`, an entry for every operation of
  `openapi.json` and every `/opds` and `/koreader` route (the protocol routes are read from the source
  of `lib.rs`), and `every_route_has_an_access_probe` fails when a route has none. A `Direct` probe is run
  as a restricted user against one allowed and two forbidden sets of resources (a work in a library
  the user may not use; a work rated above the user's limit): the allowed set must succeed (so the
  probe is not a typo) and both forbidden sets and a missing id must answer 404. A `Listing` probe
  checks that the forbidden sets' titles, ids, authors and series are absent. Admin-only routes must
  answer 403, and the few `Exempt` routes say why.
- **Age scale**: `Early Childhood, Everyone = G, Kids to Adults, Everyone 10+ = PG, Teen, MA15+,
  Mature 17+ = M, R18+, Adults Only 18+, X18+` (ranks 0 to 9; equal names are equivalent, a few
  spellings such as `Everyone10+` are accepted). `Early Childhood` moved to the front: in the list
  above it came after `Everyone`, which would hide it from a user limited to `Everyone`. A rating that
  is not on the scale (`Unknown`, `Rating Pending`, free text) is "unrated". `GET /api/v1/info`
  lists the names as `age_ratings`.
- A work with items in several libraries is visible if one of its items is in the user's libraries;
  its item list, files, kinds and counts then show only those items. Reads, reviews, history,
  statistics, hours listened, the changes feed and the KOReader positions leave out what the user can no
  longer see (nothing is deleted: it all returns if the admin lifts the limit). A user cannot remove
  their own reads, hidden marks or folder entries for a work they cannot see (404).
- OPDS has no folder feeds (folders are a web and Android feature for now).

### Tables
- `hidden_works` and `collection_works` also have `updated_at` and `deleted_at` (tombstones), so that
  unhiding and removing a work from a folder reach an offline device through the changes feed.
- `collections.depth` (1 to 8) is kept by the application when a folder moves (a trigger cannot run
  a recursive query); triggers refuse a parent of another user and any cycle.
- `users.max_age_rating` holds the canonical name; `allow_unrated` is on by default; the table
  `user_libraries` is kept when a user is switched back to `all`.

### API (additions and refinements of the contract)
- `GET /api/v1/me/hidden` lists the hidden works (a `WorkPage`); `POST` takes `{work_ids}` (at most 500,
  every one must be a work the user can see, otherwise 404 and nothing is hidden) and answers
  `{hidden: n}`; `DELETE /me/hidden/{work_id}` is 204, or 404 if it was not hidden.
- `WorkSummary.hidden`, `WorkDetail.hidden`, `ContinueEntry.hidden`, `SeriesWork.hidden`;
  `include_hidden` on works, series (list and detail) and continue. A normal folder always lists its
  works (marked `hidden`); a smart folder follows `include_hidden`.
- `GET /collections`: yours first (tree order), then the shared ones of other users;
  `parent_id=0` is the top level, `parent_id=N` the children of N, `shared=true` only other users'
  shared folders, `shared=false` only yours. A folder that is not yours has `parent_id: null`. A change by
  someone who can read but does not own the folder is `403 read_only`, an unreadable folder is 404.
- `POST /collections/{id}/works` answers `{added: n}`; `PUT .../order` and `DELETE .../works/{w}` are
  204; the listed works of an order come first, the others follow in their old order.
  `CollectionInfo.work_count` counts the works the *viewer* can see and is null for a smart folder.
- Filters: `invalid_filter` and `invalid_sort` (400) with the path of the problem; the sort names are
  `title`, `added`, `series`, `rating`, `last_read` with `-` to reverse. `POST /filters/validate`
  answers 200 with `{valid, path, message, matches}`. `in_collection` takes a normal folder the viewer
  owns or that is shared (a smart folder cannot be used, so filters never recurse).
- Bookmarks: `POST /items/{id}/bookmarks` takes `page` (1-based) or a comic `locator`, and an optional
  `id` (a client UUID), `note`, `color`; it answers 201, or 200 with the existing bookmark when the page
  (or the id) is already bookmarked. Only comics for now (`400 unsupported_item`).
- `PATCH /users/{id}` also returns the new fields on `UserDetail` (`library_access`, `library_ids`,
  `max_age_rating`, `allow_unrated`), as `GET /users` does.
- `POST /files/{id}/send` answers `{sent_to}`; 404 `send_disabled` without SMTP, 400
  `unsupported_format`, 413 `too_large`, 429 `rate_limited` (20 an hour per user), 502 `send_failed`.
  `GET /info` has `features.send_to_ereader` and `age_ratings`. E-reader addresses are always
  manageable, even without SMTP.
- `GET /me/changes` has `collections`, `collection_works`, `hidden_works` and `annotations`, each row
  with `deleted` for a tombstone.

### Send to e-reader
`lettre` 0.11 with `tokio1-rustls` and the `aws-lc-rs` provider (the one reqwest already brings in);
no OpenSSL. The message is built in memory, so at most two are built at once. Tests use lettre's
stub transport; no mail is ever sent by the tests.

## Review fixes (2026-12-21, server)
A review of the access control found three problems; this is what changed (migration `0009`).

### Age ratings are normalised; unreadable ones are restricted
Ratings used to be stored as the files wrote them, so a spelling that was not on the scale
(`18+`, `R18 +`, `Adults Only 18 +`, `Mature (17+)`) counted as *unrated* and passed a limit when
`allow_unrated` was on (the default). Now:
- `domain::age` (pure) maps a text to a name of the scale by a *key* (NFKC, lower case, only letters,
  digits and `+`): `R18 +`, `r-18+`, `R 18+` are all `r18+`. `works::insert` and the startup backfill
  (`backfill_age_ratings`, like the `name_key` backfill; it also moves `updated_at`) store the
  canonical name, `NULL` for nothing or an explicit unknown, and, for text that cannot be read, the
  text itself (spaces collapsed).
- Access control compares **names only**: a limit lets a work through if its stored rating is a name
  at or below the limit, or (with `allow_unrated`) if it is unrated: `NULL`, blank, or an explicit
  `Unknown`-like text. Anything else, including a spelling nobody anticipated, is **restricted**
  for users with a limit, whatever `allow_unrated` says. An unreadable limit on a *user* (a hand
  edit of the database) is the strictest one, never "no limit". The `age_rating` filter's `unrated`
  test means the same.
- The ingest logs once per distinct text and run, and the server at startup, `unknown age rating`
  with the raw value; `works::unreadable_age_ratings` lists them. To teach the normaliser a new
  spelling add it to `domain::age`; the next start rewrites the rows.
- When an admin sets a limit on a user who had none, `allow_unrated` is turned **off** unless the
  request gives it; changing an existing limit keeps the value. (The column default stays on: it
  does nothing without a limit.) Users that already had a limit keep their value.

| Stored name (rank) | Mapped from (examples, case/space/punctuation-insensitive) |
|---|---|
| Early Childhood (0) | Kids, Kid, Children, Child, Early, EC, Preschool, Toddler |
| Everyone (1) / G (1) | Everyone, E, All Ages, All, General, 0 / G |
| Kids to Adults (2) | Kids to Adults |
| Everyone 10+ (3) / PG (3) | Everyone10+, E10+, 10+, 10, ages up to 10 / PG |
| Teen (4) | Teen, Teens, T, 13+, Teen 13+, ages 11 to 13 |
| MA15+ (5) | MA 15+, MA15, 15+, ages 14 and 15 |
| Mature 17+ (6) / M (6) | Mature (17+), Mature, M17+, 17+, ages 16 and 17 / M |
| R18+ (7) | R18 +, R-18, R |
| Adults Only 18+ (8) | 18+, 18, Adult(s), Adults Only (18 +), A18+, AO, NC-17, any text with a two-digit number of 18 or more |
| X18+ (9) | X, XXX, X18, NSFW, Explicit, Porn, Hentai (and the previous row with an `x` in front) |
| *unrated* (`NULL`) | empty, Unknown, Rating Pending, Not Rated, Unrated, NR, None, N/A, TBD |
| *restricted* (kept as text) | anything else: `Spicy`, `Mature 17+ (Manga)`, `?` |

A bare age lands on the next stricter name (`14+` is MA15+, `16+` is Mature 17+).

### The completeness test finds routes in the real router
`api/tests/access.rs` no longer reads `.route("` lines of `lib.rs`. `every_route_has_an_access_probe`
takes the routes from the real router (`api::routes()`: axum keeps every path and method and shows
them in its `Debug` output; `routes_of` parses that and refuses to answer if the format changes) and
requires: the same paths as a tolerant scan of every file of `api/src` for `.route(` (any whitespace,
line breaks and comments; `.nest(`, `.route_service(` and non-literal paths make the test fail instead
of being missed); `documented + protocol = registered` (the OpenAPI operations plus the `/opds` and
`/koreader` routes); and a probe for each. `the_route_finder_follows_any_layout` checks the parser and
the scanner against a router and a snippet written in odd layouts.

### Revoking access reaches clients (`resync`)
The sync feeds filter by what the user may see *now*, so an entry that became forbidden simply
vanished and a client kept it. `users.access_changed_at` (unix seconds) is set when an admin changes
what a user may see (role, library access, libraries, age limit, `allow_unrated`; not by a patch that
leaves them as they were). `GET /me/changes` and `GET /progress` answer **`resync: true`** when
`since > 0` and `access_changed_at >= since`, and then the answer is complete (as for `since=0`).
**Client behaviour (Android phase 7 and the web app):** when `resync` is true, delete everything held
from that feed (reviews, reads, folders, folder entries, hidden works, annotations; progress), and
the cached works, items, covers, pages and downloads of books the server no longer returns, then
store the answer and keep its `server_time`. A client that was offline simply sends its old `since`
and gets this. The check is inclusive and `server_time` is 5 seconds behind the clock, so a client
that syncs again within five seconds of a change may get a second, harmless resync.
Not covered: a work whose *own* rating or libraries change (rescan, an admin editing the library
list) is a catalogue change that clients see through the work lists, not through these feeds.

## Amendment (2026-12-21): the book page, "needs review" and my libraries

### No Inbox
The web client's Inbox page is gone: what it did for a book is in that book's gear menu
("Identify…"), and books that need a person are found in the library itself. `GET /api/v1/inbox`
is replaced by:
- the filter condition `match_state` (`needs_review`, ...), **admins only**: refused with
  `400 invalid_filter` for others, and it matches nothing when a non-admin evaluates a shared smart
  folder that uses it;
- `WorkSummary.needs_review` (always `false` for non-admins), for a badge on the cover;
- `GET /api/v1/works/{id}/match` (admin): the stored candidates, files and set-aside files of one work;
- `GET /api/v1/quarantine` (admin): the set-aside files, shown on the Libraries admin page.

### My libraries
A user can untick libraries in Settings: `GET`/`PUT /api/v1/me/libraries
{hidden_library_ids}`, table `user_hidden_libraries` (migration `0012`). It works like hiding, and
like hiding it is **not** a security boundary: a work whose visible items are all in unticked
libraries leaves the works list and search, series, Continue, smart folders and OPDS feeds unless
`include_hidden=true`; it still opens by id, and it is not marked `hidden` (that flag is about hidden
works). Normal folders list what was put in them. One function renders the rule
(`Access::shown_cond`). `LibrarySummary` has `hidden`, and `GET /me/changes` sends
`hidden_libraries`, the whole current list each time (no tombstones needed), so that an offline
client can apply it to its cache. `WorkSummary.library_ids` and `WorkDetail.library_ids` say which
libraries hold an item of the work that the viewer may access (never one they may not), so the Android
app applies the choice to its cache without asking library by library.

## Amendment (2026-12-21): gone works (ADR 0023)
The Journal promises to keep what a user wrote about a book. The purge of files missing for 30
days therefore no longer deletes a work that any user has a read, review or clipping of (deleted
ones included, so that offline clients hear of the deletion). The work stays with no items,
marked `works.gone_at`, and the libraries of its last files are remembered
(`gone_work_libraries`).

**Who sees a gone work:** only a user who has their own read, review or clipping on it, and only
through the routes about that data (Journal, history, statistics, reads, review, clippings,
changes feed, export) and its cover. It is in no catalogue, for admins neither: works, series,
folders, search, OPDS and the book page leave it out or answer 404. The age limit applies as
before, the library restriction to the remembered libraries; a restriction can therefore hide a
gone work from its owner, and a purge never shows anyone what they could not see before it.

In `db::access`: `work_cond` (catalogue) excludes gone works; `own_work_cond` and
`kept_row_cond` (for rows that are themselves what they keep; ADR 0031) add them for their keepers, and are
for queries about the viewer's own rows only. An item arriving for the work (scan, merge) clears
the mark. A clipping whose file was purged is checked against the library that file was in.

