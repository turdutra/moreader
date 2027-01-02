# moreader for Android

Native Kotlin + Jetpack Compose client for a moreader server (ADR 0002). Phase 6a: connect to a server,
sign in, browse the library with covers, open a book's details. Phase 6b: read EPUB, PDF, MOBI/AZW3 and FB2
(`:feature:reader`, ADR 0013), the comic and manga reader (`:feature:comic`, ADR 0012), the audio player (Media3)
and series. Phase 7 adds downloads for offline use, offline-first data with sync, folders, hiding and comic bookmarks
(ADR 0015, ADR 0014), and the release build. See `PLAN.md` for the whole picture.

What works now:

- Onboarding: server address (checked with `GET /api/v1/info`, shows name and version, tells you to finish
  the setup in the web UI on a fresh server), login (the phone model is the name of the session),
  sign out (revokes the token on the server, then wipes the device).
- Invite links (ADR 0021): "I have an invite link" on the first screen takes a pasted
  `https://<server>/invite/<code>` and makes the account. `moreader://invite?server=...&code=...` (the web page's
  "Open in the app") opens the same screen with the link filled in; nothing is sent until you press a button.
- Library: grid of works with covers, search, Sort and Filter, paging, a Continue
  row, pull to refresh, empty/error/offline states. On a tablet (840 dp or wider) the list and the detail
  of the selected book sit side by side.
- Work detail (the same page as the web client): cover, title, credits, series, chips, then one row of buttons and
  the description (folded, "Show all"). The buttons: **Read** / **Listen** / **Continue at 42%** / **Continue at
  1:02:05** for the format used last, with ▾ for every format and how far it is; **Download ▾** (per format, with
  its size); five stars (tap to rate, which offers a review; tap the same rating to clear it); **Status ▾** (with the
  reading history). The **gear** is at the top right: folders, hide, review, notes and highlights (with the Markdown export), file
  details, and **Identify…** for whoever may (ADR 0022). Admins also get "Open in browser" there for the admin
  tools, and see who identified a book; who may identify sees a "Needs review" chip. Reviews are private.
- **Identify** (ADR 0022): the server's suggested matches, or a search by title, author and ISBN; a result shows
  its cover, title, authors, year and source and is applied after a confirmation, or the book is marked as having no
  match. Online only; the menu entry is disabled offline.
- Reading: every EPUB, PDF, MOBI/AZW3 and FB2 file opens in the app. The book is downloaded with the app's own HTTP client into the cache (re-checked with the server's
  ETag on each open; the last six stay, and signing out removes them all) and opened from there; an EPUB already while the
  rest of it is on its way (ADR 0035). EPUB and PDF use the Readium toolkit, MOBI/AZW3/FB2
  use foliate-js (the web client's engine) in a locked-down WebView. One screen for all of them: table of
  contents, progress slider, tap zones (outer quarters turn the page, the middle shows the bars) and swipe, and
  a settings sheet (paper/sepia/night/auto theme in the brand colours, text size, font including a
  dyslexia-friendly one for EPUB, line spacing, margins, pages or scroll, the book's own styles on or off, keep
  the screen on). The position is saved on the phone 5 s after you stop turning pages and sent to the server at most once
  a minute, and when the screen pauses (ADR 0032), in the same Readium Locator format the web client writes, so a book continues where you left it on the
  other device. If another device saved a newer position meanwhile, the app asks whether to jump to it.
- Local first (ADR 0015, amendment 3): what is stored shows at once and the server refreshes it afterwards; downloaded
  and cached books open without any request. "Offline" means the server cannot be reached properly (no route, DNS,
  timeout, TLS, captive portal, gateway error), not what the phone says about its network. Then a small line says so,
  books that are not on the phone are dimmed and marked, and the app comes back by itself.

- **Audio player** (6b-2): see "Audio player" below. A mini player sits above the navigation on every screen
  while a book is loaded; tap it for the full player (cover, scrubber over the whole book, chapters, speed, sleep
  timer, skip buttons).
- **Comics**: "Read" on a comic opens the reader from `:feature:comic`, with the pages and progress from the server,
  settings remembered per series, and a "Next: Vol. 3" card at the end.
- **Series**: cards among the books (ADR 0034; with an older server a Series view of its own) and a series screen with the volumes and chapters in server order, how far
  you got in each, and a Continue button (first unfinished). Library cards show "Vol. 2 Ch. 10"; the work detail
  shows reading direction, genres, tags and age rating.

- **Offline (phase 7, ADR 0015).** "Download" on a book, comic or audiobook (and "Download all" on a series or folder, after
  a size confirmation) keeps it in the app's private storage; the readers open the local copy first, so they work with no
  server. "Downloads and storage" on the Menu tab has the running and failed downloads, the books on the phone (with their
  sizes) and the settings (Wi-Fi only, storage limit, comic page width, after finishing a book, background downloads).
  Positions, ratings, reviews, read status, hiding, folders and comic bookmarks are written to Room at once and
  queued; they reach the server when there is a network, and the server's changes are pulled in (`resync` aware).
- **Storage.** "Downloads and storage" starts with the space used against the limit. The books page has the sort order
  (last opened, size or title) and a ⋮ menu that checks for changes and removes the finished books or everything. A line
  appears under the space used only when something stops downloads (waiting for Wi-Fi, storage full, the app restricted in the background). "After finishing a book" asks (default), removes (with Undo) or keeps
  the download. A book open in a reader or loaded in the player is removed only when it is closed (ADR 0015,
  amendment 2).
- **Shelves (ADR 0036)**, with a server that says `features.shelves`; see "Shelves and one filter" below. An older server
  keeps what the next point says.
- **Folders and hiding (ADR 0014).** A Folders tab (tree, reading lists in order, create, rename, move, delete), "Folders"
  and "Hide / Unhide" on a work, "Show hidden" in the Library's filter, and a star in the comic reader that bookmarks the
  current page (a list of the bookmarks opens from the top bar). All of it works offline.
- **My libraries (ADR 0014).** "Libraries" on the Menu tab: untick one to leave its books out of the grid, series,
  search and Continue row (not access control; downloads stay). Works offline through the outbox. The works list and
  detail say which libraries a book is in (`library_ids`), and the app keeps that with the cached work. The Continue
  row does not say, so the app fetches the detail of a book in it that is not cached yet.

- **Deleting and the trash (ADR 0030).** "Delete…" is the last entry of a book's gear when the server says an item is
  `deletable` (not cached: it needs an answer of the server); "Trash" on the Menu tab, for admins.
- **Copies of deleted books (ADR 0030).** Before a download is removed for a 404/403, `POST /api/v1/items/deleted`
  says whether the book was deleted; the same is asked about every download and cached copy after each sync. A deleted
  complete download becomes a book from the phone (`data/phone/DownloadKeeper`, the reverse of the linker: position,
  highlights and bookmarks go along, clippings do not); a temporary copy goes; anything not in the answer is removed
  as before; without an answer nothing changes. Such a book is looked up again at each sync, whatever the setting for
  new phone books, and linked back once restored. An open one waits until it is closed.

## Journal, clippings and three tabs (ADR 0023)

- **Tabs:** Library, Journal, Downloads. The Library switches between Books and Folders (with an older server: Books,
  Series and Folders). Books shows one card for two or more matching books of a series (`LibraryEntries.kt`, also for
  what is stored and "On this phone"). Each view keeps its
  own search while the app runs, and the last view comes back after a restart. A series or folder opened from a
  filtered view shows only the matching books.
- **Filter and Sort** (amendment of 2026-12-22): one filter for all three views (`data/library/LibraryFilter.kt`: sent
  to the server in its filter language, applied by the same rules to what is stored), with Apply, Make default and
  Clear; the line under the top says what is on. Sorting (`LibrarySort.kt`) orders the cache as the server orders its
  pages and places phone books by the same key. The defaults are account settings (`library_filter`, `library_sort`;
  "On this phone" stays on the device) and are also on the Menu tab under "Library settings". With an older server
  there is no Make default, no default sort and no sort by author or year.
- **Journal:** one list of books. A book with clippings and no read has a card dated by the newest one; a card's
  clippings row opens that book's clippings page. The timeline is built on the phone (`data/journal/Timeline.kt`, the same rules as the server's) from
  the synced reads, reviews, clippings and positions, so it reads offline. The server is asked for what Room cannot
  know: the titles of books never browsed here (`journal_works`) and the statistics (`journal_cache`, shown again
  offline). A book whose files are gone (`work.gone`) has no book page.
- **Clippings:** quotes from selected text or a highlight (EPUB, MOBI, FB2; Readium offers no selection in a PDF),
  pages and regions of comics and PDFs (long press on a comic page, else the scissors menu), audiobook moments from
  the player. Written to Room with a client UUID and queued; they are their own lane of the outbox, so a server older
  than the Journal keeps them waiting without holding back positions or reviews. Images are cut on the phone from the
  page (`ui/clippings/`; PDF pages are drawn with `PdfRenderer`), card sized, in a bounded cache, two at a time. A PDF
  that is not on the phone shows "Load" instead of downloading a whole book for a thumbnail.
- **Visits:** opening a clipping never moves the saved place. A reader saves again only after the user turns a page
  themselves (taps, a drag, the slider, the contents) or starts read aloud. In the player a moment is a visit that
  stops at the end of its span; the next Play press after that, or after moving by hand (also from the headset, the
  notification and the lock screen), is "Continue from here". "Listen" on the book page goes back to the saved place.
  Both offer "Back to where I was".
- **Drafts:** a review or note is written to Room as it is typed; the editor closes once the text is stored, and
  "Cancel" asks first. Drafts survive a resync and go at sign-out.

**Not tested without a device:** swipe detection over the Readium and foliate views (what ends a visit), the quote
being scrolled to and marked for a moment, the crop frame under a real finger, long press against the pinch and swipe
gestures of a comic page, `PdfRenderer` on real PDFs, moments on a real player, the filter sheet on a real screen.

## Shelves and one filter (ADR 0036)

With `features.shelves` the Library is one list without tabs, and the Filter button one list too
(`ui/library/ShelfFilterSheet.kt`). Without it everything above about Folders, Series and the six formats still applies;
that code (`ui/folders`, `FilterSheetContent`, the folder dialogs) goes once no such server is left to support.

- **Shelves** are the normal folders of ADR 0014 (`data/library/ShelfLibrary.kt`; tables, outbox and sync unchanged, no
  Room migration). A folder inside another is shown by its path, and renaming it takes it to the top. Deleting a shelf
  deletes no other: the folders inside move to the top, and the one queued change moves them on the server before it
  deletes (`COLLECTION_DELETE` with `keep_inside`), so that a refused or failed move keeps the delete back.
- **Saved filters** are smart folders. Saving one needs the server; applying, renaming and deleting do not.
- **Without the server** shelves are answered from Room. The server's book lists carry no tags, so for the tags and saved
  filters that are filtered by the app keeps the server's answer to "which books are these" (`data/library/Membership.kt`,
  in `journal_cache`), refreshed when the Library starts, when the server comes back and on pull to refresh; a page of a
  book asked for later says its tags itself. A tag that was never asked about shows "Some books could not be checked".
- While a change of a shelf waits to be sent, a list filtered by shelves is the stored one.
- **"Download all"** is in the Library's ⋮ while the filter has exactly one shelf (`SelectionViewModel.downloadShelf`):
  the books shown, in the shelf's order, through the same `DownloadRequester` as a series. Off without the server.
- **"My order"** (`ShelfOrderList.kt`): the filter has one shelf and it is a reading list. Books move only while nothing
  else narrows the list.
- The few shelves and genres a closed group shows are counted on the phone (`LibraryViewStore.useCounts`).

## Books from the phone (ADR 0024)

- **Add:** the "+" of the Library, Downloads → ⋮ → "Add books from this phone" (several files at once), or "Open with" / Share → moreader from
  another app. The file is copied into `filesDir/phone/<n>/`; the copy shows progress, can be cancelled and counts
  against the storage limit. "Check new phone books against my server" is in Download settings.
- **Formats:** EPUB, PDF, MOBI/AZW3, FB2 (also zipped), CBZ, CBR, audiobook files (several picked together with one
  album, folder or name pattern make one book). Not CB7, CBT or folders of images.
- **Where:** in the Library among the server's books by title, with a phone badge, and under the "On this phone" filter
  (that list also has the server's downloaded books and is read from Room alone, so it works with the server away); on the
  "Books on this phone" page (remove, mark as finished, look up on the server). A tap opens the book's own page. Signing out keeps
  them unless you tick "Also remove them".
- **Server:** see the amendment of ADR 0024 for what is sent (only fingerprints) and how a match becomes a download.

Code: `data/phone/` (`PhoneBooks` import and catalogue, `Fingerprint`, `Metadata`, `ComicArchive`, `PhoneLinker`),
`ui/phone/`. **Not tested without a device:** the system file picker and what names and sizes real providers report,
"Open with" / Share from real apps, `PdfRenderer` covers, tags and durations of real M4B/M4A/FLAC/Ogg files, large RAR
files, and playback of imported audio.

## Reader 2 (ADR 0020)

| | EPUB | PDF | MOBI, AZW3, FB2 | Comics | Audiobooks |
| --- | --- | --- | --- | --- | --- |
| Highlights and notes | yes | new view | yes | no | no |
| Bookmarks | yes | yes | yes | yes (as before) | yes, with a note |
| Export as Markdown | yes | yes | yes | from the server | yes |
| Search in the book | yes | new view | yes | | |
| Read aloud | yes | new view | yes (foliate) | | |
| Dictionary and translation | yes | new view | yes | | |

PDF has two views (ADR 0039, 9). The **simple view** (Readium's `PdfNavigatorFragment`, PDFium) is the default: it turns pages and has bookmarks only. The **new view**
(`androidx.pdf`; the switch "New PDF view" in the reading settings, on Android 15, or 11 to 14 with SDK extension 13) scrolls and has all of the above; it parses the file in an isolated process and draws at most one bitmap of the screen's larger side squared per page near the one on screen, and 800 x 800 tiles of what is visible
when zoomed further. A file it failed with opens in the simple view.

**Only a phone can show these, in this order** (the tests cannot draw `PdfView`):

1. With "New PDF view" on, a PDF opens at the page it was left at; turning (taps on the sides, scrolling) saves the page; back and reopen.
2. Long press selects a word, the handles move, **our** panel comes up and no menu of Android's beside it; copy, look up, translate.
3. Highlight, close, reopen: it is on the same words; the web shows it there. A highlight made on the web shows in the app.
4. Search: results arrive while it searches; a tap goes to the hit and marks it.
5. Contents, slider, links inside the document and to the web, "back to where I was"; a tap on a highlight opens it.
6. Read aloud: sentences over page borders, the marked sentence, pages turning by themselves, screen off, rotation.
7. "New PDF view" off and on: the same page both ways.
8. A password-protected PDF and a broken one (the present messages); a PDF of 500 pages and one of 300 MB (time to the first page, memory in `adb shell dumpsys meminfo`).
9. Zoom far in and scroll fast; landscape; a tablet.
10. The release build (R8): all of 1 to 4 once more.
11. After `adb shell am crash app.moreader` with a PDF on screen, the next opening of that file uses the simple view and says so; "Try the new view again".

- **Marks** are in Room at once and sent through the outbox (`annotation_create/update/delete`); other devices' marks come
  with `/me/changes`. Selecting text opens a panel (not a modal sheet, so the handles keep working): five highlight
  colours, Note, Copy, Look up. Tapping a highlight edits or deletes it. "Export" downloads the server's `export.md` and
  offers the share sheet or "Save to…".
- **Read aloud** uses the phone's text-to-speech voices: Readium's TTS navigator for EPUB, sentence by sentence through
  `TextToSpeech` for the foliate formats. It goes on in the background with the media notification, shares the one media
  session with the audiobook player (starting one pauses the other) and stops when the book is left. For MOBI/FB2 it
  also stops if the screen is recreated (rotation), because the text comes from the page.
- **Languages** (Menu tab): download dictionaries (the server's SQLite files, kept in app storage, wiped on
  sign-out, looked up offline) and ML Kit translation models, and pick what to translate into. ML Kit needs Google Play
  services; without them the popup says translation is unavailable. A download goes on while the app's process lives;
  it does not resume after the process is killed.
- **Privacy:** translated text stays on the phone, but ML Kit itself reports usage metrics to Google (its terms), and
  models are fetched from Google, not through the app's HTTP client. A voice marked "sends the text to the voice maker's
  server" does that.

## Type, pictures and words (ADR 0039 slice 7)

- **Justified** hyphenates by the book's language. In an EPUB it needs the book's own styles off, like the line spacing
  (Readium's rule). **Only for this book** keeps all of the type (theme, size, font, spacing, margins, layout) with the book
  on this phone, for at most 200 books.
- **Own fonts** (TTF, OTF, WOFF2) are the account's: downloaded into `filesDir/fonts`, there offline, wiped at sign-out. An
  EPUB gets them from the container Readium serves (`FontContainer`), MOBI and FB2 from the asset loader under `/font/`.
  An EPUB is opened again when the set of fonts changes: Readium takes them when it opens.
- **Listen** (ADR 0040, level 2) plays the audiobook from the page: `VoiceFollower` (which sentence, what to save, no views),
  `VoiceStore` (sentences, `follow.json` beside a download), `VoiceFollow` in the reader (mark, turn, let go). Turn and jump
  for it only through Readium's navigator, never by scrolling the page from a script.
- **Volume keys** turn pages when switched on, except while the book is read aloud or something plays. The activity hands
  the keys no view took to the reader (`ReaderKeys`).
- **Pictures** open large with a tap. In MOBI and FB2 the page sends only the size and SHA-256 of the tapped picture; the
  app reads it from the book (`BookPictures`).
- **Just look** (the Read button's menu) keeps no place, no time and no status until "Keep this place". Not for audiobooks,
  and not on the page of a book that is only on the phone.
- **Words**: "Look up" keeps the word and its sentence through the outbox; the Journal's menu has the list.

Only a phone can show:

- Hyphenation: the web view hyphenates only with a dictionary for the book's language.
- An own font in an EPUB and in a MOBI or FB2, also offline, and a WOFF2.
- Volume keys on EPUB, PDF, MOBI and FB2, with the volume slider staying away; with music playing they are the volume.
- A tap on a picture: a plain one, an SVG cover, one inside a link (which follows the link), a small ornament (which turns
  the page), in a large MOBI and a zipped FB2; pinch, pan, double tap, back, and TalkBack reading the alt text.
- The system's file picker offering font files.

## Background downloads

The rules (details in the amendment of ADR 0015):

- **Wi-Fi only** means Wi-Fi, Ethernet or an unmetered network, **also through a VPN** (Tailscale). Jobs ask WorkManager
  only for a connected network; `data/net/NetworkPolicy` decides when the job runs and while it runs. Do not go back to
  `NetworkType.UNMETERED`: behind a VPN it may never be satisfied.
- A download that waits for Wi-Fi starts when it appears (network callback while the app runs, else within about 15
  minutes through `DownloadWaitWorker`, longer in Doze).
- What the user taps is expedited; the rest of a batch is not.
- **Requests for several items** ("Download all") keep the reading order and transfer at most 2 at a time. On Android
  14+, confirmed with the app on screen, the request is one **user-initiated data transfer job** (`TransferJobService`,
  persisted, no `dataSync` time limit); otherwise, and when Wi-Fi drops, WorkManager jobs, one per item. Both run
  `work/ItemTransfer`. The `runner` column of a download says which of them owns it.
- A foreground service (and so the progress notification) is started only when Android allows it; a download never
  depends on it. A job stopped by the system continues later from the partial file.
- Without the notification permission downloads work, but their progress is not visible outside the app. The Downloads
  tab has a "Background downloads" section for that and for battery optimisation. Some manufacturers also kill
  background apps: see dontkillmyapp.com.

## Build

You need JDK 21 and the Android SDK with platform **37.1** and build-tools **36.1.0** (`ANDROID_HOME` set,
or `sdk.dir` in `android/local.properties`, which is git-ignored). On the dev machine
`. ~/projects/.toolchains/android/env.sh` sets everything up, and the `just` recipes source it when it exists.

```sh
just android-build   # app/build/outputs/apk/debug/app-debug.apk
just android-test    # ktlint, Android lint, unit tests, Robolectric UI tests, API contract test
just android-fmt     # ktlint --format
```

or directly: `cd android && ./gradlew --no-daemon ktlintCheck lint test assembleDebug assembleRelease`.

APKs are split by ABI (`arm64-v8a`, `armeabi-v7a`; no x86 and no universal APK): debug is
`app/build/outputs/apk/debug/app-arm64-v8a-debug.apk` and `...-armeabi-v7a-debug.apk`, release
`app/build/outputs/apk/release/app-<abi>-release[-unsigned].apk`. Install the arm64 one on any phone from the last
eight years. Each split has its own `versionCode` (`10 * versionCode + 2` for arm64, `+ 1` for armv7); where `versionName` and
`versionCode` come from is under "Updating the app".

`gradle.properties` caps Gradle (1.5 GB) and the Kotlin daemon (1 GB) and uses two workers, because the dev
machine shares its memory with Rust builds. Use `--no-daemon`; raise the limits on a bigger machine.

Why compileSdk is 37.1 but targetSdk 36: current androidx (Compose 1.13, core 1.19, lifecycle 2.11) is
built against API 37.1, and Gradle refuses to merge it into an app compiled against 36. `targetSdk` is what
opts the app into new runtime behaviour, and it stays 36 until the changes of 37 have been tested on a device.

## Speed and memory

What keeps the app quick, and is easy to undo by accident (audit of 2026-12-29):

- **The main thread draws.** The view models run on it, and so does whatever a repository does for them unless it says
  otherwise: answers are read and parsed on OkHttp's thread (`MoreaderApi.execute`), lists are put together on
  `Dispatchers.Default` or `IO` (`flowOn`, `withContext`).
- **Nothing is written that is as it was.** Every write to a table runs all the observed queries over it again, so
  `upsertWorks`, the merges of a sync and `putCache` compare first.
- **The stored library is a list of ids.** `LibraryRepository.storedList` reads only the columns that filter and sort,
  once per list; the rows are read page by page.
- **State that changes often is read where it is shown.** The player's state changes twice a second: `SignedInRoot`
  reads only whether there is a book.
- **The network is used in bursts.** Positions (ADR 0032), one sync round for all who ask at the same time (`SyncRuns`),
  what needs no other answer asked for together.
- **The start does little.** The HTTP client (TLS, certificates) is made in the background; ML Kit starts with the first
  translation, the list of series is asked for when it is shown.
- **The server is far away.** A question and its answer take 200 ms over a tailnet (ADR 0035). What needs no other answer is
  asked for together; what the phone knows is shown before the server is asked; the page on screen has the line to itself
  before the pages around it and the thumbnails. `ComicOpeningTest` and `BookOpeningTest` count the round trips. Every socket
  sends at once (`PromptSockets`): without it a request right behind another one waits a round trip before it goes out.
- **An EPUB is read while it arrives.** `ArrivingBook` fetches the parts somebody waits for, then the rest. Its file has holes
  until it is whole: whatever reads it goes through `ArrivingFile.await`, whatever needs all of it through `awaitAll`.
  What everything else waits for is kept small: TCP begins with some 12 KB and doubles that with every round trip.
- **What is read at the moment is ready.** `ContinueAhead` fetches the next pages of the comics in the Continue row while the
  Library is on screen, within narrow limits (ADR 0035). Whatever it asks for must be exactly what the reader will ask for
  (`firstImages`), and it must never save, send or mark anything.
- **A book is opened once.** `ReaderBook` is a value: a screen that describes the same book again (a setting changed, a
  question came up) must not have it parsed and laid out from the start.
- **A page turns in about 200 ms.** In an EPUB `QuickTurns` puts its slide around two functions of Readium's page script. Readium
  does not know of that slide, so each of its functions that jumps must end it (`QuickTurns.JUMPS`). After an update of Readium look
  at `QuickTurnsTest`.
- **A script in a page does for the whole chapter only what it can keep.** A chapter can be a whole book in one file, and the page
  answers no finger while a script runs. `VoiceLook` put the chapter's text together for every sentence, and longer for each letter
  that was there already: 2 s for 200,000 letters. Now it is made once per chapter and kept with the page's `body`, as the number of
  its words is; the page does not change while it is shown.
- **Listen is asked about when it is used.** Every EPUB asks for its map (`InStepStore`): once for the question and for "Listen", after the
  first page (`afterThePage`), with the `ETag` of the one that is kept (some hundred KB with an anchor for each sentence), and of the book
  this phone knows the item to be in. The sentences are read when somebody listens (`VoiceStore`). A paused player is not looked at.
- **What a sync says every time is dealt with once.** The revision of the hidden pages comes with each; `refreshHiddenPages` keeps the
  one it was done for, and reads no manifest for it again.
- **Baseline profile.** `app/src/main/baseline-prof.txt` names the code Android should compile ahead of time: all of the app
  and the libraries that bring no profile of their own. After an update Android starts over with interpreted code. A
  side-loaded app hands over its profile the first time it runs (`androidx.profileinstaller`), and Android compiles it
  when the phone is next idle and charging; without one it compiles only what was used until then. The rules are written
  by hand; a profile recorded on a device with Macrobenchmark would be smaller and better.

## Measuring on a phone

The test app is what is released, under another name, beside the real one:

```sh
cd android && ./gradlew --no-daemon :app:assemblePerf   # app/build/outputs/apk/perf/app-arm64-v8a-perf.apk
adb -s <phone> install -r app-arm64-v8a-perf.apk
```

`app.moreader.perf`, "moreader test", is signed with the debug key of the machine, offers no updates, takes no links or
files from other apps, and has its own data: sign in as a user for tests, because opening and turning pages moves places.
No workflow builds it. It writes timing marks to the log (`adb logcat -s moreader.marks`): every request with its queue,
connection, wait and transfer, the steps of opening a book, page turns, tabs, and when each is drawn. Requests are told by
path and ids; no titles, addresses, names or tokens. The marks are in `:marks`; in the other build types they are inline functions with
empty bodies (`src/unmarked`), so they cost nothing there.

`tools/perf.py` drives it and prints medians and worst cases (`--help`):

```sh
tools/perf.py --serial <phone> --items                       # ids of the books whose page was opened in the test app
tools/perf.py --serial <phone> --comic 12 --epub 34 --pdf 56 --compile speed-profile --out /tmp/after
```

Some tests run only when they are named (`--only`), because they need something prepared:

| | |
| --- | --- |
| `asks` | everything that is asked for until 6 s after the first page, with KB: what an opening costs the network |
| `listen` | the first `--epub`, which needs an audiobook and sentences ("Follow the voice…"): how soon it speaks, what each sentence costs the page, and the processor's time for the app and for the web page, playing and paused. Turn the sound down |
| `comic-next` | `--comic A --next B`, with A left three pages before its end, on an unmetered network |
| `comic-ahead` | see below |
| `memory` | each book: memory when it is open, after `--swipes` swipes (taps in an EPUB) and 15 s after Home, and the frames of the moving |

A PDF is measured in the view that is chosen in the test app's reading settings: run `pdf`, `turns` and `memory` once with "New PDF view" off and once
on.

It acts on the test app only and changes no setting (`memory` presses Home). The phone must be awake and unlocked. Nothing else should keep the
server's machine busy: builds beside a session show up as slow answers. Books that are not on the phone vary most from run
to run (the line does): give them 5 runs or more; page turns, tabs and scrolling are steady after 2.

Medians on a phone whose server is 185 ms away (Android 17, over a tailnet, 2026-12-29; `--compile verify`), to compare with: a
comic read before opens in 0.19 s with its pages on the phone and in 1.3 s without, an EPUB from the server in 1.4 to 2.0 s
(0.45 s from the phone), a tab is there in 0.12 s, a comic's page in 0.22 s after the tap. Readium reports the place in an EPUB
100 ms after its page has stopped, and `turn epub` counts to that. `comic-ahead` opens a comic of the Continue row after the
app has made it ready, on a network that allows it.

## Standing firm

What keeps the app running and the user's data whole when something goes wrong, and is easy to undo by accident (audit of
2026-12-29):

- **A change is on the phone and queued, or neither.** Whatever writes Room and the outbox does it in
  `SyncWriter.together`, which also reads the row it changes. The app can be killed between any two lines.
- **A server's answer is old by the time it is stored.** Whether something of ours waits is asked in the transaction that
  stores the answer, not before the request. A position that waits is never replaced, and a later one of this phone never
  gives way to an earlier one (`ProgressStore`, `OutboxHandlers.putProgress`).
- **Words stay on the page when it is laid out anew** (2027-01-02). Readium keeps the distance from the beginning of the chapter in
  pixels, so a larger type or a font that came late moved the place by many pages, and that was saved. `KeepPlace` puts a script in each
  chapter that goes back to the letter the page began with. After an update of Readium look at `KeepPlaceTest` and try a long chapter on a
  phone: text size up three steps and down again must end on the same page.
- **The process that draws web views can go at any time.** Android takes it back when memory is short. A web view whose
  client does not answer `onRenderProcessGone` then takes the app with it; Readium's do not, so the reader wraps them
  (`feature/reader/web/WebViews.kt`) and builds the page again where it was. A new `WebView` needs an answer too.
- **`appScope` survives an exception**, writes it to the crash reports and goes on. The collectors that live as long as the
  app use `collectAll`: one value that fails must not be the last they see. This is a net, not a way to handle errors.
- **`BadResponseException` is not an `IOException`.** A server of another version answers JSON the app cannot read; whoever
  catches the one almost always wants the other.
- **`androidx.pdf` parses in an isolated process** that also creates `MoreaderApplication`: whatever `onCreate` and the other callbacks
  of the application do must come after `if (isolated()) return`.
- **Settings files** come from `preferencesFile` (a damaged one starts over, it does not stop the app) and, but for the
  token, through `ForgivingPreferences`.
- **Signing out** takes the token first and the session last, and is finished at the next start if it was cut short. A
  token that got lost is not a sign-out and costs nobody their data (`TokenStore.cleared`). What was asked for a login is
  stored only while `SessionManager.isCurrent`.
- **Lists are keyed by id**, and two rows with one id end the app: what comes in pages goes through `distinctBy`.
- **A file with holes has the length of a whole one.** An `ArrivingBook` is written to the disk (`force`) before it gets the name
  of a book, or a phone that goes dead leaves zeros that look like one. What the zip's directory says is believed only when all of
  it fits together (`ZipIndex`); else all bytes are waited for, never the move of the file: whoever holds it waits for himself.
- **What nobody asked for must not be heard of.** `ContinueAhead` catches everything: a full phone answers a write with an
  exception of Room's, not with an `IOException`.
- **A visit keeps no place, anywhere** (audit of 2027-01-02, with the points below). The voice is followed also while its reader is under
  another screen, so `VoiceFollower` looks whether the player visits a moment (`visitReturnS`) before it saves the place in the text.
  The clipping a book was opened at is gone to once (`spotMark`): a reader that is drawn again would store it as the place.
- **What was chosen in a reader outlives the process.** The route still says "just look" or names the clipping when Android makes the
  screen anew. "Keep this place" and the end of a visit are in the `SavedStateHandle`.
- **A service started by a headset shows a notification at once** (`PlaybackService.onStartCommand`). Android ends the app without one
  within seconds, and Media3 has one only when there is something to play. Look at this after an update of Media3.
- **A concurrent collection is copied with `asItIsNow`**, not `toList`, which throws when the last element leaves between its two
  questions. In a sign-out that left what came after it undone.
- **Android gives back at most 2 MB in one row** and throws for more. What the server sends is measured before it goes into `journal_cache`
  (`SeriesCache`, `InStepStore`).
- **Every page of a book is cleaned, whatever it says it is.** MOBI and AZW3 write their chapters past the events that an EPUB goes through
  (`cleanBook` in `assets/reader/sanitize.js`), a page of an EPUB can have a type nobody knows, and a web view takes all that ends in
  `+xml` for a page. The rules are the website's: `SanitizerParityTest` and `sanitizeAndroid.test.ts` on the web hold them together.
- **A resync replaces what is here only when all of the new is here** (`SyncRepository`), or a server that goes away in the middle leaves the
  books without their places. A player that only stands there does not store its place again: that would give it today's date.
- **What another app or a book says of a file is a hint.** A provider can throw anything, a picture in a zip can be a thousand times what it
  says, an answer can have no end: each is read up to a limit.
- **What is selected is what is listed.** While a change of a shelf waits, the list is the phone's own; "Select all" and a series
  card then ask the phone too (`SelectionSearch.shelf`). Otherwise "Hide" could reach a book that was not on screen.

## Release build and signing

`assembleRelease` runs R8 (minify + shrink resources) with `app/proguard-rules.pro` (kotlinx.serialization, Room,
WorkManager workers, Media3 service, Readium and its PDF JNI, WebView bridges, Coil). R8 cannot be shown to be safe
without running the app: the keep rules are deliberately broad for Readium and Coil, and the release APK has been built
and linted here, not run on a phone. `lintRelease` runs as part of `lint`.

The signing key never lives in the repo. `app/build.gradle.kts` reads it from environment variables or Gradle
properties (`~/.gradle/gradle.properties` is the usual place on a dev machine):

| Name | |
| --- | --- |
| `MOREADER_KEYSTORE` | path of the keystore file |
| `MOREADER_KEYSTORE_PASSWORD` | its password |
| `MOREADER_KEY_ALIAS` | the key's alias (`MOREADER_KEYSTORE_ALIAS` also works) |
| `MOREADER_KEY_PASSWORD` | the key's password (defaults to the keystore password) |

Without `MOREADER_KEYSTORE` the release APK is built **unsigned** (`app-<abi>-release-unsigned.apk`), which a phone
will not install; the build does not fail.

Create a keystore once, keep it (and its passwords) somewhere safe outside the repo: losing it means users must uninstall
before they can update.

```sh
keytool -genkeypair -v -keystore ~/moreader-release.jks -alias moreader \
  -keyalg RSA -keysize 4096 -validity 10000
export MOREADER_KEYSTORE=~/moreader-release.jks MOREADER_KEYSTORE_PASSWORD=... MOREADER_KEY_ALIAS=moreader
cd android && ./gradlew --no-daemon assembleRelease
```

CI (`.github/workflows/android.yml`) builds the debug and the unsigned release APKs whenever `android/` or
`openapi.json` changed
(`moreader-release-apk-unsigned`). On pushes to `main` a separate job, `android-sign`, signs them with `apksigner` and
uploads `moreader-release-apk-signed`; pull requests are never signed (ADR 0018). A `v*` tag also signs them and
attaches them to its GitHub release as `moreader-<version>-<abi>.apk` (job `release-apk`). It needs the secrets
`MOREADER_KEYSTORE_BASE64` (`base64 -w0 ~/moreader-release.jks`), `MOREADER_KEYSTORE_PASSWORD`, `MOREADER_KEY_ALIAS` and
`MOREADER_KEY_PASSWORD` (defaults to the keystore password). Put them in the `android-signing` environment (Settings →
Environments) with its deployment branches limited to `main` and tags `v*`, not in the repository secrets: then a changed workflow on
another branch cannot read them. `*.jks`, `*.keystore` and `keystore.properties` are git-ignored.

## Updating the app

The app is side-loaded, so it updates itself from the GitHub releases (`app.moreader.update`).

- **When it looks:** on app start, at most once a day, and when you choose "Check for updates" on the Menu tab.
  Never in the background. The request is an anonymous `GET
  https://api.github.com/repos/turdutra/moreader/releases/latest` with `User-Agent: moreader-android/<version>`
  (ADR 0018). Offline, the automatic check says nothing.
- **What you see:** "moreader X is available" with the release notes, **Update** or **Later**. "Later" hides that
  version until there is a newer one (the menu entry still shows it).
- **What it checks before installing:** the APK for the phone's ABI is downloaded into the app's cache (an
  interrupted download continues) and must match the `digest` GitHub lists for the asset; without a digest nothing is
  downloaded. It must also be moreader, signed with the same certificate as the installed app, with a higher
  `versionCode`.
- **Installing:** the first time, Android asks you to allow moreader to install apps ("Install unknown apps"); then
  it asks you to confirm. moreader closes while it is replaced; open it again. Nothing is lost.
- **Debug builds** are signed with another key: they are offered releases but refuse to install them.
- **From 0.1.5 or older:** those have no updater, install the next release by hand once.

**Versions.** `versionName` is the release tag (CI passes `-PmoreaderVersion=0.1.5` on `v*` tags; a leading `v` is
fine), otherwise the version in `server/Cargo.toml`. `versionCode` is `major*1000000 + minor*10000 + patch*100`
(times 10 plus the ABI digit for each APK: 0.1.5 on arm64 is 105002). Tags are `vX.Y.Z`, or `vX.Y.Z-rc.N` for a test
build (minor, patch and N below 100; anything else fails the build). A release candidate is numbered just below its
release (0.1.5-rc.1 is 104012 on arm64), is published as a GitHub pre-release, is offered to nobody, and is itself
offered 0.1.5 and later.

## Crash reports

When the app stops unexpectedly it keeps a report on the phone (`app.moreader.crash`, `filesDir/crashes`, the newest 20).
Nothing is sent by itself: **Menu > Crash reports**, which is there only when there are any, shows the newest one and
shares all of them as a text file, or deletes them. Signing out deletes them too.

- **Exceptions** are written while the app dies: version, phone, screen (as `book/{id}`, never which book), memory, stack.
  Those of background work do not end the app and are kept as `background-error`, once for each place in a run.
- **Native crashes, "app not responding" and being killed while in use** (out of memory, for one) are read from Android at
  the next start (Android 11+; the stack of a native crash from Android 12). The memory dumps and log lines Android
  keeps with a native crash are left out: they can hold a token or a book's text.
- An exception's message can name the server or a file: read a report before posting it in public.

Release builds have shortened names. Each GitHub release has `moreader-<version>-mapping.txt.gz` from the first one after
0.2.1; unpack it and run `$ANDROID_HOME/cmdline-tools/latest/bin/retrace mapping.txt report.txt`.

## Install the debug APK on a phone

1. Get `app-arm64-v8a-debug.apk`: build it (above), or open the latest run of the `ci` workflow on GitHub, scroll to
   **Artifacts** and download `moreader-debug-apk`.
2. With a USB cable (developer options and USB debugging on): `adb install -r app-arm64-v8a-debug.apk`.
   Or copy the file to the phone, open it, and allow "install unknown apps" for your file manager.
3. Debug APKs are signed with a debug key that differs per machine (and per CI runner). Android refuses to
   update an app signed with another key: uninstall moreader first when you switch between a local build and a
   CI build. Nothing is lost: the library is on the server and the session is one login away.

## Connect over Tailscale

ADR 0005: the phone reaches the server over Tailscale, nothing is opened to the internet.

1. Install Tailscale on the phone and sign in to the same tailnet as the server.
2. **Preferred: HTTPS.** On the machine that runs moreader (or a Tailscale sidecar next to the container):

   ```sh
   tailscale serve --bg 8080
   ```

   Tailscale gets a certificate and serves `https://<machine>.<tailnet>.ts.net` (port 443) to your tailnet.
   Type that address into the app. No cleartext exception is needed, and nothing else changes.
3. **Alternative: plain http** to the MagicDNS name or the tailnet IP, e.g. `http://truenas.tailnet.ts.net:8080`
   or `http://100.101.102.103:8080`. The app explains the risk and asks you to confirm that exact host and
   port before it sends a single request (see below). Tailscale encrypts the traffic between your devices
   anyway, so on a tailnet this is acceptable; on Wi-Fi without Tailscale it is not.

The address needs no `/api`; a path prefix (a reverse proxy under `/moreader`) is kept. Without a scheme the
app assumes `https://`: type `http://` explicitly for plain http.

## Cleartext and Tailscale: the decision

Android's `networkSecurityConfig` is static XML. It can allow cleartext for named domains, but it cannot
name "the host the user typed into the app" (that exists only at runtime) and it cannot express a CIDR range
such as the tailnet's `100.64.0.0/10`: it takes domain names, and an IP only as a literal single address.
OkHttp also asks the platform before it connects over `http://`, so a platform-level "no" would make a
confirmed host impossible.

The options were:

1. Cleartext off in the platform config, `https` only. Safest, but then `tailscale serve` is mandatory, and the
   user's own ADR 0005 names plain `http://truenas...:8080` as a supported setup.
2. Cleartext allowed in the platform config only for `*.ts.net`, `localhost` and the emulator host. Covers
   MagicDNS names but not tailnet IPs, LAN names or a custom domain.
3. **Chosen:** the platform allows cleartext (`res/xml/network_security_config.xml`, with the reason written
   in it) and the app enforces the rule itself, for every request, in one place:
   - `CleartextPolicy` holds the "host:port" pairs the user confirmed in the dialog. It starts empty and is
     filled from Room before the first request (fail closed).
   - `CleartextGuardInterceptor` on the app's single `OkHttpClient` rejects any `http://` request whose host
     and port are not in the policy, before a connection is opened. Confirming `host:8080` does not allow
     `host:9090` or `other:8080`.
   - Redirects are not followed (the server never redirects), so a response cannot move a request to
     another scheme or host behind the guard.
   - That one client is the only way to the network: the API, covers (Coil), and later downloads, Media3 and
     Readium use it. `StrayNetworkingTest` fails if main code builds another client or opens a
     `HttpURLConnection`, so nobody adds a bypass by accident.
   - The bearer token is attached only to requests for the signed-in server's scheme, host and port.

Residual risk, and why it is acceptable: an `http://` request from code that does not use the app's client
(a future SDK doing its own networking) would not hit the guard. There is no such code today and the test
above guards the app's own. If you only ever use `tailscale serve`, set `cleartextTrafficPermitted="false"`
in the XML (a one-word change) and the platform enforces https-only on top of the guard.

## API client

The client is **hand-written** (`data/api`), not generated. `openapi.json` is OpenAPI 3.1: nullable fields are
`type: ["string","null"]`, optional objects are `oneOf: [{$ref}, {type: "null"}]`, and enums are `$ref`s. I did
not try the `openapi-generator` Kotlin generator: its 3.1 support is partial and these exact constructs are
where it is known to produce wrapper classes and wrong nullability, it adds a large Gradle plugin to a
memory-starved build, and the app needs about eight operations. (If that turns out to be wrong, the swap is
confined to `data/api`.)

To make a hand-written client safe, `ApiContractTest` (a plain JVM test, part of `just android-test` and the
CI job, rerun by Gradle whenever `openapi.json` changes) reads `../openapi.json` and fails when:

- an operation in `Endpoints` is missing, has another `operationId`, or sends an undeclared query parameter;
- a wire type in `Dto.kt` has a field the schema does not have, a non-defaulted field the schema does not
  require, or a non-null field the schema allows to be null;
- a request type lacks a field the server requires;
- an enum value the app knows was removed from the server (new values are fine: they decode to `Unknown`).

Workflow when the API changes: `just openapi` (server and web), then `just android-test`, fix `data/api`.

## Code map

```
app/src/main/kotlin/app/moreader/
  AppContainer.kt        hand-wired dependencies, one OkHttpClient, one Room database
  data/api/              Dto.kt, Endpoints.kt (+ schema registry), MoreaderApi.kt
  data/net/              ServerUrl (validation), CleartextPolicy + interceptors, HttpClientFactory
  data/auth/             TokenStore (DataStore), SecretCipher (AES-GCM key in the Android Keystore)
  data/journal/          the Journal: timeline rules, clippings (Room + outbox), what is fetched and cached, crop math
  data/db/               Room (version 15): servers, sessions, works, work_details, items, continue_entries, outbox, and the
                         mirrors progress, reads, reviews, collections, collection_works, hidden_works, annotations,
                         sync_state, downloads, hidden_libraries, libraries
  data/repo/             SessionManager, LibraryRepository, WorksPagingSource (network, cache fallback), SeriesRepository,
                         BookRepository + BookCache (books opened once; downloaded ones come first)
  data/outbox/           Outbox (Room, lanes, retry with backoff, replace-by-key, temp-id remapping), GivenUp + OutboxRunner (sender)
  data/lang/             dictionaries (download, LocalDictionary), Translator, the popup's state machine
  translate/             ML Kit behind Translator
  data/export/           the Markdown export of highlights and bookmarks
  data/sync/             the offline-first layer (ADR 0015): outbox payloads and handlers, ProgressStore, ShelfRepository
                         (reads, reviews), HiddenRepository, LibraryVisibilityRepository, FolderRepository, BookmarkRepository, SyncRepository (pull)
  data/download/         DownloadManager (plan, queue and its order, run, verify, access, removal), FileFetcher
                         (resumable), manifest, settings, OpenBooks, FinishedDownloads
  work/                  WorkManager: DownloadWorker + DownloadWaitWorker, foreground-service rules, SyncWorker;
                         JobScheduler: TransferJobService (user-initiated) + BatchTransfer, ItemTransfer shared
  update/                in-app updates from GitHub releases: check, download, verify, PackageInstaller, dialog
  crash/                 crash reports kept on the phone: exceptions, and what Android noted about earlier runs
  audio/                 timeline, sleep timer, listening and progress logic, PlaybackManager + PlaybackService (Media3),
                         ReadAloudController + SessionRouter (whose turn the media session is)
  comic/                 PageSource over the API or over a downloaded comic's files, what is known of a comic before the
                         server answers (KnownComics), per-series reader settings
  ahead/                 makes the books of the Continue row ready while the Library is on screen (ADR 0035)
  AccountServices.kt     everything of one login that works offline (built by AppContainer.account())
  data/model/            what the UI shows (separate from wire and database types)
  ui/                    AppRoot (loading / onboarding / signed in, tabs, mini player, phone and tablet), onboarding,
                         library, detail, series, player, reader (ebook download screen + ViewModel), comic route,
                         common components, theme (Color.kt holds every colour)
marks/                   timing marks of the test app; nothing in every other build ("Measuring on a phone")
tools/perf.py            drives the test app on a phone over adb and prints the times
feature/comic/           the comic and manga reader (its own README)
feature/reader/          the ebook reader: Readium for EPUB/PDF, foliate-js WebView for MOBI/AZW3/FB2
                         (its own README; the security model is in docs/adr/0013-android-readers.md)
```
`data/repo/BookRepository` finds the item's file, downloads it and reads and writes the position;
`ui/reader/ReaderViewModel` saves positions (debounced) and handles the server's `409 stale_progress`.

- **Token storage:** the session token is encrypted with AES-256-GCM using a non-exportable key in the Android
  Keystore, bound to its server id as associated data, and kept in a DataStore file. Never in plaintext, and
  excluded from backups (`allowBackup=false` and data extraction rules). If the Keystore cannot give the key, also after
  two more tries, the app is signed out, but nothing is wiped: the next start tries again, and the same user who signs in
  finds everything, unsent changes included. Another user finds nothing of it (`SessionManager.clearOthers`).
- **Offline cache:** every page of works and every detail that arrives is written to Room. The stored page shows
  first and the server's replaces it; when the server is unreachable (`data/net/ServerAnswers.kt`, the one definition;
  `Reachability` remembers it and probes) the stored page stays (same title order, same words-must-all-match
  search, same format filter). With an empty cache the error is shown instead of an empty library. Items that
  were deleted on the server stay in the cache until you sign out (no sync yet, phase 7).
- **Sign out** first stops the player and sends the last position and listening time, and whatever the outbox
  holds (while the token still works, at most 8 s), then revokes the token on the server (`POST /auth/logout`), then
  wipes the token, the session, the cached library, the outbox, the image caches, **every downloaded book**
  (`cacheDir/books` of every server: the next user of the device must not be served them, not even offline), **every
  download** (`filesDir/downloads`, of every server and user), the offline mirrors and the comic reader settings. If the server is unreachable it still wipes the device and tells you to remove the
  device in the web UI. A 401 anywhere does the same wipe and returns to the login screen, but only when it
  answers a request sent with the *current* login's token: every login has a `generation`, requests carry the one
  they were sent with, and a late 401 of an older token (sign out, sign in again, the old answer arrives) is ignored.
- **Outbox** (`data/outbox`, table `outbox`, database version 3): a request that must reach the server eventually is
  stored in Room (`kind`, `payload_json`, `created_at`, `attempts`, `next_attempt_at`, and the login it belongs to),
  so it survives the process dying and an offline phone. `OutboxRunner` sends what is due in the background, retries a
  failure with a doubling backoff (15 s up to 15 min), and tries again at once when a network becomes available.
  A row the server fails on holds back only its own lane (`OutboxGroup`, `Lanes`); while the server is away the whole queue
  pauses. Rows go out only with the token of the login that queued them, at most 10,000 per kind, and are deleted when the
  login ends. A row the server fails on for 30 days is given up, and `GivenUpNotice` says so (ADR 0015, amendment 4).
- **Theme:** Material 3 with a custom light and dark scheme, dynamic colour off. All colours are in
  `ui/theme/Color.kt`; swap them when `docs/brand/BRAND.md` lands.
- **Icon:** `tools/make_icons.py` builds the adaptive icon layers from `docs/brand/logo-transparent.png`
  (logo scaled into the 66 dp safe zone, Ivory background colour, plus a monochrome layer for themed icons).

## Audio player

`audio/` holds the pure logic (plain Kotlin, unit tested) and the Media3 glue:

| File | What |
| --- | --- |
| `Timeline.kt` | the continuous timeline of a multi-file book (global position = start of the track + offset), chapters, resume rule; the same rules as `web/src/lib/player/timeline.ts` |
| `SleepTimer.kt` | 15/30/45/60 minutes or end of chapter, with a 15-second fade-out (at 2x the chapter fade is in wall-clock time) |
| `PlaybackRules.kt` | going back after a pause, what counts as a jump, skip silence near a chapter's end, the shake (ADR 0039, slice 1) |
| `CarLibrary.kt`, `CarIds.kt`, `CarCovers.kt` | what Android Auto lists, read from Room; the media ids; the covers' content provider |
| `ListeningTracker.kt`, `ListeningOutbox.kt` | wall-clock listening time cut into chunks of 60 s with a UUID `client_id`; each chunk is stored in the app-wide outbox at once (with its book), so closing the player or opening another book loses nothing; a failed upload stays and is re-sent unchanged, so the server counts it once; a 4xx other than 408/429 is dropped |
| `ProgressSaver.kt`, `ProgressBodies.kt` | the position at most every 15 s while playing, at once on pause/stop/close, the latest one only; `ProgressStore.keep` stores each of them and sends one a minute (ADR 0032); a `409` is not an error: the server's row is reported (the player offers "Jump there") and the position is not sent again |
| `AudiobookLoader.kt` | item + files + chapters + saved position, track order (track number, then natural file order), a chapter per file when the book has none |
| `PlaybackManager.kt`, `PlaybackService.kt`, `ControllerPolicy.kt` | the ExoPlayer and the MediaLibrarySession around it; who may connect to the session |

**Authenticated streaming.** ExoPlayer reads `/api/v1/files/{id}/content` through `OkHttpDataSource` built from the
app's one `OkHttpClient`, derived with `forStreaming()` (`data/net/Http.kt`: `newBuilder()` keeps the cleartext guard,
the bearer-token interceptor, the connection pool and the no-redirect rule, and only switches off the 90 s call
timeout, which would cut a long stream). The notification artwork is loaded the same way
(`DataSourceBitmapLoader` over that data source). `StreamingAuthTest` drives the data source against a scripted server
and checks the token, the `Range` header of a seek, the guard and that the token never goes to another origin.

**One timeline.** The files of a book are concatenated into a single media item (`ConcatenatingMediaSource2`, with
the durations the server knows), so the position, duration, seeking and the system seek bar are over the whole book.
A file without a known length is given an estimate from its size (only seeking is affected). "Next" and "previous" of
a headset, the car and the notification skip the chosen seconds (10/15/30 s back, 15/30/45/60 s forward, kept in
DataStore), or change chapter when the listener turned that on (`BookPlayer`, a `ForwardingPlayer`); the notification's
buttons carry the icon of the seconds, or a plain one where Media3 has none (45, 60).

**Per book, on the device** (Room 16, `data/db/PlayerData.kt`): speed, skip silence and louder (`LoudnessEnhancer`, in a
`try`: some devices refuse it). A new book starts with the last speed chosen, with silences and volume as they are.
"Where I was" keeps the newest 100 jumps and pauses of a book; it goes at sign-out.

**After a pause** playing goes back by its length (under 10 s nothing, under 1 min 3 s, under 5 min 10 s, under 30 min
20 s, else 30 s), never before the chapter, and not when the place changed meanwhile. Until playing passes the place of
the pause again nothing is saved, so no other device takes the step back for a wish. The pause is remembered in the
marks, so it also works after the process died. After more than 5 minutes the server is asked again where the book is.

**Sleep timer.** When it fires the place goes back by the fade. From the fade until 30 s after, a shake or "play" starts
the same timer again (a chapter timer then waits for the next chapter). The accelerometer is registered only in that
window, with a wake lock for the part after the pause. Skip silence is off for the last 30 s before the chapter's end.

**Jumps** (to a chapter, a bookmark, along a bar, or more than a minute) offer "Back to ..." for a minute of listening.

**With the app closed**, "play" on a headset or in the car resumes the last book at its place and speed
(`onPlaybackResumption`, `ResumeButtonReceiver`). Opened from outside the app, where no question can be seen, another
device's later place is taken when nothing of this phone waits to be sent; "Back to" and "Where I was" keep the old one.

**Who may control the session.** `PlaybackService` is exported (the system must reach it), so `LibraryGate.onConnect`
accepts only the app itself, controllers the platform vouches for (`ControllerInfo.isTrusted`: system UI, the media
notification, apps with media control or notification access) and the packages in `ControllerPolicy.SYSTEM_PACKAGES`
(system UI, Bluetooth, Android Auto); any other installed app is rejected. A package name counts only when Android
vouches for it (`isPackageNameVerified`): Media3 also lets in an app it cannot see, under any name. Only the app and Android Auto
(`ControllerPolicy.mayChangeMedia`) may browse the library and choose a book; the others get the player's commands
without `SET_MEDIA_ITEM` and `CHANGE_MEDIA_ITEMS`. What is chosen is only a name: `PlaybackManager` opens the book, and
nothing from outside is ever put into the player (it would be fetched with the app's HTTP client). Not testable without
a device: that Bluetooth and headset buttons really arrive as one of those packages on every Android version; if a
device's button presses stop working, look at the controller's package in `onConnect` and add it to the list.

**Audio focus and noisy events** are ExoPlayer's: `setAudioAttributes(speech, handleAudioFocus = true)` and
`setHandleAudioBecomingNoisy(true)`. The player belongs to `PlaybackManager`, which outlives the service; the service
wraps it in a `MediaSession` and a foreground notification (`mediaPlayback`). Android 13+ asks for the notification
permission when the first book starts; playback works without it.

**Android Auto** (`res/xml/automotive_app_desc.xml`): reading now, recently added, series and what is on the phone,
search, and the chapters of a book that has several files or, when downloaded, several chapters (such a book opens as a
list with "Continue" first). All of it is read from Room, without the books the user hid or unticked libraries; without
the server only what is on the phone is listed. Signed out, the tree is one line asking to sign in. Covers are
`content://<app>.covers/...` addresses of a provider that is **not exported**: Android Auto is granted each one it is
handed, and a cover that is not on the phone is fetched by the app, so the token never leaves it. A side-loaded app
shows in Android Auto only with "Unknown sources" enabled in Android Auto's developer settings.

## Comics and series

- `comic/ApiPageSource.kt` is the `PageSource` of the reader: the page list from `GET /items/{id}/pages`, and the page
  model is the URL string `/items/{id}/pages/{index}[?width=]` (0-based, `width` only when asked and at most 4096), so
  equal arguments give equal models.
- The reader's images go through `AppContainer.pageImageLoader`: a Coil `ImageLoader` over the same `OkHttpClient`
  with its own 256 MB disk cache (so reading does not push covers out), cleared on sign-out.
- **Memory.** A page is decoded to at most 32 MB (8 megapixels, `PageDecode`): its request carries a size box derived
  from the width asked, the shape the server measured and that budget, with `Precision.INEXACT` and `Scale.FIT`, so a
  page narrower than asked is never enlarged. The two Coil loaders have explicit memory caches (`ImageMemory`): pages
  15% and covers 10% of the heap class, 25% together. The pages' one is emptied when the reader is left.
- **Tall pages** (three times as high as wide, or more, and over 32 MB) keep their sharpness: `TallDecoder` decodes
  them at the width shown, never wider than they are, into immutable strips of at most 8 MB (`StripImage`), of which only
  those drawn reach the GPU. The limit counts for the whole page (`tallLimitBytes`):
  half the memory class in bytes, at most 192 MB, 32 MB on a low-RAM device; above it the page is scaled down to it.
  An 800x30000 page is 92 MiB at its own width (before: 473x17700, 32 MiB).
  A region of a JPEG or WebP reads all rows above it again (Mihon's warning), so strips are decoded in blocks of at most
  32 MiB, one region each, cut into strips and freed (`blocks`): 3 regions for those 12 strips, about 2 decodes of work.
  While it is decoded the page takes its own size plus one region, 124 MiB here; a scaled one also one strip being
  copied, and its blocks have fewer strips, so that the region stays within 32 MiB. It cannot end the app by itself: the
  bitmaps are outside the Java heap, no single one is too large to draw, a failed allocation falls back to the usual
  32 MiB decode, and only the pages composed (on screen and their neighbours) are held, as the memory cache keeps none
  that large. Preloading only brings such a page to the disk.
- **What of a page is shown** (ADR 0039 slice 8, paged modes): borders of one even colour are found on a 256 px copy
  off the main thread (`findContent`, kept for as long as the app runs) and not shown; a wide page is two screens in
  reading order (`buildSpreads(split = …)`). Bookmarks, clippings and the place stay those of the whole page
  (`toShown`/`toWhole`). Brightness, warmth and grey are a colour matrix on drawing. The web reader has the same rules
  (`pageView.ts`); `fixtures/comic-view.json` checks both.
- **The next volume** is got ready three pages before the end (`ahead/NextVolumeAhead`): its book, page list and first
  three pages on the disk, once, and only on an unmetered network without data or battery saver.
- `ComicSettingsStore` keeps the reader settings per series (`series-<id>`, or `work-<id>` without one) in DataStore;
  the first time, it starts from the default made with "Use for all comics" (else the reader's own), and the direction
  comes from the work's (or its series') `reading_direction`.
- Progress is `{type:"comic", page, pages}` with `percent = page/pages` through `rememberPageReporter` (2 s debounce)
  and a `ProgressSaver` on the app scope, so the last page is saved even when the reader closes at once. A `409`
  leaves the server's newer position alone. The start page is the saved one (the first one for a finished comic).
- "Next" at the end of a volume is the next work of the series, in server order, that has an item on disk
  (`SeriesOrder.nextAfter`). Series and series detail are kept from the last answer (JSON in `journal_cache`).
- Database version 2 adds `volumeNumber`/`chapterNumber` to works and `readingDirection`, `ageRating`, `genres`, `tags` to
  the cached details (`MIGRATION_1_2`, tested against the exported schemas). Version 3 adds the `outbox` table
  (`MIGRATION_2_3`, tested the same way).

## Tests

All run on the JVM (no emulator): unit tests with MockWebServer for the API client, repository and session
manager; Room in memory under Robolectric; Compose UI tests under Robolectric for onboarding (including the
cleartext dialog and a login against a scripted server), the library grid and its states, the detail screen
(with its Read buttons) and the phone / tablet navigation. The reader has its own tests in `feature/reader`:
locators the web client wrote (generated by the web's own code) restore to the same chapter and progression and
the other way round, preference persistence (DataStore), the debounced saver, the 409 flow against a scripted
server (`ReaderViewModelTest`), the WebView's request policy and lock-down, the sanitizer (and a test that its
three copies have the same rules), and a Compose smoke test that opens a small EPUB (`fixtures/mini.epub`,
built by `tools/make_test_epub.py`) in a real Readium navigator under Robolectric.

Phase 6b-2 adds, on the JVM: the timeline math across tracks, the sleep timer and its fade, listening chunks and the
retry that reuses the `client_id` (against MockWebServer), position save throttling with virtual time, the `409` rule,
the page URLs, series ordering, the migration, the Media3 data source against a scripted server, `PlaybackManager` and
`PlaybackService` under Robolectric (real ExoPlayer and MediaSession objects, no audio), and Compose tests for the mini
player, the full player, the series screens and the Listen/Read entry points.

Phase 7 adds, on the JVM (Robolectric for Room): outbox ordering, backoff blocking, replacement and temporary-id
remapping against a scripted server (`OutboxOpsTest`, `OutboxTest`); the pull side with upserts, tombstones, last write
wins and `resync` (`SyncRepositoryTest`); resumable downloads with Range, If-Range, a server that ignores or refuses the
range, size and ETag checks (`FileFetcherTest`); the download manager's plan, limits, resume, integrity, access loss, user
isolation and wipe (`DownloadManagerTest`, `SignOutWipeTest`, `SessionManagerTest`); the offline path of the three
readers with the server stopped (`OfflineReadersTest`); the repositories behind reads, reviews, hiding, folders and
bookmarks (`PersonalRepositoriesTest`); the migrations 1 to 4 from the exported schemas (`MigrationTest`); the new screens
and the comic bookmarks (`OfflineUiTest`, `ComicReaderTest`); and `ApiContractTest` over every operation the app calls.

`DownloadWorkerTest` runs the real worker over a scripted server (waiting for Wi-Fi, a lost network, a stopped job and
its `Range` resume, a refused foreground service); `NetworkPolicyTest` the "Wi-Fi only" rule on Wi-Fi, mobile data,
Ethernet and both through a VPN.

**Not tested without a device (reader 2):** text selection and its handles in Readium and in the foliate WebView (and
that Android's own toolbar stays away), where highlights and the search and speech marks are drawn, tapping a
highlight, foliate search and speech in a real WebView, any real text-to-speech voice, audio focus, the read-aloud
notification and background behaviour, ML Kit (download and translation), a real Wiktionary dictionary of full size,
the share sheet and "Save to…".

**Not tested without a device (phase 7):** WorkManager's real scheduling (constraints, expedited jobs, backoff, the
periodic jobs surviving a reboot), what a real Tailscale VPN reports about the network under it, the download foreground
service and its notification on Android 12 to 15 (the `dataSync` type, the background start limits, the 6-hour
timeout), the system's notification dialog, manufacturer task killers, a full phone, ExoPlayer playing real
downloaded files and Coil decoding real downloaded pages (the tests check the URIs and files they are given), real
TalkBack use of the new screens, and the release build **running** (R8 is built and linted, not exercised: a
missing keep rule shows as a crash in Readium, Media3 or a serializer on first use).

**Not tested without a device (6b-2):** real audio playback and seeking in real MP3/M4B files, the foreground service
and its notification, the lock-screen and Bluetooth/headset controls, audio focus and the unplugged-headphones pause,
the sleep timer fade as heard, the notification permission prompt, the comic reader on real pages and gestures (the
module has its own tests), image loading through Coil.

**Only a phone can show (comic reader, ADR 0039 slice 8):** how long a tall page takes to decode in strips and
whether scrolling stays smooth, what such pages do to a phone short of memory, seams between strips on a real GPU, how
well borders are found on real scans, and whether a page visibly moves when its borders are found late.

**Only a phone, a headset or a car can show (audio player, Android Auto):** that the app appears in Android Auto at all,
its lists, search, voice search and covers there; "play" from a headset, Bluetooth or the car with the app not running
(with the server there and away: the notification says "Loading…" until the book plays or cannot be had); next and previous of real
buttons; the icons in the notification and the car; the shake's strength and whether the sensor still reports with the
screen off; `LoudnessEnhancer` and skip silence as heard; going back after a phone call; the sleep timer's last words.

**Not tested without a device (arriving books):** Readium's web views waiting for parts that have not come (how many wait
at once, what the page shows meanwhile), Android's own zip reader on a file with holes, and all of it on a poor line.

**Not tested without a device (reader):** how EPUB and PDF actually look and turn pages (Readium's WebView,
PDFium rendering, swipes and taps, text selection), the foliate-js reader in a real WebView (layout, scrolling,
RTL, fixed layout, `addWebMessageListener` on the installed WebView, the `blob:` chapter frames under the page's
CSP), the Content-Security-Policy `<meta>` added to Readium's pages (checked against headless Chromium with the
policy and stand-ins for Readium's hosts: Readium's script, style sheet and fonts load, remote images, styles and
connections do not; only a device shows that Readium's real pages work under it), the OpenDyslexic font,
system bars and keep-screen-on, and a book downloaded over a real tailnet.

**Not tested without a device (app):** the real Android Keystore (`AndroidKeystoreCipher`, Robolectric has no
`AndroidKeyStore` provider; the token store itself is tested with a stand-in cipher), real image loading and
caching by Coil, the launcher icon on a real launcher (adaptive and themed rendering), edge-to-edge and
system bars, the IME behaviour of the login form, pull to refresh by touch, TalkBack, the look of the
colours on a real screen, and behaviour on a real tailnet (MagicDNS, `tailscale serve`).

## Dependency versions

`gradle/libs.versions.toml` pins stable releases at least two weeks old (checked 2026-12-20): Gradle 9.9.3,
AGP 9.5.3, Kotlin 2.4.21, KSP 2.3.14, Compose BOM 2026.11.01, Material 3 adaptive 1.3.0, Navigation 2.10.2,
Lifecycle 2.11.1, Room 2.8.5, Paging 3.5.3, DataStore 1.3.0, OkHttp 5.5.1, kotlinx.serialization 1.13.0,
Coil 3.6.3, Media3 1.11.1, Robolectric 4.18.1, ktlint 1.8.0, Readium 3.4.0 (with webkit 1.17.0, fragment 1.9.0, jsoup 1.23.2 and
desugar_jdk_libs 2.1.5, which Readium's AARs require). The new PDF view is `androidx.pdf` 1.0.0-beta01 (Apache-2.0; `pdf-core`,
`pdf-viewer`, `pdf-document-service`, with Material Components 1.13.0 and RecyclerView, which the viewer needs). WorkManager 2.12.0 runs the downloads and the periodic sync. Readium's PDF adapter needs two libraries that exist only on JitPack
(`com.github.marain87`): `settings.gradle.kts` allows that one group from there (ADR 0013). Room schemas are exported to `app/schemas/` and committed: a released
database version is never edited, change it with a new version and a migration.
