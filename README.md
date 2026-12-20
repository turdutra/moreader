# moreader

A self-hosted server for ebooks and audiobooks, with a web client and an Android app.
Runs as one Docker container on TrueNAS SCALE.

**Status:** phase 1 started (database layer and accounts in place). See [PLAN.md](PLAN.md) for the scope and plan,
[PROGRESS.md](PROGRESS.md) for the current state, and [docs/adr/](docs/adr/) for decisions.

## Develop

Needs Rust (stable, via rustup), Node.js 24 or later with npm 11, [`just`](https://github.com/casey/just)
and Python 3. Node is only needed to build the web client; the server binary has no Node at runtime.

```sh
just              # list the commands
just web-install  # install the web client dependencies (npm ci)
just web-build    # build the web client into web/build
just dev          # run the server on http://localhost:8080 (serves the UI built into it)
just web-dev      # web client dev server on http://localhost:5173 with hot reload (proxies /api to :8080)
just web-check    # type-check the web client
just test         # web client and server tests
just lint         # formatting, lints, svelte-check, openapi.json and generated TS types up to date
just openapi      # regenerate openapi.json and web/src/lib/api/schema.d.ts after changing the API
just fixtures     # download the public domain test library (about 10 MB)
```

The server embeds `web/build` when it is compiled (`server/crates/webui`). Without a web build it
still compiles and serves a page that says to run `just web-build`; run it, then rebuild the
server (`just dev` does that). Release builds (Docker, CI) set `MOREADER_REQUIRE_WEB=1`, which makes
a missing `web/build` a build error instead of embedding the placeholder.

## Run on TrueNAS

Push to `main` on GitHub: the `image` workflow publishes `ghcr.io/<owner>/moreader:latest`.
Then install [compose.yaml](compose.yaml) as a custom app (change the paths and the owner first).
Reach it from phones over Tailscale (ADR 0005).

## Configuration

| Variable | Default | What |
|----------|---------|------|
| `MOREADER_BIND` | `0.0.0.0:8080` | Address the server listens on |
| `MOREADER_CONFIG_DIR` | `/config` | Writable state folder, created if missing. Holds the SQLite database `moreader.db` (back it up; ZFS snapshots work). `just dev` uses `./dev-config`. |
| `MOREADER_ADMIN_USER`, `MOREADER_ADMIN_PASSWORD` | unset | Create the first admin at startup. Used only while there are no users; ignored (and can be removed) afterwards. Set both or neither. |
| `MOREADER_TRUST_PROXY` | off | Set to `1` when a reverse proxy such as `tailscale serve` is in front: `X-Forwarded-For` is then used as the client address for the login rate limit. Leave it off when clients connect directly. |
| `MOREADER_LIBRARIES` | unset | Library folders to create at startup, e.g. `Books=/books,Audiobooks=/audiobooks`. See [Libraries](#libraries). |
| `MOREADER_MATCH_THRESHOLD` | `0.85` | Score (0 to 1) a metadata candidate needs to be applied without asking. Below it, or when two different books are close, the book goes to the Inbox. See [Metadata matching](#metadata-matching). |
| `MOREADER_AUTO_MATCH` | on | Set to `0`, `false` or `off` to stop the background job that asks the metadata providers about new books after each scan. Matching by hand still works. |
| `MOREADER_HARDCOVER_TOKEN` | unset | Hardcover API token. Hardcover is off without it. |
| `MOREADER_GOOGLE_BOOKS_KEY` | unset | Google Books API key. Without one Google Books is usually rate limited. Open Library and Audnexus need no key. |
| `MOREADER_RESCAN_MINUTES` | `360` | Every library is scanned at startup and then every this many minutes. `0` turns the periodic rescan off (a scan can still be requested by an admin). See [Scanning](#scanning). |
| `RUST_LOG` | `info` | Log level |

## Accounts and first start

A new server has no users. Create the first admin in one of two ways:

1. **Environment** (good for compose): set `MOREADER_ADMIN_USER` and `MOREADER_ADMIN_PASSWORD`
   (password of at least 8 characters). The admin is created at startup if the database has no
   users, and the variables are ignored from then on.
2. **`POST /api/v1/setup`** with `{"username": "...", "password": "..."}`. It works only while there
   are no users (`GET /api/v1/info` says `"setup_required": true`) and answers `409` forever
   after. The web client shows a setup page for this.

Admins create the other users (`POST /api/v1/users`); there is no public sign-up. Anyone can change
their own password (`PUT /api/v1/auth/password`, which signs out their other devices).

How clients sign in (details in `openapi.json`):

- `POST /api/v1/auth/login` with `{username, password, device_name?}` returns `{token, user}` and also
  sets the `moreader_session` cookie. Each login is one *device* (session), listed at
  `GET /api/v1/auth/devices` and revoked with `DELETE /api/v1/auth/devices/{id}` or
  `POST /api/v1/auth/logout`.
- **Android / scripts:** send `Authorization: Bearer <token>`.
- **Web:** the browser keeps the HttpOnly, `SameSite=Lax` cookie (`Secure` when the request came over
  HTTPS, as reported by `X-Forwarded-Proto`). Because browsers attach cookies by themselves,
  every cookie-authenticated request other than GET/HEAD/OPTIONS must also send an
  `X-Requested-With` header (any non-empty value, the web client sends `moreader`), otherwise the
  server answers `403 csrf`. GET endpoints never change anything.
- Tokens are 256 random bits; the server stores only their SHA-256. A session unused for 90 days is
  signed out. Passwords are hashed with argon2id.
- After 5 failed logins for the same username from the same address, further attempts get
  `429` with `Retry-After` (30 s, doubling per extra failure, at most 15 min), even with the right
  password. The counters live in memory and reset on restart.
- Errors are always `{"error": "<code>", "message": "<text>"}`.

## Libraries

A *library* is a folder the server reads (a mounted dataset such as `/books`). The server never
writes to it. Add libraries in one of two ways:

1. **Environment:** `MOREADER_LIBRARIES` is a comma-separated list of `Name=/path` entries, each
   optionally followed by `|ebooks`, `|audiobooks` or `|mixed` (only a hint for the scanner):
   `MOREADER_LIBRARIES="Books=/books|ebooks,Audiobooks=/audiobooks"`. Entries whose folder is
   already a library are skipped, so the variable can stay set. A folder that does not exist, is
   not a directory or nests inside another library stops the server with a message naming it
   (names and paths cannot contain commas). A library you delete (see below) comes back at the
   next start while its entry is still there.
2. **API (admin):** `POST /api/v1/libraries` with `{"name", "root", "kind_hint"?}`; `GET` lists them
   with their item counts, `PATCH /api/v1/libraries/{id}` renames one or points it at a new folder
   (when the mount moved, the books keep their relative paths), and `DELETE` removes a library
   that has no items (one with books is refused with `409 library_not_empty`: deleting it would
   drop the books, and later their progress and reviews).

A root must be an absolute path of an existing, readable directory. Two libraries cannot share a
root or be nested (`409 root_in_use` / `root_overlaps`), because the same book would be found twice.
### Scanning

The server reads the library folders (read-only: it never writes to, moves or deletes your files)
and keeps what it finds in the database. Books are recognised by their content, not their path
([ADR 0004](docs/adr/0004-scanner-content-first.md)): move or rename a file and it keeps its
ratings and progress.

- **At startup** every library is scanned, after `MOREADER_LIBRARIES` has been applied. The web UI
  and API are available while it runs; books appear as they are found.
- **Rescan:** every `MOREADER_RESCAN_MINUTES` minutes (default 360, that is every 6 hours; `0`
  turns it off). The folders are not watched, so a book you add shows up at the next rescan, or
  at once if an admin asks for a scan.
- **On request:** `POST /api/v1/libraries/{id}/scan` (admin) answers `202` and scans in the
  background; `GET /api/v1/libraries/{id}/scan` (admin) reports `state` (`idle`, `queued` or
  `running`), when the last scan started and finished, what it found (`last_summary`: new works,
  files unchanged, moved, missing, ...) and why it failed, if it did (`last_error`). It is kept in
  memory, so it is empty after a restart until the startup scan has run.
- **One scan at a time.** A library that is already waiting for its scan is not queued twice; a
  request made while it is being scanned makes it scan once more afterwards.
- **A file modified in the last minute is skipped** (a copy may still be in progress) and picked
  up by the next scan. Whatever the server stored for files or folders it could not read, or chose
  not to read (a symlinked folder, nesting deeper than 32 levels), is left exactly as it was.
- **Missing files** (moved out of the library, or the share is not mounted) are marked missing, not
  deleted. If the library folder itself cannot be read, the scan fails (`last_error`) and nothing
  is marked. Items missing for more than 30 days are purged once a day, together with the works
  left without any item; until then putting the file back restores the item with its history.
- Failures never stop the server: each is logged and shown in `last_error`. Every scan logs a
  one-line summary at `info` level; the details of single files are at `debug`.

### Metadata matching

After a scan the server looks up the books it has not matched yet at the metadata providers (Open
Library, Google Books, Hardcover, Audnexus: [docs/providers.md](docs/providers.md)), one book at a
time and slowly, in a background task that never delays a scan. Titles and authors of your books
are sent to those services (no other data, a generic `User-Agent`); set `MOREADER_AUTO_MATCH=0` to
keep that from happening on its own.

- An **ISBN or ASIN** found in the file is looked up first. Otherwise a title and author search
  runs across the providers and every candidate gets a score (0 to 1).
- A candidate is **applied automatically** when its score is at least `MOREADER_MATCH_THRESHOLD`
  (default 0.85) and it is clearly ahead (0.05) of the best *different* book. Otherwise the best
  candidates are stored and the book waits in the **Inbox** (`/inbox`, admins: a badge in the menu
  counts them). There you accept a candidate, search by hand, try again, or say "no match".
- Applying a candidate fills empty fields and overwrites the others (title, subtitle, description,
  series and position, language, year, ISBN/ASIN, authors, narrators) and downloads the cover (at
  most 8 MB, JPEG, PNG, WebP or GIF). The provider's record is kept in the database
  (`metadata_sources`). **Nothing is ever written to your book files.**
- **Editing and locks:** on a book's page an admin can edit the fields, upload a cover, match again,
  merge another book into this one, or split a format off into its own book. A field you edit (or a
  cover you upload) is **locked** and matching never changes it; tick the field to unlock it.
- If a provider is down or rate limits us, the book is tried again later (5 minutes, then twice as
  long each time, at most a day) and goes to the Inbox after 6 failures. What is left to do is in
  the database, so a restart resumes where it stopped.

## Reading apps: OPDS and KOReader

Apps that cannot do the token login (KOReader, Moon+ Reader, Librera, ...) use **app passwords**:
open *Settings → Apps and devices* in the web client, give the app a name, choose what it is for
and copy the password (20 letters and digits, **shown once**). Each app gets its own, and *Revoke*
ends it at once. An app password never works for the web or REST API, and the account password is
never accepted by the protocols below. Failed attempts are rate limited like logins (separate
counters, so a misconfigured app cannot lock you out of the website).

Use the address you reach moreader at (`http://truenas:8080`, or the `tailscale serve` name):

| App | Setting | Value |
|-----|---------|-------|
| any OPDS app | catalogue URL | `<server>/opds` |
| any OPDS app | login | your username and an app password (HTTP Basic) |
| KOReader, browse | *Search → OPDS catalog → add* | `<server>/opds`, your username, an app password |
| KOReader, sync | *Tools → Progress sync → Custom sync server* | `<server>/koreader` |
| KOReader, sync | *Register / Login* | your username and an app password, then press **Login** |

**OPDS 1.2** (Atom) feeds: `/opds` (start), `/opds/new` (recently added), `/opds/all` (by title),
`/opds/authors[/{id}]`, `/opds/series[/{id}]`, `/opds/search?q=` with its OpenSearch description
`/opds/opensearch.xml`. Long lists are paged 50 at a time (`?page=N`, with `first`/`previous`/
`next`/`last` links). Entries carry title, authors, language, ISBN, description (with the series),
cover and thumbnail, and one acquisition link per file with its MIME type (`application/epub+zip`,
`application/pdf`). Audiobooks are offered as one link per audio file (`audio/mpeg`, `audio/mp4`,
...), titled with the file name: few OPDS apps play them, but they can download them. Covers and
downloads are served under `/opds/works/{id}/cover` and `/opds/files/{id}/content` (same `Range`
support as the REST file route), because apps cannot use `/api`. OPDS 2.0 (JSON) is not offered.

**KOReader sync** implements KOReader's `kosync` protocol: `GET /koreader/users/auth`,
`PUT /koreader/syncs/progress`, `GET /koreader/syncs/progress/{document}`. KOReader sends the
username and the MD5 of the password in `x-auth-user`/`x-auth-key`; the server stores a hash of
that for each app password. *Register* is refused (403, with a hint): accounts are made in
moreader. KOReader names a book by a hash of the file; with the default *Binary* matching
method that is its partial MD5, which moreader computes for EPUB and PDF files (lazily, when
`GET /api/v1/koreader/progress` asks) so each position can be linked to the book it belongs to.
Linking it to the web reader's own progress is not done yet. The *Filename* matching method
works for syncing between KOReader devices but cannot be linked to a book.

The OPDS and KOReader routes are protocols of their own and not part of `openapi.json`; the app
password routes (`/api/v1/auth/app-passwords`) and `GET /api/v1/koreader/progress` are.

## API overview

All routes are in `openapi.json` (the contract); every one below needs a session (bearer token or
cookie) and answers errors as `{"error", "message"}`.

| Route | What |
|-------|------|
| `GET /api/v1/works?limit&offset&q&library_id&kind` | One page of works ordered by title, with `total`. `q`: every word must appear (case-insensitive) in the title, subtitle or a credited name. `kind`: `epub`, `pdf` or `audio`. |
| `GET /api/v1/works/{id}` | One work: titles, series, authors/narrators, ISBN/ASIN, its items (kind, duration, pages, files count, missing) and `cover_url`. |
| `GET /api/v1/works/{id}/cover?size=thumb\|full` | The cover image (`thumb` is a cached JPEG about 300 px wide). `ETag` + `Cache-Control: private, max-age=3600`; `404 no_cover` if there is none. |
| `GET /api/v1/items/{id}/files` | The files of an item in play order: relative path, size, track, duration. |
| `GET /api/v1/files/{id}/content[?download=1]` | The file itself, with one `Range` (`206`, `416`), `ETag`, `Last-Modified`. `404 file_missing` if it is gone from the disk. |
| `/api/v1/libraries…` | Library configuration, scan requests and scan status (admin). |
| `GET /api/v1/inbox?limit&offset` | Admin. Books that need a person, oldest first, with their files and candidates; `total` is the badge count (`limit=0` asks only for it). |
| `POST /api/v1/works/{id}/match` | Admin. Look the book up again; answers what happened and the book. |
| `GET /api/v1/works/{id}/candidates?q&author` | Admin. Search the providers by hand. Nothing is stored. |
| `POST /api/v1/works/{id}/apply` | Admin. `{provider, external_id}`: apply that candidate (it comes from the Inbox or a recent search). |
| `POST /api/v1/works/{id}/no-match` | Admin. Leave the Inbox; the background job skips the book. |
| `PATCH /api/v1/works/{id}` | Admin. Edit fields (they become locked); `unlock` lists fields to give back. |
| `POST /api/v1/works/{id}/cover` | Admin. Multipart upload (`file`), at most 8 MiB; the cover is locked. |
| `POST /api/v1/works/merge` | Admin. `{into, from: [...]}`: move the items of the other books into one and delete the others. |
| `POST /api/v1/items/{id}/split` | Admin. Move an item into a new book that copies the metadata. |
| `GET /api/v1/candidates/cover` | Admin. A candidate's cover, fetched by the server (the browser never contacts a provider). |
| `/api/v1/auth/app-passwords` | List, create (`POST`, the secret is in the answer only) and revoke (`DELETE /{id}`) your app passwords. |
| `GET /api/v1/koreader/progress` | Your KOReader sync positions, each linked to its file, item and work when known. |

The two media routes also work as `<img src>` and `<audio src>`: the session cookie is enough for
GET requests. Stored paths are relative to the library root and are resolved safely: `..`, absolute
paths and symlinks leading outside the library are refused (`403 path_outside_library`).
Covers live in `<config>/covers/`.

## Layout

| Path | What |
|------|------|
| `server/` | Rust workspace: `crates/domain` (types, no IO), `crates/db` (SQLite, migrations, queries), `crates/metadata` (providers, scoring), `crates/matcher` (matching service and background job), `crates/api` (HTTP routes), `crates/webui` (serves the embedded web client), `moreader` (the binary) |
| `web/` | Web client: TypeScript + SvelteKit, static build (ADR 0001). `src/lib/api/schema.d.ts` is generated |
| `openapi.json` | The API contract, generated from the server code |
| `fixtures/` | Downloader for the test library |
| `docs/adr/` | Decision records |
