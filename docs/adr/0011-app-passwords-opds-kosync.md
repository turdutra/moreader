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
