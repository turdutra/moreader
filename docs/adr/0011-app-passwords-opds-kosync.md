# 0011: App passwords for OPDS and KOReader sync

Status: accepted (2026-12-20)

## Context
Phase 5 adds OPDS (catalogue for reading apps) and the KOReader sync protocol. These apps cannot
do the login with session tokens: OPDS apps send HTTP Basic, KOReader sends a username and the MD5
of a password in headers. Accepting the account password there would spread it over many apps
(often on e-ink devices, over plain HTTP on the tailnet) and KOReader's MD5 key is as good as a
password for anyone who sees it.

## Decision
- Per-user **app passwords** (`app_passwords`): random, 20 characters from a 31-letter alphabet
  (about 99 bits, typeable on an e-ink reader), made by the server and shown once, with a name and a
  purpose (`opds`, `kosync` or `any`), listed with last use and revocable one by one.
- The account password is **never** accepted by `/opds` or `/koreader`, and an app password never
  works for `/api`.
- Because the secret is high-entropy, hashes are unsalted SHA-256 (as for session tokens), compared
  in constant time. For KOReader the server also stores SHA-256 of the lowercase hex MD5 of the
  secret (what `x-auth-key` carries) and compares that.
- Checks go through the login rate limiter with their own keys (`app:`, `appip:`), so failures lock
  as at login but never lock the web login. Verification is a lookup, so up to 32 checks per key may
  overlap (apps fetch covers in parallel), unlike logins (argon2).
- The routes live as modules of the `api` crate (`appauth`, `opds`, `koreader`), not as a separate
  `opds` crate: they share the file/cover streaming, the limiter and `AppState`.
  They are outside `openapi.json` (their own protocols); the app password and
  `GET /api/v1/koreader/progress` routes are inside.
- KOReader's document hash (default method: partial MD5, `util.partialMD5` in KOReader's
  `frontend/util.lua`) is stored per file in `item_files.koreader_md5`, filled lazily and cleared
  when a file's content changes. Positions are stored per (user, hash) in `kosync_progress`.

## Consequences
- Linking KOReader positions to the web reader's progress (phase 2) is a follow-up: the mapping
  endpoint exists, the two progress systems stay separate for now.
- KOReader's OPDS browser and its sync plugin are set up separately: one `any` password serves
  both, or make one per purpose to revoke them separately.
- OPDS 2.0 (JSON) and KOReader's "filename" matching can be added without changing this.

## Rejected
- Accepting the account password over Basic: one leaked device would leak the account.
- Reusing device tokens (bearer) for Basic: apps cannot create them, and users could not tell
  which app a token belongs to.
- Argon2 for app passwords: far too slow for one check per cover/download request, and pointless
  for a random secret.

## Amendment (2026-12-20): KOReader positions and web progress
- A `PUT /koreader/syncs/progress` for a document that is one of our EPUB or PDF files (hash in
  `item_files.koreader_md5`, computed on a miss) also writes the user's `progress` row for that item
  through the normal last-write-wins rule: `percent` = `percentage` x 100, `updated_at` = now, and a
  locator with `locations.totalProgression` (what the web reader restores from for an EPUB), the PDF
  page in `locations.position`, and KOReader's own `progress`/`document`/`device` in a `koreader`
  extension field.
- KOReader's pull applies only `progress` (`GotoPage(tonumber(progress))` or `GotoXPointer(progress)`
  in `kosync.koplugin/main.lua`); it needs `percentage` to exist, shows it in its prompt and decides
  who is newer from `timestamp`. A percentage alone cannot move it. So `GET` answers with the web
  reader's page (`device` "moreader web") for a **PDF** whose web row is newer than KOReader's, and
  with KOReader's own stored position for an **EPUB** (a CFI cannot be turned into an xpointer
  without rendering the book). Known limit: the web position of an EPUB reaches KOReader only after
  KOReader pushes again.
- KOReader pushes carry no client timestamp, so a push is always "now": reading further on the web
  and then closing an out-of-date book in KOReader overwrites the web position (same as two devices
  without a sync strategy).

## Amendment (2026-12-31): KOReader never moves a place backwards over another device's
This replaces the last point above. ADR 0015 (amendment 3) made it a rule that no device writes over a place another device
moved, without asking. KOReader cannot ask, and it pushes whenever a book is closed, so the server decides:

| The stored place | A push further back |
|---|---|
| written by the web, the app or another KOReader device (by the device name in the locator) | only stored as KOReader's own; the place stays |
| written by the same KOReader device | moves it: going back there was on purpose |
| of a finished book (99% or more) | moves it once the reader has moved in KOReader since its last push (reading it again); closing the book where it was does not |

- A push that is as far or further moves the place, as before. The check and the write are one statement
  (`db::progress::put_from_koreader`).
- For a **PDF**, KOReader is still offered the page that was kept, although its own push is newer.
- What it costs: going back on purpose in KOReader, after reading further elsewhere, does not reach the other devices until KOReader
  is past that place, or the place is moved there.
- The two programs count percent differently, so a push from the same page can be a little behind. It is then left out, and the web's
  place is the more exact one anyway.

## Amendment (2027-01-01): KOReader's places in EPUBs, both ways
Slice 4 of [ADR 0039](0039-ideas-from-similar-apps.md). It replaces, for EPUB, the percentage of the
first amendment and the "percent" comparison of the second.

**The format** (`domain::xpointer`, no IO; facts from reading crengine, KOReader, Readest and BookOrbit,
no code taken): `/body/DocFragment[N]/body/p[4]/text()[K].M`. `N` counts the spine from 1, `linear="no"`
too; indexes count same-name siblings; `text()[K]` is the K-th text node directly in the element; `M`
counts code points after white space was collapsed, `pre` and `code` excepted. A book opened first in a
KOReader before August 2026 has no index where there is one such sibling; a later one has `[1]` on every
step, `/body[1]/DocFragment[3]/body[1]/...`. Both are read; we write an index on every step below `body`.

**KOReader to moreader.** A push whose pointer is found writes a locator with `href` (the chapter's
path in the zip), `locations.progression` (code points of the chapter), `locations.totalProgression`,
`text.before/after`, and KOReader's own fields in `koreader`.

- `totalProgression` is counted as foliate-js does (`SectionProgress`): entries weighted by their
  uncompressed size, `linear="no"` as nothing. `percent` of the row is that x 100, but from 99% of
  KOReader's own percentage on, KOReader's: ours is the start of the page, and the last page would never
  finish the book. Below that ours is capped under 99.
- The web reader opens a locator without a CFI at `href` + `progression` (`restoreTarget`), and so does
  the app (`toReadiumLocator`); both use `totalProgression` only without them. No client changed.
  Both read `progression` as a share of the chapter's *pages*, so a page off is possible where a
  chapter has large pictures.
- The app's own percent is counted by Readium (by positions), so it differs a little from the web's
  and ours.

**moreader to KOReader.** `GET` answers a pointer when the row was written by the web or the app, and it
is newer than KOReader's record or further on in the book: `device` is the session's device name,
`device_id` `moreader-web`, `percentage` and `timestamp` the row's. The place comes from the CFI (the
web), else the words of the locator, else `progression` (the app), from the start of the word. A CFI is
not used in a chapter with elements the web reader removes (scripts, frames, forms), as its indexes
are then not the file's.

**The push that follows a jump.** KOReader keeps the pointer it was sent as its position and pushes it
when the book is closed (`onGotoXPointer` in `readerrolling.lua`). A push equal to the pointer of the
web's or the app's row changes nothing there, so their more exact locator stays.

**Never backwards.** When the book gives both places, the pushed one is behind if it is in an earlier
spine entry or earlier in the same one; percent is used only when one of them is not known, or the
row changed while the book was read.

**Not sure, and then as before** (percentage one way, KOReader's own position the other): the chapter is
not well-formed XHTML, over 16 MiB, 500,000 nodes or 200 levels; no such element; an offset past the
text; `text()` next to a comment or CDATA, or after a text of 8192 characters or more (crengine cuts
those; a pointer *to* KOReader then names the element only); a spine entry before the chapter that is
not XHTML or is missing; crengine's made-up boxes (`autoBoxing`, ...) of old DOM versions; MOBI and
FB2, whose pointers have other roots. A file is read off the async threads, two at a time, only its
package document and the chapter; the spines of the last 32 books are kept. On Frankenstein (the
largest EPUB fixture) a debug build took about 10 ms for a push or a pull.

**Checked against crengine, not on a device.** Readest (AGPL) has recorded what the real engine answers for
words of two books, in both ways of writing indexes. Our conversion gave the same place for all 1,507 of
them, both ways (2027-01-01, by hand: the data is not ours to keep here). They cover headings, nested inline
tags, blank text nodes and Japanese ruby, not tables, lists or a spine with entries that are no pages. Not
tried: a real KOReader, and so the jump itself and what it pushes afterwards.
