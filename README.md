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
just i18n         # regenerate the web messages and the Android strings.xml after changing i18n/*.json
just rss-check    # memory budget of a release build (Linux; after `just fixtures`)
just audit        # dependency checks as in CI (needs cargo-deny and the network)
just fixtures     # download the public domain test library (about 10 MB)
just build-dict lang=en targets=pt   # build an offline dictionary (see below)
```

The server embeds `web/build` when it is compiled (`server/crates/webui`). Without a web build it
still compiles and serves a page that says to run `just web-build`; run it, then rebuild the
server (`just dev` does that). Release builds (Docker, CI) set `MOREADER_REQUIRE_WEB=1`, which makes
a missing `web/build` a build error instead of embedding the placeholder.

## Languages

The web client and the Android app are in English and Brazilian Portuguese. The web client follows
the browser's language (or the choice in Settings); the app follows the phone's (or the choice on its
Languages screen). The server's own messages are English; the clients word the errors they know.
The messages live in [`i18n/`](i18n/README.md), one file per language, and every change ships both.

## Your settings follow your account

The language, the appearance (system, light or dark), the language to translate into and the
dictionaries you want are saved with your account ([ADR 0025](docs/adr/0025-account-settings-and-first-login.md)).
A new account is asked for them once, on its first sign-in (web or app; "Skip" is fine). Change them
later in the web Settings, or on the app's Menu tab (Languages and Appearance). Every device
applies them at sign-in; other devices pick up a change at their next start or sync. Accounts that
existed before this are not asked.

## Run on TrueNAS

The defaults assume a home NAS that you and your family reach over Tailscale
([ADR 0005](docs/adr/0005-remote-access-tailscale.md), [ADR 0018](docs/adr/0018-deployment-defaults.md)).

1. **Publish a release.** Push to `main` publishes `ghcr.io/<owner>/moreader:latest` (for testing);
   a tag such as `v0.1.0` publishes `0.1.0` and `0.1`. [compose.yaml](compose.yaml) is pinned to
   `0.1.0`, so that tag must exist before the first install.
2. **Datasets.** The container runs as `568:568` (the TrueNAS `apps` user): it needs to read the
   library datasets and to write the config dataset. It never writes to the libraries, unless you
   allow [deleting books](#deleting-books).
3. **Install.** Change the image owner and the three host paths in [compose.yaml](compose.yaml), then
   Apps → Discover Apps → ⋮ → Install via YAML.
4. **Reach it.** The port is published on the NAS's loopback only, so nothing on the LAN can talk to
   the server in plain HTTP. Put `tailscale serve` in front of it (HTTPS certificates must be enabled
   for the tailnet):

   ```sh
   tailscale serve --bg http://127.0.0.1:8080   # then https://<nas>.<tailnet>.ts.net
   ```

   With the TrueNAS Tailscale app this needs *Host Network*. If you do not want `tailscale serve`,
   replace `127.0.0.1` in `ports` with the NAS's Tailscale IP (`tailscale ip -4`), remove
   `MOREADER_TRUST_PROXY`, and use `http://<that IP>:8080`. Do not publish `"8080:8080"`.
5. **Create the admin.** The setup page asks for a one-time code from the server's log or config
   folder ([Accounts and first start](#accounts-and-first-start)).

**Update:** read what changed, snapshot the config dataset, raise the version in compose.yaml and
redeploy. **Roll back:** put the old version back; if the newer one migrated the database, restore the
snapshot too (an older server does not open a newer database). A restored database knows nothing of what came
after the snapshot. The server notices when the Android app syncs, and the app asks once whether to send back
the reviews, reads, highlights, shelves and places that it still has
([ADR 0038](docs/adr/0038-a-restored-database.md)). What was written in the browser since the snapshot and never reached
a phone is gone, and so is what is on a phone that signed in after it: that one is signed out. Sign-ins revoked since
the snapshot work again: use "Sign out everywhere".

**What the container may do:** run as an unprivileged user with no capabilities and no way to gain
privileges, write to `/config` and a small in-memory `/tmp` and nowhere else, use at most 1 GiB of
memory and 256 threads. The image holds the server binary on a distroless base: there is no shell to
`docker exec` into. If the app is killed for running out of memory, raise `mem_limit`.

**Coming from an earlier compose.yaml:** the port used to be open on every interface. Copy the new
hardening and `ports` settings. If `/config` was ever written by a container running as root, give it
back to the app user once: `chown -R 568:568 <config dataset>`.

## Configuration

| Variable | Default | What |
|----------|---------|------|
| `MOREADER_BIND` | `0.0.0.0:8080` | Address the server listens on |
| `MOREADER_CONFIG_DIR` | `/config` | Writable state folder, created if missing. Holds the SQLite database `moreader.db` (back it up; ZFS snapshots work). `just dev` uses `./dev-config`. |
| `MOREADER_ADMIN_USER`, `MOREADER_ADMIN_PASSWORD` | unset | Create the first admin at startup. Used only while there are no users; ignored (and can be removed) afterwards. Set both or neither. |
| `MOREADER_APP_PASSWORD_MAX_IDLE_DAYS` | unset (never) | Revoke app passwords (OPDS, KOReader) that have not been used for this many days. `0` is the same as unset. Checked at startup and once a day. |
| `MOREADER_TRUST_PROXY` | off | Set to `1` when a reverse proxy such as `tailscale serve` is in front: `X-Forwarded-For` is then used as the client address for the login rate limit. Leave it off when clients connect directly. |
| `MOREADER_LIBRARIES` | unset | Library folders to create at startup, e.g. `Books=/books,Audiobooks=/audiobooks`. See [Libraries](#libraries). |
| `MOREADER_MATCH_THRESHOLD` | `0.85` | Score (0 to 1) a metadata candidate needs to be applied without asking. Below it, or when two different books are close, the book needs review. See [Metadata matching](#metadata-matching). |
| `MOREADER_AUTO_MATCH` | on | Set to `0`, `false` or `off` to stop the background job that asks the metadata providers about new books after each scan. Matching by hand still works. |
| `MOREADER_ANILIST` | on | Set to `0`, `false` or `off` to turn AniList off. It gives manga, manhwa and manhua their description, genres, authors and similar series; only the title of a series is sent, without a key. |
| `MOREADER_HARDCOVER_TOKEN` | unset | Hardcover API token. Hardcover is off without it. |
| `MOREADER_GOOGLE_BOOKS_KEY` | unset | Google Books API key. Google Books is off without it (anonymous requests are nearly always rate limited). Open Library and Audnexus need no key. |
| `MOREADER_RESCAN_MINUTES` | `360` | Every library is scanned at startup and then every this many minutes. `0` turns the periodic rescan off (a scan can still be requested by an admin). See [Scanning](#scanning). |
| `MOREADER_SMTP_HOST`, `MOREADER_SMTP_PORT`, `MOREADER_SMTP_USER`, `MOREADER_SMTP_PASSWORD`, `MOREADER_SMTP_FROM` | unset | The mail server for [Send to e-reader](#send-to-e-reader). Off without `MOREADER_SMTP_HOST`. `MOREADER_SMTP_FROM` (the sender, `books@example.org` or `Name <books@example.org>`) is required; user and password go together or not at all; the port defaults to 587. |
| `MOREADER_SMTP_SECURITY` | `starttls` (`tls` on port 465) | `starttls`, `tls` (from the first byte) or `none` (a relay on your own network only). |
| `MOREADER_SEND_MAX_MB` | `50` | The biggest file that may be mailed to an e-reader (1 to 1024). |
| `MOREADER_PAGE_CACHE_MB` | `2048` | Disk the cache of comic pages (`<config>/cache/pages`) may use. Also the biggest 7z or RAR comic, unpacked, that can be read (see [Memory and limits](#memory-and-limits)). |
| `MOREADER_WATCH` | on | The library folders are watched and a library is scanned soon after its files change. Set to `0`, `false` or `off` to turn it off. See [Scanning](#scanning). |
| `MOREADER_FULL_RESCAN` | off | Set to `1` to make the startup scan read every file again, not only new and changed ones. See [Scanning](#scanning). |
| `MOREADER_PDF_MAX_MB` | `64` | The biggest PDF loaded into memory for its title and page count. Of a bigger one only the end is read. |
| `MOREADER_PARSE_TIMEOUT_SECS` | `60` | A file whose parser takes longer is set aside. |
| `MOREADER_LIBRETRANSLATE_URL` | unset | Your own [LibreTranslate](#translation-optional) server, e.g. `http://libretranslate:5000`. Turns on translation in the web reader. |
| `MOREADER_LIBRETRANSLATE_KEY` | unset | Its API key, if it asks for one. |
| `MOREADER_ALIGN_THREADS` | half the cores, at most `4` | Threads [Follow the voice](#follow-the-voice) uses while it aligns a book. |
| `MOREADER_ALIGN_MEMORY_MB` | `600` | The most memory it may take then, beside the server's. |
| `RUST_LOG` | `info` | Log level |

## Memory and limits

The server is meant to share a NAS with other things. On the test fixtures it uses about 30 MB while
scanning and afterwards; CI fails if the scan passes 80 MB or the server holds more than 45 MB
after being used (`just rss-check`, [ADR 0018](docs/adr/0018-deployment-defaults.md)).

- **Comic pages:** a page may be at most 32 MiB. `?width=` scales it down if decoding it fits in
  about 88 MiB (24 megapixels for a JPEG or an RGB PNG); a bigger page is sent as it is.
- **CBZ opens fastest.** What the directory of an archive says is kept in the page cache, so only the
  first opening looks for it. That takes two short reads in a CBZ or CB7, and one per page in a CBT or CBR:
  some seconds on a disk that turns ([ADR 0037](docs/adr/0037-the-first-page.md)).
- **7z and RAR comics** are unpacked into the page cache, one at a time for the whole server (a
  second one waits, and gets `503` with `Retry-After` after 30 seconds). One that unpacks to more
  than `MOREADER_PAGE_CACHE_MB` is refused (`comic_too_large`): repack it as CBZ or raise the limit.
- **`mem_limit` (1 GiB in compose.yaml)** is well above normal use and leaves room for the worst
  files: a 7z or RAR may ask for a 256 MiB decoder dictionary.
- The image sets `MALLOC_ARENA_MAX=2`, `MALLOC_MMAP_THRESHOLD_=1048576` and
  `MALLOC_TRIM_THRESHOLD_=1048576` (the last two end in an underscore), without which glibc keeps up
  to hundreds of MB after busy moments. Set them too if you run the binary outside the image.

## Accounts and first start

A new server has no users. Create the first admin in one of two ways:

1. **Environment** (good for compose): set `MOREADER_ADMIN_USER` and `MOREADER_ADMIN_PASSWORD`
   (password of at least 8 characters). The admin is created at startup if the database has no
   users, and the variables are ignored from then on.
2. **The setup page** of the web client (`POST /api/v1/setup` with
   `{"setup_code": "...", "username": "...", "password": "..."}`). It works only while there are no
   users (`GET /api/v1/info` says `"setup_required": true`), answers `409` forever after, and asks
   for the **setup code** so that nobody else who reaches the port can claim the server first. A
   server that starts without users makes a new code and shows it in two places:
   - its log: `docker logs moreader` (on TrueNAS: Apps → moreader → the container's logs);
   - the file `setup-code.txt` in the config folder (`<config dataset>/setup-code.txt`), readable
     only by the server's user (`sudo cat` it).

   Case, spaces and dashes do not matter. The file is deleted when the setup succeeds, and every
   start before that makes a new code. Five wrong codes from one address lock it out for a while.

Admins create the other users (`POST /api/v1/users`) or send them an **invite link**; there is no
public sign-up. Anyone can change their own password (`PUT /api/v1/auth/password`, which signs out
their other devices).

**Invite links** (ADR 0021). Under Admin → Users, "Create invite link" makes a link that lasts 1, 7
or 30 days, optionally with library access and an age limit. It is shown once. Whoever opens it (on
a network that reaches the server) chooses a name and a password and gets **one** `user` account;
after that the link is dead. In the Android app: "I have an invite link" on the first screen, or
"Open in the app" on the web page. Open invites can be revoked from the same place. Send the link
over a channel only that person reads: the first to use it gets the account.

**Forgotten password, lost phone.** On the Admin page an admin can, for any *other* user:

- **Reset password** (`POST /api/v1/users/{id}/password`): set a new one, or a generated temporary
  one that is shown once. All the user's sessions end.
- **Sign out all devices** (`POST /api/v1/users/{id}/sign-out`).

Under Settings everyone can sign out all their other devices, or all devices including this one
(`DELETE /api/v1/auth/devices?keep_current=true|false`).

**App passwords are not sessions:** they keep working after a password change, a reset or a
sign-out. Both admin actions revoke them too if you tick the box (`"revoke_app_passwords": true`),
which a lost device with a reading app on it calls for. Who reset or signed out whom is logged.

An admin who forgot their own password needs a second admin to reset it.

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
  signed out (and its row is deleted at the next startup or daily clean-up). Passwords are hashed
  with argon2id.
- After 5 failed logins for the same username from the same address, further attempts get
  `429` with `Retry-After` (30 s, doubling per extra failure, at most 15 min), even with the right
  password. The counters live in memory and reset on restart.
- Errors are always `{"error": "<code>", "message": "<text>"}`.

## Libraries

A *library* is a folder the server reads (a mounted dataset such as `/books`). The server never
writes to it, unless you allow [deleting books](#deleting-books) there. Add libraries in one of two ways:

1. **Environment:** `MOREADER_LIBRARIES` is a comma-separated list of `Name=/path` entries, each
   optionally followed by `|ebooks`, `|audiobooks` or `|mixed` (only a hint for the scanner):
   `MOREADER_LIBRARIES="Books=/books|ebooks,Audiobooks=/audiobooks"`. Entries whose folder is
   already a library are skipped, so the variable can stay set, also while that folder is not
   mounted. A new folder that does not exist, is not a directory or nests inside another library
   stops the server with a message naming it (names and paths cannot contain commas). A library you delete (see below) comes back at the
   next start while its entry is still there.
2. **API (admin):** `POST /api/v1/libraries` with `{"name", "root", "kind_hint"?}`; `GET` lists them
   with their item counts, `PATCH /api/v1/libraries/{id}` renames one or points it at a new folder
   (when the mount moved, the books keep their relative paths), and `DELETE` removes a library
   that has no items (one with books is refused with `409 library_not_empty`: deleting it would
   drop the books, and later their progress and reviews).

A root must be an absolute path of an existing, readable directory. Two libraries cannot share a
root or be nested (`409 root_in_use` / `root_overlaps`), because the same book would be found twice.

### Scanning

The server reads the library folders (a scan never writes to, moves or deletes your files) and keeps what it finds in the database. Books are recognised by their content, not their path
([ADR 0004](docs/adr/0004-scanner-content-first.md)): move or rename a file and it keeps its
ratings and progress.

- **At startup** every library is scanned, after `MOREADER_LIBRARIES` has been applied. The web UI
  and API are available while it runs; books appear as they are found.
- **Watching:** the server watches the library folders (inotify) and scans a library when its files
  have been quiet for 30 seconds, after 10 minutes of steady changes anyway. A book you copy in shows
  up after about a minute. Hidden files and folders, reads, and what the server moves itself ask for
  no scan. `MOREADER_WATCH=0` turns it off.
  - **Network shares:** what *other machines* write to an NFS or SMB share is not reported to the
    server. Only changes made on the machine the server runs on are seen; the rest waits for the
    rescan. When the server has the disks and shares them out itself (an SMB or NFS share of the
    NAS it runs on), what other machines write there arrives through the local file system and is
    seen.
  - **inotify limits:** each folder takes one watch. When the host has none left
    (`sysctl fs.inotify.max_user_watches`), the log says so once, the library is scanned by the rescan
    only, and watching is tried again every 10 minutes. The same goes for a folder that is gone or not
    mounted.
- **Rescan:** every `MOREADER_RESCAN_MINUTES` minutes (default 360, that is every 6 hours; `0`
  turns it off). It finds what watching cannot, so leave it on. An admin can also ask for a scan.
- **On request:** `POST /api/v1/libraries/{id}/scan` (admin) answers `202` and scans in the
  background; `GET /api/v1/libraries/{id}/scan` (admin) reports `state` (`idle`, `queued` or
  `running`), when the last scan started and finished, what it found (`last_summary`: new works,
  files unchanged, moved, missing, ...) and why it failed, if it did (`last_error`). It is kept in
  memory, so it is empty after a restart until the startup scan has run.
- **One scan at a time.** A library that is already waiting for its scan is not queued twice; a
  request made while it is being scanned makes it scan once more afterwards.
- **Only new and changed files are read** (by size, modification time and inode). *Full rescan* on a
  library (`?full=true`), or `MOREADER_FULL_RESCAN=1` at startup, reads every file again.
- **A file that hangs a parser** (`MOREADER_PARSE_TIMEOUT_SECS`) is set aside at once, and one the
  server died on **twice** (the same content, with no finished scan of the library in between) is
  too: one death may be the machine's fault. Scans skip these files; the admin screen lists them
  with a *Retry* button (`POST /api/v1/quarantine/{id}/retry`,
  [ADR 0017](docs/adr/0017-parser-isolation.md)).
- **A file modified in the last minute is skipped** (a copy may still be in progress). With
  watching on, the library is scanned again a minute later; else the next scan picks it up. Whatever the server stored for files or folders it could not read, or chose
  not to read (a symlinked folder, nesting deeper than 32 levels), is left exactly as it was.
- **Missing files** (moved out of the library, or the share is not mounted) are marked missing, not
  deleted. If the library folder itself cannot be read, the scan fails (`last_error`) and nothing
  is marked. Items missing for more than 30 days are purged once a day, together with the works
  left without any item; until then putting the file back restores the item with its history.
- Failures never stop the server: each is logged and shown in `last_error`. Every scan logs a
  one-line summary at `info` level; the details of single files are at `debug`.

### Deleting books

Off by default ([ADR 0030](docs/adr/0030-deleting-books.md)). To let admins delete books from the web and the app:

1. In `compose.yaml`, remove `:ro` from the library's volume and give the container's user (`568`) write
   permission on the dataset. Take regular snapshots of it: whoever can sign in as an admin can now delete.
2. On the Admin page, turn on **Allow deleting books** for the library. It is refused if the folder cannot be written.

**Delete…** is then in the menu of a book: one format or all of them. The files move to `.moreader-trash` in the
library's folder and the book disappears for every user; reads, reviews and clippings stay in their Journals. Under
**Trash** (Admin) a book can be restored for 30 days, or deleted for good at once, which is what frees the space.

The server only touches files it knows and that have not changed since the last scan. The folder of a deleted book, and
other files in it, stay. A comic that is a folder of loose images has to be deleted by hand. If you turn the option off
again, the trash stays as it is. Do not move files into or out of `.moreader-trash` by hand, except to rescue one.

### One book, several formats

An EPUB, a MOBI and an audiobook of one book are one entry, with one rating and one set of reviews
([ADR 0006](docs/adr/0006-ratings-belong-to-work.md)). A new file joins a book you already have when
it has the same ISBN or ASIN, or else the same title and an author in common. Accents, case,
punctuation and a missing leading article do not count (`A canção de Aquiles` is
`A Cancao de Aquiles`). It does **not** join when:

- the titles differ in a subtitle (`Title: Subtitle` and `Title`), a volume or a series number;
- both are of one format (two EPUBs, say) and their ISBNs (or ASINs) differ, or only one has a
  series number;
- two books could take it, or the two libraries are not visible to the same users;
- it is a comic (comics have their own series and volumes);
- you split it off that book before.

Books that appeared twice before this existed are merged once, at the first start after the
upgrade (the log says how many). An admin can run it again with **Merge duplicate books** under
Libraries (not while a scan runs). It leaves alone books you edited by hand on both sides, or that
a user rated or reviewed differently; merge those from the gear menu if they are the same.

### Metadata matching

Lookups can be turned off **per library** (the admin screen, or `metadata_lookups` in
`/api/v1/libraries`): nothing about a book is then sent anywhere, neither by the background job nor by
a match by hand (`409 lookups_disabled`). A book with files in another library that allows lookups is
still looked up.

After a scan the server looks up the books it has not matched yet at the metadata providers (Open
Library and Audnexus; Google Books and Hardcover when you give them a key:
[docs/providers.md](docs/providers.md)), one book at a time and slowly, in a background task that
never delays a scan. If one of them fails or is rate limited, books are matched with what the others
say. Titles and authors of your books are sent to those services (no other data, a generic
`User-Agent`); set `MOREADER_AUTO_MATCH=0` to keep that from happening on its own.

- **Comics** are not asked of the book providers but of [AniList](https://anilist.co), once per
  series (ADR 0029): a sure match fills every volume, anything else is left for "Identify". Only the
  title is sent; `MOREADER_ANILIST=0` turns it off.
- An **ISBN or ASIN** found in the file is looked up first. Otherwise a title and author search
  runs across the providers and every candidate gets a score (0 to 1).
- For an **audiobook** the length counts too: an edition within 1 minute (or 1%) of yours scores
  higher when title and author match, and one more than 10 minutes (and 5%) away, such as an abridged
  edition, is never applied by itself.
- **Chapters:** an audiobook whose files have no chapters (or only one per file without a real name)
  gets those of [Audnexus](https://api.audnex.us) by its ASIN, when the lengths are within 2%. Only the
  ASIN is sent. Nothing is written to your files.
- A candidate is **applied automatically** when its score is at least `MOREADER_MATCH_THRESHOLD`
  (default 0.85) and it is clearly ahead (0.05) of the best *different* book. Otherwise the best
  candidates are stored and the book **needs review**: admins, and users who may identify books, see
  a badge on its cover and a "Needs review" filter in the library. In the book's gear menu,
  **Identify…** shows the stored candidates side by side: accept one, search by title, author or
  ISBN, or say "no match" (an admin can also run the automatic match again).
- **Who may identify:** every user, for the books they can see, unless an admin turns it off in
  Admin → Users → Access ([ADR 0022](docs/adr/0022-identify-for-everyone.md)). The library is shared,
  so an identification changes the book for everyone; admins see who did it and when. Each user can
  search 30 times and apply 20 results in 5 minutes. Also in the Android app. Editing fields stays
  with the admin.
- Applying a candidate fills empty fields and overwrites the others (title, subtitle, description,
  series and position, language, year, ISBN/ASIN, authors, narrators) and downloads the cover (at
  most 8 MB, JPEG, PNG, WebP or GIF). The provider's record is kept in the database
  (`metadata_sources`). **Nothing is ever written to your book files.**
- **Editing and locks:** from the gear menu of a book's page an admin can edit the fields, upload a
  cover, match again, merge the book with another copy (either way round), or split a format off into
  its own book. A field you edit (or a cover you upload) is **locked** and matching never changes it;
  tick the field to unlock it.
- If a provider is down or rate limits us, the book is tried again later (5 minutes, then twice as
  long each time, at most a day) and needs review after 6 failures. What is left to do is in
  the database, so a restart resumes where it stopped.

## Follow the voice

For a book you have both as an EPUB and as an audiobook, in English or Portuguese, an admin can
lay the text over the recording sentence by sentence: **Follow the voice…** in the book's gear.
The reader can then play the audiobook from the page on screen and mark what is being read, and
the two formats know each other's place to the sentence
([ADR 0040](docs/adr/0040-ebook-and-audiobook-in-step.md)).

- It needs the **voice model** of the language, installed once from the same dialog: 76 MB, from
  Hugging Face, checked before it is used, kept in `<config>/voice-models/`.
- One book is aligned at a time, at low priority, in a process of its own: minutes for a long book
  on four cores, at most 600 MB of memory (`MOREADER_ALIGN_MEMORY_MB`). After a restart it starts
  that book again.
- A result with less than 80 % of the sentences found is not used until you say so. When the ebook
  or the audio file changes, it has to be done again. Removing it costs nothing but that time.
- Only times are kept, in the database. No book or recording is written to.
- MP3, FLAC and AAC-LC (M4A, M4B) can be read. HE-AAC announced as such, Opus and Ogg cannot, and
  the job says so.

The models are **NVIDIA QuartzNet 15x5** (NeMo), exported to ONNX by OpenVoiceOS, both
[CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/):
[English](https://huggingface.co/OpenVoiceOS-Model-Exports/stt_en_quartznet15x5_onnx) with weights
by NVIDIA, and
[Brazilian Portuguese](https://huggingface.co/OpenVoiceOS-Model-Exports/dominguesm-stt_pt_quartznet15x5_ctc_small_onnx)
with weights by dominguesm.

## Highlights, bookmarks and their export

Per user and private ([ADR 0020](docs/adr/0020-reader-2-annotations-search-tts-dictionary.md)):
highlights in five colours with an optional note (ebooks), and bookmarks in ebooks, comics and
audiobooks. `GET /api/v1/works/{id}/annotations/export.md` downloads a book's as Markdown, with the
book's text written as plain text (a quote cannot put links, images or HTML into your notes).

## Dictionaries

The reader's popup shows definitions from **offline dictionaries** that the server builds from
[Wiktionary](https://en.wiktionary.org) (the extracts of [kaikki.org](https://kaikki.org), licence
CC BY-SA 4.0, credited in the popup). One SQLite file per language of the *books*, in
`<config>/dictionaries/<lang>.sqlite`: the web reader asks the server, the Android app downloads the
file. Glosses are in English. Wiktionary has translations (into Portuguese, Spanish, ...) for its
English words only.

### From the web page

**Admin → Dictionaries**: pick the language of the books (English, Portuguese, Spanish, French,
German or Italian) and, for English, the translation languages (Portuguese is preselected), then
**Add dictionary**. The server downloads the file from kaikki.org, builds the dictionary and deletes
the download; the page shows the progress, and you can cancel. Installed ones can be rebuilt (for
newer data) or removed. One installation runs at a time; a restart of the server stops it (start it
again).

The download is compressed (English about 530 MB, Italian about 75 MB) and building takes some
minutes (English: about four on a busy machine, with 150 MB of memory). It needs free space in the
config folder for the download and about twice as much again, and it always leaves 1 GiB (or 5% of
the disk, if more) free for the server; it says so when there is not enough.

**Without internet:** copy the kaikki.org file yourself to
`<config>/dictionaries/import/<lang>.jsonl` (or `.jsonl.gz`), readable by the server's user (`568`).
The page then offers **Build from the file already on the server**, for any language code. The
server never deletes that file.

### From the command line

The same build, by hand. (A second build of a language that is being built is refused.)

- **On a workstation with the repository:** `just build-dict lang=en targets=pt`, then copy
  `dev-config/dictionaries/en.sqlite` into the `dictionaries` folder of the config dataset (readable
  by the server's user, `568`).
- **On the NAS:** download the file into the config dataset, then run the server binary in the
  container (there is no shell in it, but the binary is enough):

  ```sh
  cd <config dataset>
  curl -fLO https://kaikki.org/dictionary/English/kaikki.org-dictionary-English.jsonl
  docker exec moreader /usr/local/bin/moreader dict build --lang en --targets pt \
    --input /config/kaikki.org-dictionary-English.jsonl
  rm kaikki.org-dictionary-English.jsonl
  ```

The English input is about 3.4 GB uncompressed; the English dictionary with Portuguese translations
is about 210 MB (December 2026: 961,000 entries). The server picks up a new or replaced file without a restart.

kaikki.org calls the per-language files deprecated. The dump of all languages
(`https://kaikki.org/dictionary/raw-wiktextract-data.jsonl.gz`, about 3 GB) works the same way from
the command line, or as an import file: the builder reads gzip and takes only the records of the
chosen language (`just build-dict ... source=raw`).

## Translation (optional)

The Android app translates on the device. For the web reader, run your own
[LibreTranslate](https://github.com/LibreTranslate/LibreTranslate) beside moreader (an example is
commented in [compose.yaml](compose.yaml)) and set `MOREADER_LIBRETRANSLATE_URL`. Without it the web
shows the dictionary only.

**Privacy:** the text you select (at most 1000 characters) is sent by your moreader server to *your*
LibreTranslate and nowhere else; moreader does not log or store it. Dictionary lookups stay inside
moreader. (LibreTranslate itself downloads its language models from the internet when it first
starts.)

## Folders, hiding and your own organisation

All of this is **per user** and never touches the library folders.

- **Hide a work** (`POST /api/v1/me/hidden`, `{"work_ids": [...]}`): it disappears from your grid,
  series pages, Continue row, search, smart folders and OPDS feeds. Other users are not affected.
  Ask for `?include_hidden=true` (works, series, continue) to see them again, marked `hidden`;
  `DELETE /api/v1/me/hidden/{work_id}` shows one again. Hiding is a convenience, not a lock: you can
  always unhide, and a hidden work can still be opened and downloaded.
- **Choose your libraries** (Settings, `GET`/`PUT /api/v1/me/libraries`
  `{"hidden_library_ids": [...]}`): an unticked library's books leave the same lists as hidden works
  do (a book that is also in another library stays). It only narrows your own view: what you may see
  is the admin's choice.
- **Ratings and reviews** are yours alone: nobody else, admins included, can read them.
- **Folders** (`/api/v1/collections`) are a tree of up to 8 levels. A work can be in any number of
  folders. A folder can be a **reading list** (`ordered`: you set the order with
  `PUT /collections/{id}/order`, for example a cross-series reading order), or a **smart folder**
  whose contents are a saved filter, evaluated for whoever opens it. A folder can be `shared`: every
  user can follow it read-only and sees only the works they themselves may access. A normal folder
  also lists the works you hid (marked), a smart folder follows the hiding rules above. Deleting a
  folder never deletes books; `GET /api/v1/works/{id}` lists your folders that contain it.
- **Filters** (`GET /api/v1/works?filter=<url-encoded JSON>&sort=`, smart folders,
  `POST /api/v1/filters/validate`): `{"all": [...]}` / `{"any": [...]}` of conditions on `kind`,
  `library_id`, `author`, `narrator`, `series`, `genre`, `tag`, `language`, `age_rating`,
  `read_status` (yours), `rating` (yours, half stars), `finished_on`, `added_at`, `has_progress`,
  `in_collection` and `text` (and, for admins, `match_state`). A bad filter is a `400 invalid_filter` that names the place
  (`all[2].kind: ...`). Values are never put into SQL text, only passed as parameters. `sort`:
  `title`, `added`, `series`, `rating`, `last_read` (`-` in front reverses).
- **Comic bookmarks** (`/api/v1/items/{id}/bookmarks`, `/api/v1/bookmarks/{id}`): one per page,
  private, with an optional note and colour; the page is checked against the comic's real page count.
- Folders, hidden works and bookmarks are in the `GET /api/v1/me/changes` feed (with tombstones for
  deletions) for the Android app's sync.

## Your history from Goodreads or StoryGraph
**Journal → ⋯ (More) → Import…**, in the web client and the app (the app needs a connection). Get the file first:

- **Goodreads** (website): *My Books* → *Import and export* (left column) → *Export Library*, then download
  `goodreads_library_export.csv`.
- **StoryGraph** (website): click your picture → *Manage account* → *Export StoryGraph library* → *Generate
  export*, then download the file.

You see what was understood before anything is written: how many books are in your library, how many are not, and
the lines that cannot be read. Dates, stars, reviews, status and shelves come over (reviews, shelves and the
want-to-read list can each be left out); Goodreads' private notes do not. Books that are not in the library go into
your Journal only, and move to the library's book when one arrives. Nothing you have is overwritten, the same file
twice adds nothing, and an import can be taken back for 30 days (what you changed since stays). The file is at
most 10 MB and 20,000 lines; the server does not keep it and asks no provider about it.

## Who may see what (admins)

An admin can limit each user (`PATCH /api/v1/users/{id}`, the *Users* screen):

- **Libraries**: `library_access: "some"` plus `library_ids` lets a user use only those libraries.
  A book in several libraries shows only its files in the user's libraries.
- **Age rating**: `max_age_rating` is the highest ComicInfo `AgeRating` the user may see, on the
  scale `Early Childhood, Everyone = G, Kids to Adults, Everyone 10+ = PG, Teen, MA15+,
  Mature 17+ = M, R18+, Adults Only 18+, X18+` (`GET /api/v1/info` lists it). `allow_unrated` says
  whether books with **no rating** (none, or `Unknown` / `Rating Pending`) stay visible; it is
  turned off when you first set a limit unless you say otherwise. Books and comics get their rating
  from ComicInfo and it is stored as a name of the scale (`R18 +`, `18+`, `Mature (17+)`, `M` ... are
  mapped; see `server/crates/domain/src/age.rs`); an EPUB with no rating counts as unrated. A rating
  text that cannot be mapped (`Spicy`) is **never** shown to a user with a limit, whatever
  `allow_unrated` says, and the server logs it (`unknown age rating`) so you can see the spelling.
- A database restored from an older copy sets `restored` in `/me/changes` for a device that synced in the time that was
  lost, and such a device's writes are refused (`412 restored`, by its header `moreader-synced`) until it has taken that
  over (ADR 0038).
- A change of someone's access sets `resync: true` in their sync feeds (`/me/changes`, `/progress`)
  so that their apps drop what they hold and fetch it again.
- Admins always see everything. The change applies from the user's next request.

This is a **security boundary**: it is checked for every route that returns or takes a book, file,
cover, page, position, review, statistic or feed entry (REST, OPDS and KOReader alike), and an
id the user may not see answers `404`, exactly like one that does not exist. The test
`server/crates/api/tests/access.rs` has an entry for every route and fails when a route is added
without one.

## Send to e-reader

Set `MOREADER_SMTP_HOST` and `MOREADER_SMTP_FROM` (see [Configuration](#configuration)) and each user
can save up to 10 e-reader addresses (`/api/v1/me/ereaders`, for example a Kindle address ending in
`@kindle.com`, which must also list the sender as an approved sender in Amazon's settings), then mail
an EPUB, PDF, MOBI or AZW3 with `POST /api/v1/files/{id}/send` `{"ereader_id": 3}`. The recipient can
only be one of the user's own saved addresses, the file must be one the user may access, it may not
exceed `MOREADER_SEND_MAX_MB`, and each user may send 20 files an hour. Without the SMTP settings the
route answers `404 send_disabled` and `GET /api/v1/info` has `features.send_to_ereader: false`. The
mail goes out with `lettre` and rustls (no OpenSSL); STARTTLS is required unless you choose
`MOREADER_SMTP_SECURITY=none`.

## Reading apps: OPDS and KOReader

Apps that cannot do the token login (KOReader, Moon+ Reader, Librera, ...) use **app passwords**:
open *Settings → Apps and devices* in the web client, give the app a name, choose what it is for
and copy the password (20 letters and digits, **shown once**). Each app gets its own, and *Revoke*
ends it at once. An app password never works for the web or REST API, and the account password is
never accepted by the protocols below. Failed attempts are rate limited like logins (separate
counters, so a misconfigured app cannot lock you out of the website).

Use the address you reach moreader at (the `tailscale serve` name, see [Run on TrueNAS](#run-on-truenas)):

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
method that is its partial MD5, which moreader computes for EPUB and PDF files (lazily) so that a
position can be linked to the book it belongs to. The *Filename* matching method works for syncing
between KOReader devices but cannot be linked to a book.

**Positions go both ways** between KOReader and the web reader and the app
([ADR 0011](docs/adr/0011-app-passwords-opds-kosync.md)):

- **EPUB:** KOReader's exact place is turned into ours, and the web and the app open there. The other
  way, KOReader is offered the place you reached on the web or in the app and jumps to it. The web
  reader's place is exact; the app's is a share of the chapter, so KOReader may open a page off.
- When a place cannot be told (a book that is not well formed, a MOBI or FB2), only the percentage
  goes from KOReader to moreader, and KOReader keeps its own position.
- **PDF:** the page, both ways.
- A push from KOReader never moves your place backwards over one another device wrote.

In KOReader, *Progress sync → Automatically keep documents in sync* makes it push and pull by itself;
otherwise use *Push progress from this device* and *Pull progress from other devices*. Pulling asks
before it jumps forward, and by default ignores a position older than your last page turn
(*Sync behavior*).

OPDS and KOReader follow the same rules as the web: books you hid are not listed, and books you may
not access are neither listed nor downloadable (the feeds have no folder view).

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
| `GET /api/v1/works/{id}/match` | Admin. Where the book stands in matching: state, stored candidates, files, and files of it the scanner set aside. |
| `GET /api/v1/quarantine` | Admin. The files no scan reads any more (they crashed or hung it). |
| `POST /api/v1/works/{id}/match` | Admin. Look the book up again; answers what happened and the book. |
| `GET /api/v1/works/{id}/candidates?q&author` | Admin. Search the providers by hand. Nothing is stored. |
| `POST /api/v1/works/{id}/apply` | Admin. `{provider, external_id}`: apply that candidate (a stored one or one of a recent search). |
| `POST /api/v1/works/{id}/no-match` | Admin. No review needed any more; the background job skips the book. |
| `PATCH /api/v1/works/{id}` | Admin. Edit fields (they become locked); `unlock` lists fields to give back. |
| `POST /api/v1/works/{id}/cover` | Admin. Multipart upload (`file`), at most 8 MiB; the cover is locked. |
| `POST /api/v1/works/merge` | Admin. `{into, from: [...]}`: move the items of the other books into one and delete the others. |
| `POST /api/v1/items/{id}/split` | Admin. Move an item into a new book that copies the metadata. |
| `POST /api/v1/works/link-duplicates` | Admin. Merge the books that are one book in two formats (same title and author): `{merged_works, kept_apart}`. |
| `GET /api/v1/candidates/cover` | Admin. A candidate's cover, fetched by the server (the browser never contacts a provider). |
| `GET /api/v1/works?filter&sort&include_hidden` | The list also takes a [filter](#folders-hiding-and-your-own-organisation), a sort and `include_hidden`. |
| `/api/v1/collections…`, `/api/v1/me/hidden…`, `/api/v1/filters/validate` | Folders, reading lists, smart folders and hiding (see above). |
| `/api/v1/items/{id}/bookmarks`, `/api/v1/bookmarks/{id}` | Comic page bookmarks. |
| `/api/v1/items/{id}/annotations`, `/api/v1/annotations/{id}`, `GET /api/v1/me/annotations` | Highlights and bookmarks. |
| `GET /api/v1/works/{id}/annotations/export.md` | A book's highlights and bookmarks as Markdown. |
| `GET`, `PATCH /api/v1/me/settings` | Your account's language, appearance, translation language, wanted dictionaries and whether the first-login setup is done. Also part of `GET /api/v1/me/changes`. |
| `GET /api/v1/dictionaries`, `…/{lang}/file`, `…/{lang}/lookup?q&target` | The installed dictionaries, a whole one (for offline use) and looking a selection up. |
| `GET/POST/DELETE /api/v1/dictionary-jobs`, `DELETE /api/v1/dictionaries/{lang}` | Admin (404 to others). Install, cancel and remove dictionaries. |
| `POST /api/v1/translate` | `{text, source, target}` through your LibreTranslate, if set up. |
| `/api/v1/me/ereaders…`, `POST /api/v1/files/{id}/send` | Your e-reader addresses and sending a book to one. |
| `PATCH /api/v1/users/{id}` | Admin. Role, library access and age limit of a user. |
| `/api/v1/auth/app-passwords` | List, create (`POST`, the secret is in the answer only) and revoke (`DELETE /{id}`) your app passwords. |
| `GET /api/v1/koreader/progress` | Your KOReader sync positions, each linked to its file, item and work when known. |

The two media routes also work as `<img src>` and `<audio src>`: the session cookie is enough for
GET requests. Stored paths are relative to the library root and are resolved safely: `..`, absolute
paths and symlinks leading outside the library are refused (`403 path_outside_library`).
Covers live in `<config>/covers/`.

## Layout

| Path | What |
|------|------|
| `server/` | Rust workspace: `crates/domain` (types, no IO), `crates/db` (SQLite, migrations, queries), `crates/dictionary` (builds and reads the offline dictionaries), `crates/metadata` (providers, scoring), `crates/matcher` (matching service and background job), `crates/api` (HTTP routes), `crates/webui` (serves the embedded web client), `moreader` (the binary) |
| `web/` | Web client: TypeScript + SvelteKit, static build (ADR 0001). `src/lib/api/schema.d.ts` is generated |
| `i18n/` | The messages of both clients (`en.json`, `pt-BR.json`); `scripts/i18n.mjs` generates from them |
| `openapi.json` | The API contract, generated from the server code |
| `fixtures/` | Downloader for the test library, and a tiny hand-written dictionary input |
| `docs/adr/` | Decision records |
