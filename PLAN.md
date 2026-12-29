# moreader: scope and plan

Status: **draft, written before any code (2026-12-20).** Change it whenever a decision changes,
and record why in `docs/adr/`.

## 1. What it is

A self-hosted server for **ebooks and audiobooks**, packaged as a Docker app on TrueNAS SCALE,
with a **web client** and an **Android client** (phone and tablet).

### Must have (v1)
| # | Feature | Notes |
|---|---------|-------|
| F1 | Library scan | Watches mounted folders: EPUB, PDF, M4B/M4A, MP3 folders. Reads embedded metadata (OPF, ID3/MP4 tags) and covers. |
| F2 | Metadata lookup | Match by ISBN/ASIN, then title + author. Covers, authors, description, series, narrator. You can edit and lock fields. |
| F3 | Accounts | Admin + users. Each user has their own progress, ratings, reviews and stats. |
| F4 | Read and listen on the web | EPUB/PDF reader and audio player in the browser. Progress saved to the server. |
| F5 | Rate and review | 0.5 to 5 stars, a review or private notes, and read dates (one book can be read several times). |
| F6 | Stats | Books finished per month/year, hours listened, pages read, on a timeline. |
| F7 | Android app | Browse, stream, read, listen in the background (notification and lock-screen controls). |
| F8 | Offline | Download books on Android. Reading/listening and reviews work offline and sync back later. |
| F9 | Sync | Progress, ratings, reviews, finished dates and annotations sync between server, web and devices. |
| F10 | Modern reader (Android first) | Themes, fonts, margins, page or scroll mode, two pages on tablets, a list of chapters, read aloud (TTS) with the current sentence highlighted. |
| F11 | Annotations | Highlights in colours, notes on highlights, bookmarks (also in audiobooks, at a time). List per book, export to Markdown. |
| F12 | Search | Search inside the open book (offline). Search the whole library by title/author/series on the server. |
| F15 | Personal organisation and access (ADR 0014) | Per-user hiding, virtual folders (tree, reading lists, smart folders, shared or private), saved filters, comic page bookmarks; admin library access and age-rating limits enforced on every route; send to e-reader by email. |
| F14 | Comics, manga, more formats (ADR 0012) | CBZ/CBR/CB7/CBT and image folders, MOBI/AZW3, FB2; series/volume/chapter grouping from ComicInfo.xml and names; comic reader with RTL, double page and webtoon modes; OPDS page streaming. On par with Kavita. |
| F13 | Dictionary / translation | Long-press a word → popup with its definition (offline dictionary) or translation into a chosen language. Works offline after downloading dictionaries/language models. |

### Later (v2+)
- OIDC login (Authentik/Authelia from the homelab).
- Link an ebook and its audiobook as one "work", so one rating covers both (shared position is a stretch goal).
- Shelves/collections, series view, a "want to read" list.
- Import reading history from Goodreads/StoryGraph CSV exports.
- Kobo sync, an iOS app.

### Out of scope
- DRM, buying or downloading books, podcasts, transcoding audio on the server, converting formats,
  social features beyond the users on the same server. (Comics/manga were out of scope until
  ADR 0012 brought them in.)

## 2. Build, fork or adopt? (the honest answer)

| Option | What you get | Problem |
|--------|--------------|---------|
| **Deploy Audiobookshelf** (Node/Vue, Android app is Capacitor) | About 75% of the list today: audiobooks and ebooks, accounts, metadata, offline, sync | Not Rust. Its ebook reader is basic. No real reviews. Reading stats are about listening. |
| **Deploy Grimmory/BookOrbit** (the BookLore successors, Java + Angular) | Ebooks, ratings, metadata, KOReader/Kobo sync, some audiobook support | Not Rust. The project split in 2026, so stability is unclear. No Android app. |
| **Fork Stump** (Rust: Axum + SeaORM, React web, Expo mobile; MIT, mobile app GPL-3) | A Rust book server with scanner, readers and OPDS already written | No audiobooks. Large codebase, beta, GraphQL. You would maintain a diverging fork of someone else's architecture. |
| **New code in Rust, copying ideas from the projects above** | Exactly what you want, in a codebase small enough to keep in your head (and an AI's context) | Most work. Realistically months of evenings. |

**Recommendation:** write a new Rust server and **copy designs, not code**. Read these:
- **Audiobookshelf:** its data model (library item, book, audio tracks, chapters), its metadata
  providers, and how the app handles downloads and progress sync. It is the closest product to
  what you want, so it shows the edge cases (multi-file MP3 books, chapters, sleep timer).
- **Stump:** how to write a library scanner, an Axum server and OPDS in Rust.
- **Grimmory/BookOrbit and Kavita:** ratings, reviews, reading stats UI, KOReader sync.

And a step 0 that costs nothing: **run Audiobookshelf on TrueNAS now** with your real library.
After a few weeks you will know which of its features you actually use and what annoys you.
That list is the real spec.

## 3. Architecture

```
        TrueNAS SCALE (Docker Compose custom app)
 ┌─────────────────────────────────────────────────────┐
 │ moreader container (one static Rust binary)          │
 │  ├─ REST API /api/v1  (OpenAPI spec generated)       │
 │  ├─ web UI (static files embedded in the binary)     │
 │  ├─ file streaming with HTTP Range                   │
 │  ├─ OPDS feed + KOReader sync endpoint               │
 │  ├─ scanner (watches the folders) + metadata jobs    │
 │  └─ SQLite (+ FTS5 search) and cover cache in /config│
 └─────────────────────────────────────────────────────┘
   /books (ro)   /audiobooks (ro)   /config (rw)
          ▲ HTTPS (Tailscale or a reverse proxy)
   ┌──────┴───────┐        ┌───────────────────────┐
   │ Web browser  │        │ Android (Kotlin)      │
   └──────────────┘        │ Room DB, offline first│
                           └───────────────────────┘
```

### Server (Rust)
| Concern | Choice | Why |
|---------|--------|-----|
| HTTP | `axum` + `tower-http` | Most used, simple. `ServeFile` handles Range requests for audio seeking. |
| DB | **SQLite** via `sqlx` (queries checked at run time, each covered by a test: ADR 0008), migrations in `migrations/` | One file, easy to back up with ZFS snapshots, more than enough for a household. |
| API docs | `utoipa` produces `openapi.json` | **The contract.** The TypeScript and Kotlin clients are generated from it. |
| Auth | `argon2` passwords; short-lived access token + refresh token per device | Works the same for the web and phones. Same design later for OIDC. |
| EPUB metadata | `epub` crate or parse the OPF with `quick-xml` | ISBN, title, authors, cover. |
| Audio metadata | `lofty` (tags, embedded cover) + `symphonia` (duration, chapters) | Pure Rust, no ffmpeg needed in the container. |
| PDF | `lopdf` for metadata, page count | Rendering happens in the client. |
| Background jobs | `tokio` tasks + a `jobs` table | No extra infrastructure. |
| File watching | `notify` + a full rescan on a schedule | Watching files on ZFS/SMB is not always reliable, so the rescan is the fallback. |
| Errors/logs | `thiserror`, `anyhow`, `tracing` | |

Cargo workspace (small crates help an AI keep its changes local):
```
server/
  crates/
    domain/     types and rules, no IO
    db/         sqlx queries + migrations
    scanner/    walks the folders, extracts metadata
    metadata/   provider trait + one module per provider
    api/        axum routes, auth, OpenAPI
    opds/       OPDS + KOReader sync (later)
  moreader/     main.rs: config, starts everything
```

### Metadata providers (behind a `MetadataProvider` trait)
| Provider | For | Key needed |
|----------|-----|------------|
| Open Library | Books, covers by ISBN | No (respect rate limits, generic User-Agent) |
| Google Books | Descriptions, ISBN lookup | Free API key |
| Hardcover (GraphQL) | Good modern metadata, series | Free token |
| Audnexus | Audiobooks by ASIN (narrator, chapters, cover) | No |
| iTunes Search | Audiobook covers | No |

Matching: ISBN/ASIN found in the file → exact lookup. Otherwise title + author search → candidates
with a score → apply automatically above a threshold, otherwise show the candidates in a "review
matches" screen. Keep each provider's raw response so you can re-apply it without asking again.

### Scanner for a messy library (ADR 0004)
The library is not organised consistently: loose files in the root, some in folders. So **folders
are only a hint. A book is identified by what is inside the file.**

1. **What is one book?**
   - EPUB, PDF, MOBI, single M4B: one file = one book, wherever it is.
   - Folder with several audio files: one audiobook if the files share the album tag, or have
     track numbers, or are the only audio in that folder. Otherwise every file is its own book, and
     it goes to the review inbox.
   - Extra files next to a book (`cover.jpg`, `metadata.opf`, `desc.txt`) are used when present.
2. **Who is it?** Clues in order of trust, each giving a confidence score:
   1. Corrections you made earlier (always win).
   2. ISBN/ASIN inside the file: EPUB OPF; ASIN/ISBN tags in audio files; PDF info/XMP.
   3. **ISBN found in the text** of the first and last pages (copyright page), found with a regex
      and checked with the ISBN checksum. This rescues most PDFs without metadata.
   4. Title/author in the file metadata (EPUB OPF, audio tags, PDF title).
   5. File name parsing: `Author - Title`, `Title by Author`, `Title (2019)`, `Series 03 - Title`;
      strip `[retail]`, `(z-lib.org)`, underscores and similar noise.
   6. Folder names (`Author/Title/`, `Author/Series/03 - Title/`), lowest weight.
   Then ask the metadata providers. High score: matched automatically. Low score: the **Inbox**.
3. **The Inbox** (2026-12-21: the page is gone; its job moved to each book's ⚙ menu → Identify…, a
   "Needs review" badge on covers and a "Needs review" library filter, ADR 0014 note) (web screen): new books with low confidence, possible duplicates, and loose audio
   files. For each: accept the best candidate, pick another, search by hand, or merge/split.
   Your choices are stored in the DB (never written into the files),
   and later scans respect them.
4. **Moving and renaming must not lose anything.** Each file is recognised by a fingerprint
   (size + hash of the first and last 64 KB), not by its path. Move a file into a folder, rename it,
   tidy up later: ratings, progress and highlights stay attached. A file that disappears is marked
   "missing" for 30 days before its item is removed, in case it is moved back.
5. **Duplicates:** EPUB + PDF of the same book, or ebook + audiobook → linked to the same `work`,
   by ISBN/ASIN, else by title and author when only one book fits (ADR 0006, amendment "linking by
   title"). What a person split stays split.
6. **Optional, later (v2): a drop folder + organiser.** A separate `/inbox` folder mounted
   read-write; after a book is matched, moreader can move it to `Author/Series/Title/`. Off by
   default. Only this folder is ever written to.

Testing: `fixtures/messy/` holds a deliberately messy library (loose files, bad names, no metadata,
split MP3s), and a test checks the scanner groups and identifies them as expected.

### Data model (first version)
```
users(id, username, password_hash, role)
devices(id, user_id, name, refresh_token_hash, last_seen)
works(id, title, subtitle, description, series_id, series_index, ...)   -- the abstract book
items(id, work_id, kind[epub|pdf|audio], path, size, duration_s, pages, added_at, ...)
item_files(id, item_id, path, fingerprint, track_no, duration_s, missing_since) -- recognised by fingerprint, not path
match_decisions(item_id, provider, external_id, decided_by, decided_at)  -- your Inbox choices, respected by rescans
chapters(id, item_id, title, start_s | href)
authors, work_authors(work_id, author_id, role[author|narrator|translator])
series(id, name)
covers(work_id, path, source)
metadata_sources(work_id, provider, external_id, raw_json, fetched_at, locked_fields)
progress(user_id, item_id, locator_json, percent, updated_at, device_id) -- one row per user+item
listening_sessions(user_id, item_id, started_at, seconds, device_id)     -- for hours/day stats
reads(id, user_id, work_id, started_on, finished_on, status[reading|finished|dnf])
reviews(user_id, work_id, rating_half_stars, body, private, updated_at)
annotations(id uuid, user_id, item_id, kind[highlight|note|bookmark], locator_json,
            text_before, text, text_after, color, note, updated_at, deleted_at) -- deleted_at = tombstone for sync
changes(seq, user_id, entity, entity_id, op, at)                         -- sync log
```
- `locator_json` follows the **Readium Locator** format (href + progression, or a time for audio),
  so the web and Android readers store and read the same position.
- "Books read over time" comes from `reads.finished_on`. A re-read is a new `reads` row.

### Sync (offline first)
- The Android app writes to its local Room DB first. Every change goes into an outbox table.
- `POST /api/v1/sync` sends the outbox, receives the server changes after the client's last `seq`.
- Conflicts: **last write wins** by `updated_at` for each row. For progress, the furthest position
  wins only when the timestamps are within a few seconds of each other, so moving back on purpose works.
- Ratings, reviews and reads are small, so they sync quickly and conflicts stay rare.
- Downloads: WorkManager downloads the file(s) into app storage. A "downloaded" flag is kept on
  the device only.

### Web client
- **Recommendation: TypeScript + SvelteKit (static build), embedded in the Rust binary.** The good
  readers are JavaScript: **foliate-js** or the **Readium ts-toolkit** for EPUB, **PDF.js** for PDF.
  AI tools also write much better TypeScript UI code than Leptos/Dioxus code.
- Alternative if you want Rust everywhere: Leptos, calling foliate-js through JS interop. It is
  more work, and you get less help from AI.

### Android client
- **Recommendation: Kotlin + Jetpack Compose**, with:
  - **Readium Kotlin toolkit**: EPUB/PDF reader, and it also plays audiobooks.
  - **Media3 / ExoPlayer + MediaSessionService**: background playback, notification, Bluetooth
    and Android Auto controls, sleep timer.
  - **Room** (local DB), **WorkManager** (downloads + sync), API client generated from the
    OpenAPI spec.
  - Adaptive layouts (window size classes) for phone and tablet from one codebase.
- Alternatives considered: Tauri 2 mobile (Rust, but background audio and the reader in a webview
  are hard), Flutter (no reader as good as Readium), Capacitor like Audiobookshelf (it works, but
  it is the thing people complain about).
- Optional later: move the sync logic into a Rust crate shared with Android through UniFFI.
  Not worth it for v1.

### Free wins: standard protocols
Add **OPDS** and the **KOReader sync** API early. Then KOReader, Moon+ Reader and similar apps work
with the server before the Android app exists, and e-ink readers keep working afterwards.

## 4. Deployment on TrueNAS SCALE
- TrueNAS 24.10+ runs Docker Compose custom apps. Ship a `compose.yaml`:
  - image `ghcr.io/<you>/moreader:<version>` built by GitHub Actions (multi-stage build, musl
    static binary, distroless or alpine base, under 30 MB).
  - mount the datasets: `/books:ro`, `/audiobooks:ro`, `/config` (DB, covers, logs). Without `:ro`
    an admin can allow deleting books (ADR 0030).
  - `PUID`/`PGID` matching the dataset owner; port 8080.
- Back up `/config` with ZFS snapshots. The DB is SQLite, so take snapshots with WAL checkpointing
  or use `VACUUM INTO` before the snapshot.
- Remote access for the phone: Tailscale (simplest) or a reverse proxy with TLS.

## 5. Phases
Each phase ends with something you can use on TrueNAS.

| Phase | Result | Rough size |
|-------|--------|------------|
| 0 | Repo, Cargo workspace, CI (fmt, clippy, tests), Dockerfile, "hello" running on TrueNAS. AGENTS.md, ADRs. | days |
| 1 | Scanner + DB + login + web list/grid of books with embedded covers; downloading the files works. | 2–3 weeks |
| 2 | Web EPUB/PDF reader and audio player; progress saved. | 2–3 weeks |
| 3 | Metadata providers, match review screen, editing metadata. | 2 weeks |
| 4 | Ratings, reviews, read history, stats page with charts. | 1–2 weeks |
| 5 | OPDS + KOReader sync. (You can use your phone through third-party apps now.) | 1 week |
| 6 | Android: login, browse, stream, Readium reader (preferences, TTS), Media3 player. Prototype of the long-press popup. | 4–6 weeks |
| 7 | Android: downloads, offline outbox, sync, tablet layout. | 3–4 weeks |
| 7b | Android: highlights/notes/bookmarks + sync, search in book, dictionary and translation popup, Markdown export. | 3–4 weeks |
| 8 | v2 items from section 1. | — |

## 6. Making it easy to maintain with AI
- **`AGENTS.md`** at the root: commands, layout, conventions, "never do" list. (`CLAUDE.md` points to it.)
- **ADRs** in `docs/adr/`: one short file per decision ("why SQLite", "why Kotlin"), so an AI
  does not undo a decision because it seems unusual.
- **The OpenAPI spec is the contract.** CI fails if the committed `openapi.json` differs from the
  code. Clients are generated, never written by hand.
- **Test fixtures from public domain books:** a few small EPUBs from Project Gutenberg and LibriVox
  recordings (MP3 folder + M4B) in `fixtures/`. Integration tests scan them and check the result.
  This lets an AI check its own changes.
- **One task runner** (`just`): `just dev`, `just test`, `just lint`, `just openapi`,
  `just docker`. The same commands in CI.
- Common, well documented libraries. No custom macros and no clever generics in the domain code.
- `PROGRESS.md`: what is done and what is next, updated during the work.

## 7. Ready-made parts (do not write these yourself)

**Rule: the server only reads metadata. All rendering, layout and playback is done by mature
client-side toolkits.** Then the hard parts (pagination, CSS, fonts, RTL text, seeking, background
audio) are someone else's well-tested code.

### Readers and players (the hardest part, use these as they are)
| Where | Library | Does | Note |
|-------|---------|------|------|
| Android | **Readium Kotlin toolkit** | EPUB 2/3 and PDF reader, audiobook navigator, TTS, positions as Locators, bookmarks/highlights | BSD-3. Used by many production apps. |
| Android | **Media3 (ExoPlayer, MediaSession, DownloadService)** | Background audio, notification/lock screen/Bluetooth/Auto, **offline downloads of media built in** | Apache-2. |
| Web | **foliate-js** | EPUB, MOBI, AZW3, FB2, CBZ (PDF through PDF.js) | MIT. No releases and the API changes: pin a commit (git submodule). |
| Web | **Readium ts-toolkit** (alternative) | EPUB navigator, same Locator model as Android | Better match with Android, less polished as a drop-in. |
| Web | **PDF.js** | PDF | Apache-2. |
| Web | HTML `<audio>` + Media Session API | Audio player | Nothing more is needed. |

Positions: store **Readium Locators** everywhere, so a position saved on the web opens on Android.

### Reader features on Android (F10–F13): what Readium gives and what we write
| Feature | Ready-made | What we write |
|---------|------------|---------------|
| Themes, fonts, spacing, page/scroll, two-page spread | Readium **Preferences API** (`EpubPreferences`) + its editor | A settings sheet in Compose. |
| Read aloud | Readium **TTS navigator** (uses Android TTS voices, highlights the spoken text) | Play/pause controls. |
| Highlights, notes, bookmarks | Readium **Decoration API** (draws highlights), `SelectableNavigator.currentSelection()` (gives the selected text + Locator) | Room table, colour picker, note editor, list screen, sync. Store the text around the highlight too (`text_before/text/text_after`), so a highlight can still be found if the file changes. |
| Search in book | Readium **SearchService** (`publication.search(query)`, returns Locators) | Search bar + results list; jump with `navigator.go(locator)`. Works offline. |
| Search in library | SQLite **FTS5** on the server (or `tantivy` if full-text search of book content is ever wanted) | One endpoint. |
| Long-press → popup | Long-press in the reader selects the word. Readium lets you replace the selection menu (`selectionActionModeCallback` in the EPUB navigator config) | **The one custom piece.** Open our own popup (bottom sheet) when the selection is a single word, with tabs Definition / Translation, and "Highlight" and "Copy" buttons. Build a prototype early (phase 6), because it touches the WebView. |
| Definitions (offline) | **Wiktionary data extracted by kaikki.org** (JSON, many languages, CC BY-SA) or **StarDict** dictionaries; **WordNet** for English (permissive licence) | Convert the dictionary into a SQLite file on the server (`just build-dict`). The app downloads it per language and looks words up locally. Handle word forms (running → run) using the inflection data in the Wiktionary dump. |
| Translation (offline) | **ML Kit on-device Translation** (free, about 30 MB per language, but uses Google Play services), or **Bergamot / Firefox Translations** models (open source, no Google) | A `Translator` interface with ML Kit as the first implementation (ADR 0007). A "Languages" screen where the user downloads/deletes language models. Language of the book from the EPUB metadata; target language in settings. |
| Word translations (offline) | The **Translations** tables inside the Wiktionary data (e.g. English word → Portuguese words) | Shown in the popup next to the machine translation; comes free with the dictionary download. |
| Translation (online, self-hosted) | **LibreTranslate** as a second container on TrueNAS | A server endpoint that forwards the request. Useful for whole sentences. |
| Open in another app | Android `ACTION_PROCESS_TEXT` | A "Send to…" button, so dictionary apps you already have keep working. |
| Annotation export | — | Markdown per book (quote + note + chapter), e.g. for an Obsidian vault. |

Web client: foliate-js also has search and highlights (overlays). Bring those to the web after Android.

### Server-side parsing (Rust crates)
| Need | Crate | Note |
|------|-------|------|
| EPUB metadata, TOC, cover | **`rbook`** (EPUB 2/3, Apache-2) or `epub` | rbook is the more complete and newer one. |
| MOBI/AZW3 metadata | `mobi` | Or skip these formats in v1. |
| PDF metadata, page count | `lopdf`; `pdfium-render` for cover thumbnails | Pdfium needs a `.so` in the image. |
| Audio tags, embedded covers | **`lofty`** | MP3, M4B/M4A, FLAC, Ogg. |
| Duration, decoding | `symphonia` | |
| M4B chapters | `mp4ameta`, or `ffprobe` as a fallback | Shipping ffprobe in the image is fine (larger image, handles every odd file). |
| ISBN checks | `isbn2` | |
| Fuzzy title matching | `strsim` | |
| Fallback for strange files | Calibre's `ebook-meta` CLI | Heavy (about 1 GB). Only as an optional sidecar. |

### Server: auth, API, jobs
| Need | Crate |
|------|-------|
| Passwords | `argon2` (or `password-auth`) |
| Sessions (web) | `tower-sessions` / `axum-login` |
| Tokens (mobile) | `jsonwebtoken`, or random tokens stored hashed in the DB |
| OIDC (later) | `openidconnect`; Android: AppAuth-Android |
| OpenAPI | `utoipa` + `utoipa-swagger-ui` |
| Rate-limited HTTP to providers | `reqwest` + `governor` |

### Sync engine
| Option | Fits? |
|--------|-------|
| **PowerSync** (Kotlin SDK Apache-2, self-hosted service under FSL) | Ready-made offline sync with SQLite on the client. But it needs **Postgres with logical replication + its own service container**, and you still write the upload endpoint. |
| ElectricSQL | Postgres to client, reads only. Mostly TypeScript clients. No. |
| Automerge / Loro (Rust CRDTs) | Good for collaborative text editing. Too much for progress and star ratings. |
| cr-sqlite | Interesting, but barely maintained since 2024. No. |
| CouchDB + Couchbase Lite | Mature replication, but not Rust and a different DB model. No. |
| **Own small sync (recommended)** | The data is tiny and simple: progress, ratings, reviews, reads. A change log with `seq` + an outbox on the client + last write wins is a few hundred lines with tests. Copy the KOReader sync protocol for progress as a reference. |

Use PowerSync if you later want sync for more complex data and are fine running Postgres.

### Code you may reuse (check the licence)
- **Stump** (MIT, except its mobile app which is GPL-3): Rust scanner, OPDS feeds. You can copy
  code and keep the copyright notice.
- **Audiobookshelf, Kavita** (GPL-3): read for ideas. Copying their code makes moreader GPL-3 too,
  which is fine if you publish it under GPL-3.

### Importers from the download tools (for the scanner, ADR 0004)
| Project | Licence / language | What to take |
|---------|-------------------|--------------|
| **Bindery** | MIT, Go, SQLite | Closest match: "adopts" an existing messy library in place, unmatched files go to an Import page with suggestions, folder → series parsing, checks embedded title/author. Its providers (Open Library, Hardcover, Google Books, Audnex, national libraries). MIT, so its code can be ported to Rust with the notice kept. |
| **beets** (music) | MIT, Python | The best design for matching: candidates scored by a weighted "distance", automatic above a threshold, otherwise ask. Our Inbox copies this model. |
| **Audiobookshelf scanner** | GPL-3, JS | Folder rules for audiobooks: `Author/Series/Vol 1 - 2019 - Title {Narrator}`, grouping MP3 files, disc folders. |
| **Readarr** (archived 2025) / Bookshelf / Chaptarr | GPL-3, C# | `src/NzbDrone.Core/Parser/`: regexes for release names and noise words. |
| **Kavita** `Parser.cs` | GPL-3, C# | Many regexes for volume/series numbers in file names. |
| **Calibre** | GPL-3, Python | "Read metadata from file name" patterns; `ebook-meta` CLI as an optional fallback. |

No Rust library parses book file names (`hunch`, the Rust guessit, is for video). That part we
write, with many test cases inspired by these projects. File name regexes are the easy part; the
hard parts are grouping audio files and the scoring, where beets and Bindery are the models.

Another option: let Bindery or Chaptarr organise new downloads into `Author/Title/`, and moreader
only reads. The scanner then has less guessing to do, but it must still handle the old messy files.

## 8. Decisions
Decided (see `docs/adr/`):
- ADR 0001: web UI in TypeScript + SvelteKit (static build).
- ADR 0002: Android app in native Kotlin + Compose.
- ADR 0003: code on GitHub; images on GHCR, built by GitHub Actions.
- ADR 0004: scanner identifies books by content, folders are only hints; Inbox for review.
- ADR 0005: remote access through Tailscale; no port open to the internet.
- ADR 0006: ratings, reviews and reads belong to the work, so ebook and audiobook share them.
- ADR 0007: translation and dictionaries behind interfaces; each user downloads the languages they
  want. ML Kit first, Bergamot possible later. First pair to test: English → Portuguese.

Still open: nothing that blocks phase 0.
