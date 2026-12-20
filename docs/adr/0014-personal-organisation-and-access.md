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
