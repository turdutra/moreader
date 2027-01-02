# Progress

## What similar apps do better (ADR 0039, 0040; in `main` since 2027-01-02)
Merged with #111 (which holds #78 and #80) and #113. The list with sources is in `logs/similar-apps-2027-01-01.md` of the main checkout. Pull requests
of the slices go into this branch; the owner merges it, #78 and #80 into `main`. Agents take turns with builds (memory of the machine:
`.toolchains/AGENT-WORKFLOW.md`).

| Slice (ADR 0039) | State |
|---|---|
| 1 Audio player and Android Auto: app, then web | merged (#81, #84; not tried on a phone, in a car or with a real headset) |
| 2 Manga and series: server, then one line in web and app | merged (#83; not tried on a real library: the first scan reads every comic again) |
| 3 Time spent reading, time left, streak, "Your year" | merged (#86; nothing seen in a browser or on a phone) |
| 4 KOReader places | merged (#82; 1,507 places compared with the real engine, not tried on a device) |
| 5 Audiobook matching, chapters, watching folders | merged (#89; not tried on the NAS, ZFS or a network share, nor against the real Audnexus) |
| 6 Import from Goodreads and StoryGraph | merged (#92 in #96; no real export was read yet) |
| 7 Ebook reader: type, own fonts, volume keys, pictures, "Just look", words | merged (#88, and the app's half #93 in #96; not tried on a phone) |
| 8 Comic readers: margins, wide pages, colours, tall pages, next volume | merged (#85; decoding times and seams of tall pages, and borders of real scans, not seen on a phone) |
| 9 PDF in the app (androidx.pdf), a switch, off by default (the owner, 2027-01-02) | merged (#87; the new view was never seen on a phone) |
| 10 Voices from one's own speech server | left out (the owner, 2027-01-02; built in #91, closed) |
| 11 Ebook and audiobook in step (ADR 0040), in the one container | merged: chapters (#95 in #96; *Dom Casmurro* 148 of 148 chapters, *Brás Cubas* 155 of 160), sentences and "Listen" (#97, #99, #100, #101 in #102; the whole of *Dom Casmurro*: 95.9 % of 4,732 sentences in 18 minutes, 311 MB). "Listen" not yet tried with sound, in a browser or on a phone |
| 12 Finding duplicates (the owner, later the same day) | merged (#90; not timed with 20,000 books) |
| 13 Repeated pages in comics (the same) | merged (#94 in #96; counting the pages of a library of RAR comics may take hours once, in the background) |

**Tried on a Pixel 9 (2027-01-02, #98):** manga (right to left, margins, halves, hidden pages, volume keys), a webtoon of 9,000 px strips (592 frames, none dropped), the new
PDF view, *Dom Casmurro* as ebook and audiobook, the volume keys and the dyslexia font in an ebook. It showed that a change of type lost the place in an ebook (also in
0.4.1), that halves of wide pages were drawn off their place and that the comic settings covered the status bar: fixed, **the first not yet tried again on the phone**. Not tried:
anything with sound (shake, headset, Android Auto), downloads, TalkBack, own fonts.

The phone was tried again after #98: the place stays through three sizes up and down, halves and panel are right.

**Efficiency audit (2027-01-02, asked by the owner):** app #104, website #103, server #105 (migration 0035), merged. What weighs most: "Listen" froze the page of a long
chapter for up to 2 s a sentence; a long import made other people's saves fail; the website loads a third less script than before the audit, and less than 0.4.1. The runs to make
on the phone are in #104. **Security and stability audit (the same day):** server #106, data #108 (migration 0036), website #109, app #107, together in #110.
No serious hole in a released version of the server or the website; lost places were the worst of it (also in 0.4.1). Left for the owner: the aligner in a tighter box (Landlock, a new
dependency), a limit of imports for each account. **On the phone (2027-01-02, Pixel 9, #112):** "Listen" heard by Arthur; an M4B began 30 s after "play" (Media3 reads every chapter title first; 6 s now) and the mark came up
to half a second late (now 0.05 s). Good: page turns and chapter change with the voice, "Back to the voice", "Listen from here", text size, screen off, headset play with the app
gone (server there and away), "Keep this place" after Android ended the app, a saved moment, a picture far into a chapter. Times: start 0.15 s, comic 0.19 s, next volume 0.13 s, ebook
0.77 s, PDF 0.29 s. Not tried there: a clipping and a turned phone, MOBI/AZW3, Android Auto, shaking. **Next:** Arthur merges #111.

- 2027-01-02 (branch `feature/continue-cards`, after #111): Continue has one card for a series (the volume read last, then "Next") and one for a book (a round button
  for its other format when that was used lately too); the book page has a button to read and one to listen (ADR 0023, amendment). Room v17, no migration on the server.

## Done
- 2027-01-02: v0.5.0 prepared from #111 and #113. Migrations 0025 to 0036: an older server cannot open the database afterwards. Room 17 in the app.
- 2026-12-31: a restored database (ADR 0038, accepted by the owner), on `feature/restored-database`, on top of #78. The server keeps which
  times it gave to the devices that sync (migration 0025) and tells one that comes with another; the app asks once and sends back
  what only it has. The API has one more optional field and one more refusal (`412 restored`). Not tried: a phone, a real ZFS rollback.
- 2026-12-31: notes, a way back and KOReader, on `feature/reader-notes-and-return` (ideas from Sanguine; ADR 0010, 0011 and 0013
  amended). Footnotes were hidden in the web reader and could not be read: they open in place, web and app. A jump in a book keeps the
  way back, also after turning pages (not for comics and audio). KOReader no longer moves a place backwards over another device's.
  No migration, no change of the API. PR #78, CI green. Not tried: a phone, a real KOReader, real books with notes.
- 2026-12-30: v0.4.1 prepared: no row under the Library's search field (Filter in it, Sort and the count on a line above the books;
  ADR 0036, the owner's choice), app and web. No database change. Not tried on a phone.
- 2026-12-30: v0.4.0 released from f1dc28e (PR #75; image, signed APKs, notes).
- 2026-12-30: the top of the Library (ADR 0036, amended; Android and web, on `feature/library-top`): Filter inside the
  search field, Sort on the "All books" / "Results" line above the books, no row between. Older servers keep the row.
  Web checks, tests and the browser test (40 steps) pass; ktlint and the Android test classes touched pass (the full
  suite is left to CI). Not tried on a phone or emulator. Found: `just web-build` fails with the dev machine's Node 26
  and 25 (`styleText('grey')` in SvelteKit's adapter); built with Node 24, as CI does.
- 2026-12-30: v0.4.0 prepared: books and series in one list (ADR 0034), shelves and one filter (ADR 0036), Continue lists what is
  read now, books open faster far from the server (ADR 0035, 0037), second safety audit (#74). No database change since 0.3.0.
  Tried on a Pixel 9 against a private server with made-up books (also with the connection cut) and, for the times, against
  Arthur's 0.3.0 server: comic from the server 1.3 s, made ready ahead 0.17 s, EPUB of 110 MB 2 to 3 s from its first page (6 s, once 14 s,
  in a chapter with 30 MB of pictures: they are all waited for), page turns 0.23 s (comic) and 0.32 s (EPUB). Found there and fixed, both also
  in 0.3.0: the app crashed when its screen was made anew with an EPUB open (rotation, language, a process that was ended), and
  the Continue row did not show what had just been read. Sign-in no longer asks for a device name (the owner): the phone's model is sent.
  Left, as in 0.3.0: a link inside a chapter lands about 50 px beside the page grid; vertical (Japanese) text does not turn on a tap.
- 2026-12-29: second safety audit of the Android app, on `audit/android-safety-2` (the owner: did the speed work break anything?).
  It did not lose places or books, but some of it was fragile, now fixed with tests: a book that was fetched in parts is on the disk
  before it counts as one, does not fail for bytes that are here already, and leaves no file behind; an EPUB with an odd zip is waited
  for as a whole; a jump (read aloud, a link, a search result) right after a tapped turn stays where it went; a comic that is in
  another book, or longer, than the phone knew is shown as what it is and keeps its place; a full phone no longer ends the app while
  Continue is made ready, and is named as the reason instead of the server. Shelves (#73): "Select all" and series cards take what is
  listed, also while a change waits and with "On this phone"; a default filter is not kept with a shelf the server does not know.
  Two quick taps on Back no longer leave an empty screen, and after a full pull the Library stays the one with
  shelves. Tests whose clock nobody moved use a real one. Tried on a phone on 2026-12-30 (below). Rules to keep: `android/README.md`, "Standing firm".
- 2026-12-29: second Android speed audit, on `audit/android-speed-2` (ADR 0035; the owner: "opening books seems slow").
  Timed on a phone first, with a test app beside the real one (`assemblePerf`, timing marks) and `android/tools/perf.py`:
  the server is 185 ms away, and nearly all the time was waiting. Requests no longer wait for the acknowledgement of the
  one before; an EPUB opens while the rest of it arrives; a comic opens from what the phone knows, its page before the list, the
  neighbours and the thumbnails; a book is no longer parsed twice; screens fade in 150 ms, tabs not at all. On the same phone:
  a comic read before 0.76 to 0.19 s (3.2 to 1.3 s from the server), an EPUB of 110 MB from the server 16.9 to 1.8 s, tabs 0.78 to
  0.12 s. After that, and not timed yet: the comics of the Continue row are made ready while the Library is on screen
  (`ContinueAhead`), an EPUB asks for less before it opens, and its pages turn in 180 ms instead of 300. How to measure:
  `android/README.md`, "Measuring on a phone". Log: `logs/perf-android-2.md`. Left: PDFs in parts (a page view of our own).
- 2026-12-29: shelves and one filter, Android (ADR 0036, on `feature/shelves-android`; no Room migration): with
  `features.shelves` the Library is one list; shelves on a book's page, in the selection menu and in the Filter sheet;
  "My order"; genres and tags corrected on a book's page; Ebook on cards. Older servers keep the old screens. The unit
  tests of the areas touched and ktlint pass; the full suite and Android lint are left to CI; not run on a device. Open:
  book lists carry no tags, so a tag never filtered by cannot be fully answered offline (the server would have to send
  `tags` with each book). A shelf has "Download all" in the Library's ⋮ menu.
- 2026-12-29: shelves, web client (ADR 0036, on `feature/shelves-web`): the Library is one list, the Folders view and
  tree are gone, the Filter dialog is one list (saved filters, shelves, status, format as Ebook/Audiobook/Comic, genre,
  tags, language, location), a book's page has shelves and correctable genres and tags, "My order" for a reading list,
  old folder addresses redirect. Choices the ADR leaves open: whether a shelf keeps an order is set where it is renamed
  ("Edit shelves"); folder descriptions and sharing are no longer shown (the data stays); deleting a folder that has
  others inside moves them to the top first, so that it never deletes another shelf; a saved filter naming a gone
  shelf is not applied. Unit tests and the browser test (40 steps) pass. Not run: `just test`,
  `just android-test`. Next: Android.
- 2026-12-29: the first page and the first bytes, server, on `audit/server-first-page` (ADR 0037, proposed; no migration, the
  API unchanged): a comic is listed from its directory alone and what that says is kept in the page cache, a 7z or RAR
  sends each page as soon as it is unpacked, heavy PNG pages become JPEGs also at the same size, pages go before thumbnails, answers are
  sent at once (`TCP_NODELAY`), a small piece of a book costs one query. On an imitated cold disk: list 2.6 s -> 0.04 s
  (211 -> 2 places read), first page 2.6 s -> 0.1 to 0.4 s, a range of 4 KB 44 -> 0.9 ms. Not tried: the NAS, real `.cbr` files.
  Log: `logs/perf-server-2.md`. Proposals: the app need not wait for the list (`pages` of the item is the count);
  the scan could keep the index of CBT and CBR files, whose first opening still reads one place per page.
- 2026-12-29: shelves, server (ADR 0036, on `feature/shelves-server`; no migration): who may identify corrects genres
  and tags, `tag` and `in_collection` take lists, facets count tags and shelves, the default filter keeps both,
  `sort=shelf`, `features.shelves`. Not run: web checks, `just android-test`, crates other than `db` and `api`.
  Next: web client and Android.
- 2026-12-29: books and series in one list, Android (ADR 0034, no migration): with a server that says
  `features.library_entries` the Library is Books · Folders and series are cards among the books, also offline, on "On
  this phone" and with books from the phone (`data/library/LibraryEntries.kt`). Selecting counts books. Older servers
  keep Books · Series · Folders. Series formats need the server's `kinds` (`feature/series-kinds`). Not tried on a
  phone.
- 2026-12-29: books and series in one list, web (ADR 0034): the Library is Books · Folders; a series card (a book card
  with covers stacked behind it) stands among the books, selecting it selects its matching books, and the Series view,
  its sorting and its texts are gone. `?view=series` and `/series` open Books. Unit tests and the browser smoke test
  pass. Next: Android.
- 2026-12-29: books and series in one list, server (ADR 0034, on `feature/library-entries-server`; no migration):
  `GET /api/v1/library` and `/library/ids`, `features.library_entries`. The old routes are unchanged. 20,000 books,
  release build: a page 36 to 73 ms, select all 100 ms. Next: web client and Android drop the "Series" tab.
- 2026-12-29: Android, offline changes (ADR 0015, amendment 4; Arthur said yes to both): one change the server fails on
  holds back only its own kind, and a change is given up only after the server failed on it for 30 days, with a dialog,
  never for its age. While the server is away the whole queue pauses instead of being read every second. Room version 15.
  Unit tests; not run on a device.
- 2026-12-29: Android safety and stability audit, on `audit/android-safety` (Arthur: "sometimes the app crashes"): the reader
  survives Android taking back the process that draws web views, and builds the page again where it was; a change and
  what tells the server are stored together or not at all; a later position on this phone never gives way to an earlier
  one, and the player only offers a place in the book that is open; background work, damaged settings files and answers
  the app cannot read no longer end it (they go to the crash reports or show a message); signing out finishes what was
  cut short; downloads and phone books that lost files or their database are repaired. Rules to keep: `android/README.md`,
  "Standing firm". No schema change, no new decision. Unit tests and ktlint pass; Android lint and the release build
  are left to CI; not run on a device. Next, for Arthur to decide: ids made on the phone for reads and folders (server).
- 2026-12-29: safety and stability of the server, on `audit/server-safety` (ADR 0033; no migration): a full disk no
  longer stops reading and a refused write is said, a library that is not mounted stays as it is, texts of files and
  searches are bounded, jobs start again after a panic, one server per config folder, stops within 10 seconds, KOReader
  hashes in the background, a wrong clock does no harm. Tried with the real binary: 25 kills during a first scan, a file
  size limit in place of a full disk, a library of odd files, 11,000 odd requests. Not tried: the NAS, a real full disk
  on ZFS. Log with all findings, what is sound and what was not read: `logs/safety-server.md`.
  Proposals (not done): pages for the sync feeds, ids from the phone for reads and folders, a position that names the
  one it replaces, secrets from files, a command to reset the only admin's password, "the disk is full" in both languages.
- 2026-12-29: efficiency of the server, on `audit/server-performance` (ADR 0031, migration 0024): lists read indexes
  made for them, titles are folded once, one step per page instead of the whole library, web client and JSON compressed.
  20,000 books, release build: the Library 409 -> 28 ms, by "last read" 17 s -> 37 ms, the series of one library
  19 s -> 0.05 s (8,000 books), 64 s -> 4 s of CPU for the same use, heap after it 48 -> 27 to 38 MB. Same answers: 2,688 answers of
  the old and the new server compared, none differs. `api/tests/large_library.rs` measures it (by hand). Not tried: the
  NAS, Arthur's library (the first start fills the sort keys: 2 to 3 s for 20,000 books). Log:
  `logs/perf-server.md`, with what was rejected and proposals (versioned cover URLs, KOReader hashes in the background).
- 2026-12-29: Android efficiency audit, on `audit/android-performance`: the stored library is sorted once and off the main
  thread, unchanged rows are not written, answers are parsed on OkHttp's thread, overlapping syncs share a round,
  positions reach the server at most once a minute (ADR 0032), comics and book pages ask in parallel, the
  player no longer recomposes the app, page bitmaps go when a comic closes, baseline profile. Rules to keep:
  `android/README.md`, "Speed and memory". No schema change. Not run on a device: frame times, RAM and battery are
  estimates; the full test, lint and release builds are left to CI. Proposals for the server: compress JSON, and a
  position write that names the row it replaces.
- 2026-12-28: ADR 0030, deleting books with a trash, on `feature/delete-books`: server (migration 0023, `db::trash`,
  `ingest::trash`, `/api/v1/trash`, `allow_delete` on libraries, `deletable` on items), web ("Delete…" in the book's
  gear, Trash on the Admin page), Android ("Delete…", Trash on the Menu tab). The server part was reviewed by a second
  agent; its findings are fixed. Not tried: the NAS (ZFS, uid 568, a volume without `:ro`), a real phone; the e2e step
  was not run locally. Decided by Arthur on 2026-12-28: a download of a deleted book
  becomes a phone book, a temporary copy goes: `POST /api/v1/items/deleted` tells a deleted book from lost access,
  `data/phone/DownloadKeeper` in the app does it (Room 14), and a restored book is linked back at the next sync.
- 2026-12-24: idle memory of the server, on `server/idle-memory` (ADR 0018, "Idle memory"): the image sets two more
  glibc variables, so freed buffers go back (heap after use 88 MB -> 24 MB, debug build, 1500 books); covers fetched
  for the Inbox are kept 10 minutes and 16 MiB at most; `just rss-check` reads the settings from the Dockerfile and
  its idle limit is 45 MB. In CI (release build): 49 -> 31 MB idle. Not tried on the NAS.
  `malloc_trim` (8 to 13 MB more) needs `unsafe`: Arthur does not want it.
- 2026-12-23: crash reports in the Android app, on `android/crash-reports` (Arthur: "sometimes the app crashes"): kept on
  the phone, Menu > Crash reports to share or delete, `mapping.txt` attached to each release (android/README.md, "Crash
  reports"). Not run on a device. Next: read the reports from Arthur's phone and fix what they show.
- 2026-12-22: review of PR #44 fixed on `t3/manga-server`: an age limit cannot lift a series' 18 rating; "Match again"
  keeps a decision when unsure; with `MOREADER_ANILIST=0` stored answers still fill and rate; split, merge, refresh,
  outages and locked values handled. The job spawned with AniList off (`main.rs`) has no test of its own.
- 2026-12-22: ADR 0029 server, on `t3/manga-server`: AniList provider (`MOREADER_ANILIST`), one match per comic series
  (migration 0022, job in `matcher::comics`), title rules with 65 real titles (`domain/tests/manga_quality.rs`),
  Identify for the whole series, `source`, series description and year, similar and "For you" for comics. Known limit:
  a Western comic without authors whose name and numbers fit one manga is matched ("Batman" up to volume 3 would be
  taken for Bat-Manga!). Not tried on a real library.
- 2026-12-22: ADR 0029 Android, on `t3/manga-android` (with the server's contract): Identify for comics (series note,
  no ISBN, "Identify…" in a comic series' menu), series description, year and "From AniList", "See on AniList". Also
  the review findings on "Look up" and "Translate". Android lint left to CI; not run on a device.
- 2026-12-22: ADR 0029 web, on `t3/manga-web`: Identify says it changes the whole series and has no ISBN for comics;
  the series page has the description, year, "From AniList" and Identify (gear); "See on AniList" in the popup. Has
  `t3/manga-server` merged for the types. Not run in a browser.
- 2026-12-22: ADR 0020 (v0.2.0) web, on `t3/lookup-translate-web`: "Look up" and "Translate" are two buttons, closed
  until pressed; "Look up" only for 1 to 3 words (8 characters in Japanese, Chinese and other unspaced languages);
  the two groups on first login and in Settings; "More languages" on the Admin page. Needs PR #35 first. Not run in
  a browser (e2e updated, left to CI).
- 2026-12-22: ADR 0020 last amendment, Android, on `t3/lookup-translate-android` (after PR #36): the popup of a
  selection has "Look up" (1 to 3 words; 8 characters in Japanese and Chinese) and "Translate", closed until pressed;
  "Translate" is left out where it cannot work. A missing dictionary or model has a Download button in the panel.
  First login and Languages have the two groups. Not run on a device.
- 2026-12-22: ADR 0023 amendment (v0.2.0) Android, on `t3/clipping-notes-android` (after PR #31): a sheet with an
  optional note before a quote, page or moment is saved; This book · Whole series and a search field on a book's
  clippings page. Journal search fixed: a book being read now says which clipping matched, and the matched words are
  shown even far into a long quote or note. Offline, a series is what the library cache and the last series page
  know: a gone volume that is in neither is left out. Not run on a device.
- 2026-12-22: ADR 0027 Android, on `t3/similar-books-android`: "Similar books" at the bottom of the book page and
  "For you" in the Journal; external books open a sheet. Last answers kept offline in `journal_cache` (50 book pages,
  no schema change). Needs the server's routes. Android lint not run locally; not run on a device.
- 2026-12-22: ADR 0023 (v0.2.0) server and web, on `t3/clipping-notes-web`: `GET /api/v1/series/{id}/clippings`; every
  way of saving a clipping on the web asks for an optional note first (`NoteDialog`); "This book · Whole series" and a
  search box on a book's clippings page. Needs PR #30 first. Not run in a browser (the e2e smoke test is updated, not
  run). On the web a gone volume's page has no switch (its series is not known there).
- 2026-12-22: ADR 0027 web, on `t3/similar-books-web`: `BookRow` with "Similar books" at the bottom of the book
  page and "For you" in the Journal (after "Reading now"), the dialog of a book that is not in the library. Needs
  the server PR (`t3/similar-books-server`, merged into this branch) first.
- 2026-12-22: ADR 0027 Android, on `t3/similar-books-android`: "Similar books" at the bottom of the book page and
  "For you" in the Journal; external books open a sheet. Last answers kept offline in `journal_cache` (50 book pages,
  no schema change). Needs the server's routes. Android lint not run locally; not run on a device.
- 2026-12-22: v0.1.9 app, on `t3/android-menu-tab` (ADR 0023, last amendment): the tabs are Library · Journal · Menu.
  The Library's "On this phone" toggle, the Menu tab (dot for a failed download or a waiting update), "Downloads and
  storage" and "Books on this phone" replace the Downloads tab and the account button. Not run on a device; version
  not bumped.
- 2026-12-22: v0.2.0 server, on `t3/similar-books-server` (PR #34): similar books and recommendations (ADR 0027):
  the two routes and the cover route, lists from Hardcover (`matcher::similar`: queue in the database, one
  fetch at a time, gives way to matching, 1000 requests a day), migration 0021, the library fallback and the
  ranking in `domain::similar`. With 10,000 books (debug build): similar 0.35 to 0.47 s, recommendations
  0.43 to 0.46 s (`cargo test -p api --test similar -- --ignored --nocapture`). Not tried against the real
  Hardcover API (no token here). Next: web and Android use it.
- 2026-12-22: v0.2.0 app, on `t3/bulk-select-android` (ADR 0028): selecting many books and series (long press, ⋮ menu,
  Select all, Hide with Undo, Unhide, Add to folder; offline, sent in batches of 500). Includes
  `t3/android-menu-tab`; needs the server routes of `t3/bulk-select-web`. Not run on a device; version not bumped.
- 2026-12-22: v0.1.9 server and web, on `t3/bulk-select-web`: selecting many books and series (ADR 0028):
  `works/ids`, `series/ids`, `series/works`, `me/hidden/remove`, the newly hidden ids from `me/hidden`;
  the ⋮ menu of the search row, tick boxes, select all, hide with Undo, add to folder. `ids` of
  10,000 books: 1.3 to 1.6 s in a debug test build. The e2e was adapted and extended, not run locally.
- 2026-12-22: v0.1.9 app, on `t3/android-menu-tab` (ADR 0023, last amendment): the tabs are Library · Journal · Menu.
  The Library's "On this phone" toggle, the Menu tab (dot for a failed download or a waiting update), "Downloads and
  storage" and "Books on this phone" replace the Downloads tab and the account button. Not run on a device; version
  not bumped.
- 2026-12-22: v0.1.8 Android, on `t3/android-library-journal-filters`: clippings inside the book's Journal card and a
  page of one book's clippings (the Clippings view is gone), Filter button with default filter, genres (book page,
  stats), Sort button and default sorting with a "Library settings" screen, the gear at the top right, the reading
  goal on the collapsed stats card (distinct books). Room 12. Not run on a device.
- 2026-12-22: v0.1.8 server, on `t3/v018-server` (PR #24): genres and tags (ADR 0026: 44 slugs,
  mapping in `domain::genre`, migration 0019, fill of older books), `/api/v1/genres` and
  `/api/v1/facets`, several genres and languages per filter, `genres` and `language` on work
  summaries, `library_filter` in the account settings, books with clippings and no read in the
  Journal (`include_clipped`), previews and matched clipping, a book's clippings in book order,
  books finished per genre. The API is described at the end of ADR 0023 and ADR 0026.
  Sorting: `author` and `published` work sorts, series `sort`, `library_sort` in the account
  settings, titles ordered without regard to accents (the `folded` SQLite collation).
  `author` goes by surname (`domain::author`, EPUB `file-as`, migration 0020).
  Review of PR #24 fixed: the fill (budget, pacing, partial answers, bad keys), a version of the
  mapping rules, old filters, stale records, linking keeps hand-set genres, and stricter genre
  mapping with an acceptance test on 52 real books (`domain/tests/quality.rs`).
  Next: web and Android use it.
- 2026-12-20: Wrote the scope and plan (`PLAN.md`) and the agent rules (`AGENTS.md`). No code yet.
- 2026-12-20: ADRs 0001–0007 accepted (SvelteKit, Kotlin, GitHub, content-first scanner,
  Tailscale, ratings per work, pluggable translation with downloadable languages).
- 2026-12-20: Toolchain: Rust 1.100.1 + `just` 1.60 in `~/.cargo`/`~/.rustup` (ZFS dataset
  `POOL_main/jupyter/rust`). No Docker in the dev container: images are built by GitHub Actions.
- 2026-12-20: Phase 0 so far: git repo (no commits yet), Cargo workspace (`domain`, `api`,
  `moreader`), `/healthz` + `/api/v1/info`, `openapi.json`, `justfile` (dev/test/lint/openapi/
  fixtures), fixture downloader. `just lint` and `just test` pass.
- 2026-12-20: Phase 0 done locally: `moreader healthcheck` subcommand, Dockerfile (distroless,
  HEALTHCHECK), `compose.yaml` for TrueNAS, CI (`ci.yml`: lint, test, docker build;
  `image.yml`: publish to GHCR), README. The Docker build and CI have not run yet (no Docker
  here, nothing pushed).
- 2026-12-20: Licence: MIT (`LICENSE`).
- 2026-12-20: Pushed to the private repo github.com/turdutra/moreader. First CI run green
  (lint, tests, Docker build) and `ghcr.io/turdutra/moreader:latest` published (private package).
- 2026-12-20: Phase 1, slice 1a: `db` crate (sqlx + SQLite, runtime-checked queries, ADR 0008).
  `Db::open` (WAL, foreign keys, embedded migrations) and `Db::open_in_memory`; migration
  `0001_initial.sql` (users, devices, series, works, authors, work_authors, items, item_files,
  chapters, covers); repositories for users, devices, works/authors and items/files, all tested.
  `moreader` opens `$MOREADER_CONFIG_DIR/moreader.db` (default `/config`) at startup;
  `openapi`/`healthcheck` do not. HTTP API unchanged.
- 2026-12-20: Orchestration: work is split into slices built by delegated agents (Sonnet high)
  in worktrees, reviewed by Opus low; the orchestrator merges to main, runs lint/test, pushes.
- 2026-12-20: Slice 1a review fixes: migration `0002` (libraries table + relative paths, partial
  unique index so missing files free their path, items.work_id RESTRICT, author/series name_key
  with Unicode normalisation, updated_at everywhere, redacted Debug for secrets).
- 2026-12-20: Slice 1e-base: SvelteKit 3 static web client embedded in the binary (`webui`
  crate, SPA fallback, cache headers), TS API types generated from openapi.json.
- 2026-12-20: Slice 1c: accounts (argon2id, opaque device tokens via bearer or HttpOnly cookie,
  CSRF header for cookie writes, first admin via env or /setup, admin user routes, login rate
  limit).
- 2026-12-20: CI fix: web built with Node 24 (npm 10 on Node 22 rejected the peer ranges).
- 2026-12-20: Slice 1b: `scanner` crate (EPUB/audio/PDF metadata, fingerprints v2 that survive
  MP3 re-tagging, multi-disc grouping, panic isolation, memory caps) and `ingest` crate (scan
  report into the DB: moves/renames by fingerprint, missing/reappeared, idempotent).
- 2026-12-20: Slice 1d: library API (libraries admin, works list/search/detail, covers +
  thumbnails, file streaming with Range, path confinement), `MOREADER_LIBRARIES`.
- 2026-12-20: Login limiter hardening from the 1c review (atomic reservation, no lock flush,
  per-IP limit, bounded hashing queue, redacted Debug).
- 2026-12-20: Web security: headers on every response, SvelteKit CSP in hash mode (ADR 0009),
  build fails if the embedded UI is missing.
- 2026-12-20: Metadata providers crate (Open Library, Google Books, Hardcover, Audnexus; scoring)
  ahead of phase 3. Google Books and Hardcover not verified live (no key/token).
- 2026-12-20: Phase 1 complete: scan worker (startup scan, MOREADER_RESCAN_MINUTES, daily purge
  of items missing > 30 days, scan status endpoint), end-to-end test, web pages (setup, login,
  library grid, work page with audio, settings, admin). CI green.
- 2026-12-20: Phase 1 polish: TOCTOU-safe file opening (/proc/self/fd check), canonical library
  roots (no config dir), thumbnail race + failure marker, library filter for users, Playwright
  browser smoke test (`just web-e2e`, CI job `e2e`).
- 2026-12-20: Phase 4: reviews (half stars, private), reads (want/reading/finished/abandoned,
  re-reads), history and stats pages (SVG charts), changes feed (migration 0005).
- 2026-12-20: Phase 2: EPUB reader (foliate-js vendored, ADR 0010), PDF reader (pdfjs-dist),
  persistent audio player (speed, sleep timer, chapters, Media Session), progress + listening
  sessions with last-write-wins sync (migration 0003). Hours listened in stats use it.
- 2026-12-20: Phase 3: metadata matching (background matcher, auto-apply threshold, Inbox, edit
  with field locks, cover upload, merge/split; migration 0004, `MOREADER_AUTO_MATCH`,
  `MOREADER_MATCH_THRESHOLD`).
- 2026-12-20: Phase 5: app passwords, OPDS 1.2 catalogue (/opds, HTTP Basic), KOReader kosync
  (/koreader, partial MD5 mapping to files; migration 0006, ADR 0011).
- 2026-12-20: Fix from the CI browser test: GET my review answers 200 null instead of 404.
- 2026-12-20: Android phase 6b-1: the ebook reader (ADR 0013). `:feature:reader`: Readium 3.4.0 for EPUB/PDF
  (navigator fragments in Compose, preferences with the brand themes, contents, slider, tap zones), foliate-js in
  a locked-down WebView for MOBI/AZW3/FB2 (asset loader, request policy, CSP header, one-way checked bridge).
  Books are downloaded with the app's one OkHttp client and opened from the cache; positions use the web's
  Readium Locator format both ways (tested with locators generated by the web's code), saved 5 s after the
  last page turn and on pause, `409` offers "jump to the newer position from <device>". Found: Readium does
  **not** disable book scripts or add a CSP (verified in the 3.4.0 sources); EPUB pages therefore go through a
  sanitizing container plus a CSP `<meta>`. Not run on a device. Details in `android/README.md`.
- 2026-12-20: ADR 0012 formats: comics/manga (CBZ/CBR(pure-Rust rars)/CB7/CBT, image folders,
  ComicInfo, Kavita-style names, series pages, comic reader RTL/double/webtoon, OPDS-PSE),
  MOBI/AZW3/FB2 (migration 0007). Visual identity from the logo (docs/brand, tokens, fonts).
- 2026-12-20: Android phase 6: skeleton (login, library, Room, cleartext guard), comic reader
  module, Readium EPUB/PDF + foliate WebView for MOBI/FB2 (ADR 0013), Media3 audio player,
  series; review fixes (sign-out wipe, EPUB CSP that would have blocked Readium, page memory
  caps, outbox for listening time, generation-checked 401s, MediaSession gate). CI builds the APK.
- 2026-12-21: ADR 0014: access control on every route (db::access + completeness test from the
  real router), age ratings normalised (unknown spellings restricted), resync after access
  changes, hiding, folders/reading lists/smart folders, filters, comic bookmarks, user access
  admin, send to e-reader (migrations 0008, 0009); web screens + generated types + e2e steps.

- 2026-12-21: Dictionaries from the web (ADR 0020 amendment): Admin → Dictionaries installs,
  rebuilds and removes them; a one-at-a-time background job downloads kaikki.org's file
  (compressed) or takes `dictionaries/import/<lang>.jsonl[.gz]`, with progress and cancel. CLI
  unchanged. Not yet done on the NAS itself (read-only container, 1 GB limit).
- 2026-12-21: Review of that (PR #5): caps on decompressed input, line and list sizes; free space
  reserve watched while downloading and building; one build per language (`flock`).
- 2026-12-21: One-time invite links (ADR 0021), branch `t3/one-time-invite-links`, not merged:
  migration 0013, admin create/list/revoke (404 for others), public check/redeem with a per-address
  limit, web (Admin → Users, `/invite/[code]`), Android ("I have an invite link" and the
  `moreader://invite` deep link), tests on all three.
- 2026-12-21: Identify for everyone (ADR 0022): per-user "may identify books" (on by default,
  Admin → Users → Access), identify and the needs-review flow for visible works (404 otherwise),
  who/when recorded and shown to admins, 30 candidate searches per user in 5 minutes, ISBN field
  (server + web), "Identify…" in the Android book menu (disabled offline). Editing, merge, split
  and "Match again" stay admin-only. Migration 0014 (0013 is the invite links', 0015 title
  linking), Room 8. Not run
  on a real device or against live providers.

- 2026-12-21: English and Brazilian Portuguese everywhere (branch `t3/add-web-android-i18n`, not
  merged): one catalog in `i18n/` for web and Android (`just i18n`, `i18n/README.md`), language
  picker in web Settings and on the Android Languages screen (per-app language), known server error
  codes worded by the clients, checks against hard-coded text. Server messages, OPDS and e-mails
  stay English. Not tried by a human on a device or browser; the Portuguese needs Arthur's read.
- 2026-12-21: Journal + Clippings **server API** (ADR 0023 "API", branch `t3/journal-clippings-api`, not
  merged): migration 0016 (rebuilds `reads` for month/unknown dates; `clippings`, `reading_goals`),
  clipping CRUD and resolve, journal timeline + summary + "I read this before", reading goal,
  Markdown export; `openapi.json` and web types regenerated (additions only). Review fixes (PR #13):
  the purge keeps works with reads, reviews or clippings as "gone" works (ADR 0014 amendment), and
  clients hear when a clipping loses its file. Next: web and Android Journal.
  Follow-ups (branch `t3/gone-works-library-ids`, not merged): deleting a library forgets its id in
  gone works and orphaned clippings (ids are reused); a re-added file rejoins its gone work by title
  and author too (migration 0018; 0017 is PR #15's). "Merge duplicate books" skips gone works.
  **For the client PRs:** undated reads (`date_precision: "unknown"`) must sort last, under
  "Earlier" (today `ShelfRepository.kt` and web `history.ts` fall back to `created_at`, so they land
  in the year the read was added); month reads show no day; an entry with `work.gone` has no book
  page to link to; `409 read_exists` needs its wording in `i18n/` (`common.serverError.*`).
- 2026-12-21: Books from the phone, Android core (ADR 0024, see its amendment): import from the file picker and "Open
  with"/Share, the phone catalogue (Room 9) on the Downloads tab, the existing readers and player, fingerprint linking
  (`GET /api/v1/items/by-fingerprint/{fp}`), sign-out keeps them. **Next:** the Library's "On this phone" chip, phone
  badge and "+" (after the three-tabs Library is merged). Not yet tried on a phone.
- 2026-12-21: Review fixes on the same branch (linking keeps the phone copy until the server item has everything; a
  pending check belongs to the account that added the book; limits for hostile files; finished carries over), and the
  Downloads tab now opens on the books, with Download settings behind a gear and in the account menu. PR #19 also adds
  Room version 9: whichever merges second renumbers its migration.
- 2026-12-21: Books from the phone in the Library (ADR 0024, "in the Library"): the "On this phone" chip (Room only),
  phone books mixed into the Books view with a badge, "+" in the top row, the book's page; Room 11 (`linkedItemId`).

- 2026-12-21: Journal, Clippings and three tabs, **Android** (branch `t3/android-journal-clippings-tabs`, not merged):
  Library · Journal · Downloads, Books/Series/Folders in the Library, the Journal (timeline built from Room, stats,
  goal, filters, export), capture of quotes, pages, regions and moments, offline through the outbox, visits that never
  move the saved place, review and note drafts kept in Room. Room 10 (phone books are 9; resets the changes cursor once). Clippings of a phone book stay on the phone and move with the notes when the book is linked. Not run on a
  device; the list of what only a phone can show is in `android/README.md`. Left out: quotes from text PDFs (Readium
  has no selection there), capturing an image inside an EPUB.
- 2026-12-21: Android offline always works (branch `t3/android-local-first`, on top of PR #19; ADR 0015 amendment 3):
  local first on every screen with stored data, one definition of "server unreachable" (also captive portals, DNS,
  TLS, gateway errors), short timeouts for interactive reads, probe with backoff, books not on the phone marked while
  offline, readers open at the stored place and never save the opening position back.

- 2026-12-21: Journal + Clippings **web** (branch `t3/journal-clippings-library-web`, not merged):
  Library · Journal menu, Library Books·Series·Folders with chips, the Journal (stats strip and
  charts, timeline, reviews in place, deep links), Clippings wall, one-line review on the book
  page, "Save as clipping / page / region / moment" in the readers and player, `?clipping=` opens
  the spot. The old `/history`, `/stats`, `/series` and `/folders` pages redirect. The four points
  above are done for the web. Not done: saving an image region inside an ebook (opening one works).
  Not tried by a human in a browser or on a phone; touch long-press and free-crop by dragging have
  no automated test.
  Review of PR #16 done: visiting a clipping or a moment never moves the saved position
  (`reader/visit.svelte.ts`; web rule, the app must match), review drafts are kept per book, and the
  should-fix items. Also fixed: changing a setting in the EPUB reader looped (also on `main`).
  Later: adopt the server's per-series counts in the Series view.

- 2026-12-21: First-login setup and per-account settings (ADR 0025, branch `t3/account-setup-settings`,
  not merged): migration 0017 (0016 is the Journal server's, PR #13), `GET/PATCH /me/settings` and
  the settings in `/me/changes`; web `/welcome` screen, settings saved with the account; Android
  setup screen, Appearance (System / Light / Dark) in the account menu, settings applied at sign-in
  and sync. Not tried on a real device or browser; the new browser step runs in CI only.
- 2026-12-21: Books from the phone, Android core (ADR 0024, see its amendment): import from the file picker and "Open
  with"/Share, the phone catalogue (Room 9) on the Downloads tab, the existing readers and player, fingerprint linking
  (`GET /api/v1/items/by-fingerprint/{fp}`), sign-out keeps them. **Next:** the Library's "On this phone" chip, phone
  badge and "+" (after the three-tabs Library is merged). Not yet tried on a phone.
- 2026-12-21: Review fixes on the same branch (linking keeps the phone copy until the server item has everything; a
  pending check belongs to the account that added the book; limits for hostile files; finished carries over), and the
  Downloads tab now opens on the books, with Download settings behind a gear and in the account menu. PR #19 also adds
  Room version 9: whichever merges second renumbers its migration.
  The Series and Folders views use the server's counts (`matching_count`, `finished_count`).
- 2026-12-21: Review fixes of PR #22: no position replaces another device's without asking (readers, player, outbox),
  one odd endpoint no longer flips the app offline, the list keeps its scroll position, certificate and unknown-host
  messages. #19 and #23 land through #22 (v0.1.7 release candidate).

## Next
- Try the offline behaviour on a phone: captive portal, broken Private DNS, Tailscale switched off, AdGuard.
- Invite links: merge the branch after review; try the link and "Open in the app" on a real phone
  (the deep link and `launchMode="singleTask"` were only tested with Robolectric).
- 2026-12-21: Android phase 7 merged (downloads, outbox + sync with resync, folders/hiding in the
  app, R8 release 11.4/9.7 MB per ABI). Fable 5.2 review done: logs/fable-review.md (top 10).
- 2026-12-21: Review items done and merged: #1-#4 scanner (17 MB scan peak instead of 517 MB,
  incremental rescans, big-PDF reader, quarantine; ADR 0016, 0017), #5/#7 Docker + CI supply
  chain (ADR 0018), #8 accounts (setup code, password reset, sign out everywhere; ADR 0019),
  Android background downloads (VPN-safe Wi-Fi rule, expedited, Android 15 timeout).
- 2026-12-21: #6/#9/#10 + scanner follow-ups merged (page memory caps, provider caps, lookup
  opt-out, rss-check in CI). All ten review items + Android download hardening are done.
- 2026-12-21: Reader 2 merged (server, web, Android): annotations + Markdown export, search in
  book, read aloud, dictionary/translation with phrase selection. Matcher fix (Google Books off
  without a key, provider cooldown). Released v0.1.1.
- 2026-12-21: Book page redesign (one gear menu for everyone, read/download button with a
  dropdown, hollow stars that prompt a review), reviews always private, Inbox page removed
  (needs-review badge + filter), per-user visible libraries (`library_ids` on works; Android
  Room v6), phone header wraps. Released v0.1.2. Deployed on TrueNAS by Arthur.
- 2026-12-21: Dependabot PRs #1-#4, #6, #7 merged. CI cut down: Android in its own path-filtered
  `android.yml`, Docker test build only on PRs, doc-only changes skipped, superseded runs
  cancelled.
- 2026-12-21: Repo made public as github.com/turdutra/moreader with the history rewritten to the
  GitHub no-reply address (old repo kept private as turdutra/moreader-archive; backup bundle in
  logs/). CI green on the public repo. Phone menu button in the web UI; Dependabot updates merged
  (Kotlin 2.5, Gradle 9.9.4, ktlint 15; setup-gradle replaced by setup-java's Gradle cache). The
  ten review items re-checked in the code: all done. Browser tests now run in the dev container.
- 2026-12-21: v0.1.3 released (image + signed APKs on the GitHub release; release tags now attach
  the APKs automatically). Android signing key in deploy/android-signing/ (git-ignored) and in the
  `android-signing` environment (main + v* tags). Arthur's NAS still runs 0.1.0 (hence 404 on
  /api/v1/dictionaries in the app): he updates to 0.1.3.
- 2026-12-21: formats are linked by title + author (branch t3/title-author-work-linking, ADR 0006
  amendment): scan, one-off pass after migration 0015, admin "Merge duplicate books", splits
  remembered. Not tried on Arthur's real library yet. The Android app has no button for it.
  Review fixes (PR #4): the pass never drops a rating or review, the admin merge answers 409
  while a scan runs, differing ISBNs and a one-sided series index keep works apart only within one
  format (EPUB and MOBI with their own ISBNs link), and an ISBN join across audiences copies no
  metadata.
- 2026-12-21: Android downloads (branch `t3/android-uidt-bulk-downloads`, not merged): "Download all" runs as a
  user-initiated data transfer job on Android 14+ (WorkManager otherwise), in reading order, 2 items at a time;
  asking again fetches only what is missing; storage section (bar, sort, "Remove finished books"), "After finishing
  a book" (Ask / Remove with Undo / Keep), no removal while a book is open (ADR 0015, amendment 2; Room v7).
  Review of PR #7 addressed (leaving a screen mid-queue, removal during a transfer and at sign-out, finishing a
  book with another format still arriving, a retry charged twice, colliding job ids, broken items at the head).
  Checked: the unit tests of the touched packages (292), `assembleDebug`, `ktlintCheck lint`. Left to CI: the full `test`, `assembleRelease`, `lintRelease`. The new strings are English only.
  Problems: not run on a device (the job itself, its notification, reboot, the Wi-Fi hand-over, removal at close);
  the branch adds Room migration 6→7, so another branch adding a version 7 must be renumbered.
- Running (agents): invite links (one-time account creation, ADR 0021); admin installs dictionaries
  from the web UI (download from kaikki.org + build in the background).
- Queued: "Identify" (search the providers, pick the right book, apply) in the Android app, and
  for non-admins too (Arthur, 2026-12-21): today identify/edit routes are AdminUser-only and the
  app has no identify at all. Plan: a per-user permission "may identify books" (on by default,
  admin can turn it off), only for works the user can see (404 otherwise), who/when recorded;
  new ADR (changes ADR 0014's admin-only metadata editing).
- Next, after invites merge: full Brazilian Portuguese translation of web + Android with tests that
- Also running (agents, started 2026-12-21 after installing mold + line-table debug info so four
  agents fit in RAM): linking items to works by title + author, accent-insensitive, with a one-off
  pass over existing works; "Identify" in the Android app and for non-admins (permission
  `can_identify`, on by default; ADR 0022).
- 2026-12-21: invite links merged (with review fixes); library search row holds the account button
  (no title bar). pt-BR translation agent started (shared catalog i18n/*.json). Storage management
  and "after finishing a book: ask / remove / keep" added to the downloads agent.
- 2026-12-21 17:30: machine overloaded (load ~150, six agents compiling). Paused with WIP commits:
  identify (t3/identify-books-for-everyone a214f1c), downloads/storage (t3/android-uidt-bulk-downloads
  3121256, only verification left), in-app updates (t3/android-in-app-updates 12bcad7), pt-BR
  (t3/add-web-android-i18n). Running: review fixes of dictionaries (PR #5) and title linking (PR #4).
  Resume two at a time. v0.1.4 released; v0.1.5-rc.1 (ML Kit R8 keep rules) building on GitHub.
- 2026-12-21 evening: v0.1.5 released (dictionaries admin, title linking, bulk downloads + storage,
  Download split button, EPUB fixes, ML Kit R8 keep rules). Merged: #9 identify. Open: #11 pt-BR (last
  catch-up), #10 in-app updater (review fixes). Started: Journal + Clippings server API (agent).
  Agents now build light locally and push PRs; GitHub CI runs the suites
  (/home/coder/projects/.toolchains/AGENT-WORKFLOW.md).
- Next after pt-BR + identify merge: Journal / Diário and the three-tab layout (ADR 0023): Library
  (Books · Series · Folders), Journal (history + stats + reviews, deep links to entries), Downloads.
  Includes Clippings / Recortes (quotes, free-crop regions, pages, audiobook moments) with deep links
  back into the reader; highlights stay plain markup (ADR 0023 amendment).
- 2026-12-21 20:35 UTC: v0.1.6 prepared (pt-BR #11, identify #9, in-app updater #10, Journal server #13,
  faster Android CI #14: three parallel jobs). Open: #15 first-login setup and #16 Journal web (both in
  review fixes). Building: Journal Android, phone books core, server follow-ups (library id reuse, gone
  books rejoin by title, per-series and per-folder counts). Rule for all clients: visiting a clipping
  never moves the saved position; drafts of reviews and notes are never lost. New agents:
  claude-sonnet-5-6, medium effort.
- Requested for v0.1.7 (Arthur, 2026-12-21): Downloads opens on the books, its options move to a
  "Download settings" screen behind a gear and in the account menu (in #17); offline always works, local
  data first, whatever is wrong with the network (branch t3/android-local-first, on top of #19).
- Idea for v0.1.8, not decided: app tabs become Library, Journal and Menu. Downloads becomes an "On this
  phone" filter in Library (only after local-first has been tried on a real phone); the account button
  becomes the Menu tab (downloads and storage, language, appearance, libraries, updates, sign out).
- 2026-12-22 03:10 UTC: v0.2.0 started (Arthur: as quickly as possible): app tabs Library, Journal, Menu
  (last amendment of ADR 0023), branch `t3/android-menu-tab`. App only, no server or web change.
- 2026-12-22, also in v0.2.0 (Arthur): similar books and "For you" (ADR 0027), branches `t3/similar-books-server`,
  `t3/similar-books-web`, `t3/similar-books-android`. So v0.2.0 needs a server update too.
- 2026-12-22, also in v0.2.0 (Arthur): select many books or series, select all that match, hide or add to a folder
  (ADR 0028), branches `t3/bulk-select-web` (with the server part) and `t3/bulk-select-android` (after the Menu tab).
- Versions (Arthur, 2026-12-22): the release after v0.1.8 is v0.2.0. What was planned as v0.1.9 (tabs, similar books,
  selecting many) is v0.2.0; there is no v0.1.9.
  Ideas Arthur gives while v0.2.0 is being built go into v0.2.0 too.
- 2026-12-22, also in v0.2.0 (Arthur): a note for every kind of clipping, and clippings of a whole series (last
  amendment of ADR 0023), branches `t3/clipping-notes-web` (with the server part) and `t3/clipping-notes-android`.
- 2026-12-22, also in v0.2.0 (Arthur): "Look up" and "Translate" as two buttons, closed until pressed, explained at
  the first login (amendment of ADR 0020), branches `t3/lookup-translate-web` and `t3/lookup-translate-android`.
- 2026-12-22, also in v0.2.0 (Arthur): manga metadata from AniList (ADR 0029), on `t3/v020-manga` (after #40).
- 2026-12-22 06:26 UTC: v0.2.0 released from ca16e6b (image, signed APKs, release notes). All CI green (server, web and
  image on 0b51302; only android/ differs after it). Not tried yet: a real phone, the real Hardcover API, manga on a
  real library.
- 2026-12-22, v0.2.0 complete on `t3/v020-manga` (PR #43, with #29 to #45): tabs, similar books and For you, selecting
  many, clipping notes and series clippings, Look up and Translate, manga from AniList. All reviewed; must-fixes done.
  Full CI green on 3aa7d56; browser tests (38) and the 0.1.8 to 0.2.0 update rehearsal passed locally. Not tried:
  a real phone, the real Hardcover API (no token here).
- 2026-12-22 03:05 UTC: v0.1.8 released from 7c3b065 (image, signed APKs, release notes): Filter button and
  sorting with defaults, genres and tags, clippings inside the book's Journal card, finish dates, gear at the
  top right. All CI green on main and on the tag. The 0.1.7 to 0.1.8 server update was rehearsed on real
  binaries with 6,005 test books. Not yet tried on a real phone.
- 2026-12-21 23:37 UTC: v0.1.7 released (image, signed APKs, release notes): Journal and clippings on web
  and app, three tabs, local-first offline, first-login setup, books from the phone, new Downloads tab. The
  0.1.6 to 0.1.7 server update was tried on real binaries with test data. First release offered by the
  in-app updater: not confirmed on a phone yet.
- v0.1.8 (Arthur, 2026-12-22): clippings inside the book's Journal card, no Clippings view; one Filter button in
  Library with Apply and Make default (ADR 0023 amendment); genres and tags from the providers (ADR 0026).
  Still an idea: tabs Library, Journal, Menu, after offline mode has been tried on a real phone.
- 2026-12-22, web (branch `t3/journal-finish-dates`): Journal cards say when a book was finished ("Finished
  20 Nov 2026 · started 1 Nov", a month, or "Add the date you finished") and edit those dates in place; shared
  wording under `common.*` for the app.
- 2026-12-22, v0.1.8 web, same PR: review fixes (defaults never erased by tags or conditions, commas in tags,
  hidden books on series and reading lists, linked books beyond the first page, note drafts), the gear in the
  book page's top right corner, and sorting (Sort button, "Use as default", Library section in the settings).
- 2026-12-22, v0.1.8 web (branch `t3/journal-clippings-library-filters`, on the server's `t3/v018-server`):
  the Journal is one list with books that only have clippings and a clippings row per card; a page per book at
  `/journal/works/<id>/clippings` (old addresses redirect); one Filter button with Apply, Make default (account,
  copy in localStorage) and Clear; genres and tags on book and series pages and in the editor; books per genre
  in the statistics. Web choices: filter-builder conditions stay as "More conditions" in the dialog (not part of
  a default, nor are tags); the active-filters line also shows "Back to default" when nothing is on.
  Also in: Sort button and default sorting, gear at the top right, goal on the collapsed card.
  Planned for v0.1.9, not confirmed: tabs Library, Journal, Menu. Downloaded books only in Library ("On this
  phone"); Menu > Downloads and storage is one page with running downloads, space used and the settings
  (no separate downloads tab, so no gear needed there).
- 2026-12-21 22:05 UTC, v0.1.7: in main: #13/#18 Journal server, #16/#21 web Journal and Library, #17 phone
  books and the new Downloads tab, #20 test helper. Still open and stacked, landing together through #22
  (local-first offline, release candidate): #19 app Journal incl. #15 first-login setup, #23 "On this
  phone". Position rule: a device never replaces a place another device moved further without asking.
  Known limits: no text selection in the app's PDF reader, no clipping of images inside EPUBs, smart
  folders and never-opened series need the server.
- v0.1.7 plan (Arthur, 2026-12-21): first-login setup + Journal/Clippings/3 tabs + books from the phone
  together; phone books built in parallel except the Library badge/chip, added after the Journal Library merges.
  Merge order: #11 pt-BR first, then #10 updater, #13 Journal server API.
- (merged into v0.1.7) books from the phone (ADR 0024): import or "Open with moreader", shown in Library with an
  "On this phone" chip, same readers, linked to the server copy when the fingerprint matches, else local.
- After merging the other branches in flight: run `just i18n-check`, which names their strings that
  are not in the catalog; add them to both JSON files, then `just i18n` (i18n/README.md).
- Then: ML Kit vs LibreTranslate on the NAS; confirm nginx (`172.16.0.1:6767:8080`); new
  Dependabot PRs on the public repo.
- Not tested by a human yet: every client on a real device/browser (readers, player, lock screen,
  gestures); RAR support against real `.cbr` files (`MOREADER_TEST_COMICS`).
- Final step (Arthur, 2026-12-20): after phase 7 is merged, a Claude Fable 5.2 agent reviews the
  whole codebase (server, web, Android, Docker/CI) for security and memory efficiency and
  PROPOSES changes (no edits); the orchestrator brings the list to Arthur.

- 2026-12-21: Android in-app updates (`app.moreader.update`): version numbers from the release tag (else
  `server/Cargo.toml`), check of GitHub's latest release (once a day on start + "Check for updates" in the account
  menu), verified download (GitHub's SHA-256, same package and signing key, higher versionCode) and a
  PackageInstaller install. ADR 0018 amended, `android/README.md` "Updating the app". Not yet tried on a phone:
  the system dialogs, the "install unknown apps" round trip, and an update from one signed release to the next
  (needs two releases that have the updater). The strings are in `strings.xml` (`update_*`, `menu_check_updates`)
  and need pt-BR.

- 2026-12-22, after v0.2.0 (Arthur's feedback, branch `t3/one-kind-of-tag`): one kind of tag on book and series pages,
  "On this phone" only as a filter chip, and temporary copies listed there; green and yellow download arrows on covers. Offline, a series
  with nothing on the phone is dimmed like a book. "Similar books" on the series page (new route, also on the web).

- 2026-12-22 14:41 UTC: v0.2.1 released from 4b85244 (PR #46; image, signed APKs, notes; all CI green). No migration; the server is
  needed for similar books of a series. Not tried: a real phone, the real Hardcover API.

- 2026-12-24: v0.2.2 prepared from PR #48: less idle memory. No migration, no change in the app.
- 2026-12-29: v0.3.0 prepared: deleting books (#49), crash reports (#47), faster (#55, #56), safer and steadier (#57, #59),
  offline changes that do not hold each other back. Migrations 0023 and 0024 (an older server cannot open the database afterwards).
  Not tried: a real phone, the NAS, Arthur's library.
- 2026-12-29 16:07 UTC: v0.3.0 released from 41c13a0 (PR #60; image, signed APKs, notes). The Android tests failed once on `main` and
  passed on a re-run: `ReaderViewModelTest` left view models at work after its end. Fixed.
- 2026-12-29 (branch `feature/open-reader-directly`): a book in the app's Continue row opens the reader or the player at once, as on the
  web, and the cover on a book's page opens what the main button opens (app and web).
- 2026-12-29 (branch `feature/filter-order`): the groups of the Filter button go by how often a choice changes, app and web; of the
  genres the 8 with most books first, the others after "Show all" (ADR 0023, amendment).
- 2026-12-29 (branch `feature/continue-recent`): the Continue row lists what was read in the last 14 days, and always the 3 latest (ADR 0023,
  amendment; decided by the server).

## Problems / notes
- Long command output goes to `logs/` (git-ignored).
- GitHub from this machine: `source /home/coder/projects/.toolchains/gh-env.sh`, then `gh …` and
  `gh_git push …` (token in the gh config there, mode 600; never in the repo or git config).
- Builds on this machine: `source /home/coder/projects/.toolchains/rust-env.sh` (mold linker, sccache
  shared by every worktree, 3 jobs). From 2026-12-21 new agents push their branch and open a pull
  request: GitHub CI (free, public repo) runs the full suite; locally agents run the tests of the
  area they changed, and the orchestrator reruns everything only when a merge had conflicts.
- Agents share one CARGO_TARGET_DIR (low RAM); the orchestrator verifies merges with its own
  `server/target-orch` to avoid half-rebuilt crates from parallel agents. Stale-build symptom: impossible unresolved
  imports of workspace crates; fix with `touch server/crates/*/src/lib.rs`.
- GitHub Actions stopped on 2026-12-21 (private repo minutes used up); solved by making the repo
  public (free minutes).
- `just test` can get the linker OOM-killed when RAM is short (~6 GB free); rerun with
  `CARGO_BUILD_JOBS=3`.
