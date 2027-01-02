# 0015: Android offline reading, offline-first data and sync

Status: accepted (2026-12-21)

## Context
Phase 7 of the Android app (PLAN.md F8 and F9): books, comics and audiobooks must work with no server, what the user
changes offline must reach the server later, and a second device or the web client must see it. The server side exists:
`PUT /items/{id}/progress` with the `409 stale_progress` rule (ADR 0006's progress is per item), the changes feed
`GET /me/changes?since=` (reviews, reads, folders, folder works, hidden works, bookmarks, with tombstones),
`GET /progress?since=`, and Range support on `GET /files/{id}/content`. Access is decided by the server for every
request (ADR 0014); a 404 means "not yours (any more)".

## Decision

### What is mirrored in Room (and what is not)
Room (database version 4) mirrors **the signed-in user's own data**, because that is what the user changes and must
see offline: positions (`progress`), reads, my reviews, folders and their works, hidden works, comic bookmarks
(`annotations`), plus the cursors (`sync_state`). Every row has `updatedAt` and, where the server has tombstones, a
`deleted` flag. The screens read these tables; the network refreshes them.

Not mirrored, deliberately: the catalogue (works, series, items) is **cached lazily** as before (what was browsed,
searchable offline) and refreshed from the API when online, not synced as a whole; other users' shared folders and the
contents of smart folders (the server evaluates filters); other people's reviews; statistics; listening sessions (they
only travel in the outbox); highlights and notes (the table takes them, the app has no UI for them yet); device
settings (reader, player, downloads), which are per device.

### Writes: Room first, then the outbox
A change is written to Room at once and a row is added to the `outbox` table (kind + JSON payload, per login). The
screen never waits for the network. Kinds: `progress_put`, `listening`, `review_put`, `review_delete`, `read_create`,
`read_update`, `read_delete`, `hidden_add`, `hidden_remove`, `collection_create`, `collection_update`,
`collection_delete`, `collection_move`, `collection_order`, `collection_works_add`, `collection_works_remove`,
`bookmark_create`, `bookmark_update`, `bookmark_delete`.

- **Order.** Rows go out oldest first, one at a time (a folder must exist before works are put in it). A row that
  waits in its backoff holds back every later row except those of independent kinds (`listening`). A failure that looks
  like the network being down ends the round.
- **Retry.** Network errors, 5xx, 408, 429 and a 401 (the login ended) keep the row with a doubling backoff (15 s to
  15 min); the same payload is sent again (idempotent: `listening` has its `client_id`, bookmarks their UUID). A
  connectivity callback retries at once. Rows older than a month are dropped.
- **Drop.** Any other 4xx cannot be fixed by retrying: the row is dropped, and where the optimistic local change is now
  known to be wrong (a hidden work the server cannot find, a folder or bookmark it refuses) it is taken back. A 404 on a
  deletion counts as done.
- **Replace.** Only the latest counts for a position, a review, a hidden mark and a reading list's order: a new row with
  the same `dedupe_key` replaces the waiting one.
- **Temporary ids.** A folder or a read made offline gets a negative id. When the server answers the `POST`, the local
  row, its children and the folder-works switch to the real id, and every waiting outbox row that names the temporary id
  is rewritten (`collection_id`, `parent_id`, `read_id`). A row that still carries a temporary id (its creation was
  dropped) is dropped. Rows are re-read just before they are sent, so a rewrite always reaches the next row.
- The runner is the existing `OutboxRunner` (one loop, kicked on every write, at sign-in and when a network is
  available); sign-out sends what it can for 8 s, then wipes the rest (the next login must not send it).

### Pulling: cursors, last write wins, tombstones, resync
`SyncRepository.sync()` sends the outbox, then asks `GET /me/changes?since=<cursor>` and `GET /progress?since=<cursor>`
(each cursor is the `server_time` of its last answer; the server keeps it 5 s behind its clock, so rows come twice and
merging is harmless). Rows are merged **by `updated_at`, last write wins**: a server row older than the local row (a
change that has not been sent yet) is ignored, otherwise it replaces it; a tombstone is a row with `deleted = true`
(kept 35 days, longer than the outbox keeps anything). This is the server's own rule (reviews, reads, folders: last
write wins by `updated_at`), applied on both sides.

**Progress** keeps the server's rule: `PUT` carries the reader's `updated_at`; if the server holds a newer position it
answers `409` with it. The app keeps the server's row and, when the reader is open, offers "Jump to the newer position
from <device>" as before; a `409` met by the background sender replaces the local row silently and the next open starts
there. Moving backwards on purpose works because the position carries its own time.

**`resync`.** `GET /me/changes` may answer `"resync": true` (an admin changed what the user may see since the cursor;
a missing field means false). Then the client drops everything cached from the server for that user (works, details,
items, Continue, progress, reads, reviews, folders, hidden, bookmarks and the cursors; the outbox stays), fetches again
from zero, and afterwards checks every download with the server: an item that now answers 404 or 403 is deleted from
the device. A resync answer is not asked for again in the same round.

**When.** On sign-in and app start, when a network becomes available, on pull to refresh (all in the process, one at a
time), periodically every 3 hours through WorkManager (`SyncWorker`, needs a network), and once more through WorkManager
when a sync found the server unreachable (so it also runs when the process is gone).

### Downloads
- **What.** Per item: an ebook (first file), an audiobook (all files in track order), a comic. "Download" on an item;
  "Download all" on a series or a folder takes the readable item of each work (or its audiobook if it has none), after
  a confirmation that names the number of items and the total size. A work with an EPUB and an audiobook is two items
  the user picks one by one.
- **Where.** `filesDir/downloads/<serverId>/<userId>/<itemId>/` (app-private, not the cache, so the system does not
  evict it), with `manifest.json` (the item and work as the API described them, the files with size and ETag, chapters,
  pages) and the cover. Per user: another account on the device does not see them; **sign-out deletes the whole tree**
  and the rows, whatever the server or user.
- **How.** One WorkManager job per item (`DownloadWorker`), with a progress notification (foreground service type
  `dataSync`), constrained to an unmetered network when "Wi-Fi only" is on (default), a connected network otherwise, and
  to a device whose storage is not low. The bytes come through the app's **one `OkHttpClient`** (cleartext guard, token).
- **Resumable.** A file is written to `<file>.part`; after an interruption the next try sends `Range: bytes=<n>-` with
  `If-Range: <etag>`. `206` must start where asked; `200` restarts from zero (the file changed); `416` drops the part.
- **Integrity.** A finished file must have the size the server listed; its ETag is stored and later compared with a
  conditional request for the first byte (`checkForUpdates`, on the Downloads screen and after a resync); a different
  size or ETag fetches the item again. A download is "complete" only if every file of the manifest is on disk at its
  size.
- **Limits.** A storage limit (none, 1, 2, 5, 10, 20 GB) and the free space of the device (100 MB stay free) are checked
  before anything is queued, with the size of what is queued already counted.
- **Comics: page images, not the archive.** The server already extracts and resizes pages; the app would otherwise need
  readers for CBZ, CBR (RAR), CB7 and CBT. A download stores the pages at a chosen width (1200, 1600 by default, 2400
  or the original) as one file each, so a phone does not store 3000 px scans, and the offline reader gets a local
  `PageSource` (`LocalPageSource`, Coil reads the files). Cost: the width is fixed at download time, and the size is
  only known when the pages are there (the estimate is the archive's size).
- **Reading and listening.** Books open from the download first (`BookRepository`: a downloaded book needs no server);
  the old "last six books" cache stays for books that were only opened. Audiobooks play from `file:` URIs through
  `DefaultDataSource` over the same OkHttp data source, with item, files and chapters from the manifest. Comics open
  the local pages and the work's title, series and direction from the manifest.
- **Access.** A 404 or 403 for a downloaded item (while downloading, in `verifyAccess`, after a resync) deletes the
  download. Nothing on the device outlives the server's "no".

### Release build
R8 (minify + shrink resources) with keep rules for Readium, Media3, Room, kotlinx.serialization and Coil;
ABI splits `arm64-v8a` and `armeabi-v7a`, no x86 and no universal APK (AGP's `splits` block is per project, so the debug
APKs are split the same way: a phone is the target, the emulator needs an arm64 image); each split has its own
`versionCode`; signing from
`MOREADER_KEYSTORE`, `MOREADER_KEYSTORE_PASSWORD`, `MOREADER_KEY_ALIAS`, `MOREADER_KEY_PASSWORD` (environment or Gradle
properties, never in the repo); without them the release is built unsigned. CI builds a signed release only when the
GitHub secrets exist. See `android/README.md`.

## Rejected
- **One `POST /sync` endpoint** (PLAN.md's first idea): the per-feed endpoints already exist, are idempotent and are
  used by the web client; a second protocol would mean two sets of rules.
- **Mirroring the whole catalogue in Room.** The library can be large and the server filters and searches it; what was
  browsed stays cached, and what a download needs is in its manifest.
- **Downloading the comic archive** (needs four archive readers on the phone).
- **PowerSync or another sync engine:** the data is small and the rule is simple (PLAN.md's own estimate).

## Consequences
- A change refused for good by the server (a 4xx) is taken back locally only for hiding, folders and bookmarks; a refused
  review or read stays in Room until the next `resync` or sign-in (they are refused only when the work is gone).
- Ordered delivery means one row stuck in its backoff holds the later rows of ordered kinds back for at most 15 minutes
  (the network coming back retries at once).
- A server that does not send `resync` (older) simply never triggers it.
- `ApiContractTest` covers every operation the app calls; after `just openapi` it says what to change.
- Not testable without a device: the foreground service and its notification, WorkManager's real scheduling and
  constraints, notification permission, free-space behaviour on a full phone, ExoPlayer playing real local files, Coil
  decoding real downloaded pages, and R8's effect on a real install (the release APK is built and linted, not run).

## Amendment (2026-12-21): background downloads

Prompted by background-upload bugs of another self-hosted Android app (immich-app/immich #32320, #32955) and by ADR
0005: the server is reached over Tailscale, a VPN. This replaces "constrained to an unmetered network" under
"Downloads / How" above.

### "Wi-Fi only" is decided when the job runs
WorkManager's `UNMETERED` constraint may never be met behind a VPN: Android counts a VPN as metered unless the VPN app
says otherwise, and some Wi-Fi networks do not report `NOT_METERED`. A download job therefore asks only for a
**connected** network (and storage not low), and `NetworkPolicy` (`data/net`) decides:

| Active network | Allowed with "Wi-Fi only" |
| --- | --- |
| no VPN | Wi-Fi, Ethernet, or `NOT_METERED` (so a Wi-Fi marked metered, such as a phone hotspot, is allowed) |
| VPN whose capabilities name Wi-Fi or Ethernet | yes |
| VPN whose capabilities name another transport (mobile data) | only if `NOT_METERED` |
| VPN that names no transport | a validated Wi-Fi or Ethernet network exists, else all validated networks are `NOT_METERED` |

Android normally copies the transports of the underlying networks into a VPN's capabilities. `getUnderlyingNetworks` is not in
the public SDK, so the last row looks at all networks of the device instead.

- A job that may not run returns `retry` at once, without a request to the server; the row says "Waiting for Wi-Fi".
- It starts again through a network callback while the process lives, and otherwise through a periodic
  `DownloadWaitWorker` (15 minutes, only while something waits, cancels itself). No polling loop.
- A running download stops when the network stops being allowed (network callback, and a check as bytes arrive: a VPN
  can move to mobile data without breaking the connection). The partial file stays.

### Urgency, foreground service, stops
- What the user just tapped (one item, the first of a "Download all", a retry) is **expedited**
  (`RUN_AS_NON_EXPEDITED_WORK_REQUEST` when the quota is used up); everything else is ordinary work.
- `setForeground` is called only when a foreground service may be started: below Android 12, or the app is on screen, or
  it is exempt from battery optimisation. Expedited work alone does not permit it. A refusal
  (`ForegroundServiceStartNotAllowedException`) is logged once and the download goes on without a notification.
- A job the system stops (Android 15: `dataSync` services get 6 hours per 24 hours, then `onTimeout`; also the job
  time limit of a background job) is cancelled, its row goes back to "queued", WorkManager runs it again and the
  transfer continues with `Range`.
- A job gives up after 8 **real** failures. It keeps its own count: WorkManager's `runAttemptCount` also counts waits for
  Wi-Fi and system stops.
- At sign-in, a queued download without a job that can run (including one of an earlier version still waiting for
  `UNMETERED`) is scheduled again.

### What the user is told
- Before the first download on Android 13+ without the notification permission: what it is for, then the system's
  question. The download starts whatever the answer.
- Download settings (the gear of the Downloads tab; on the tab itself until 2026-12-21), "Background downloads": whether the app is exempt from battery optimisation, a button to the system's
  list (`ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS`, not the direct request dialog: the user decides there), whether
  notifications are off, and a note that some manufacturers kill background apps (dontkillmyapp.com, as text).

### Not testable without a device
How a real Tailscale VPN reports its transports on each Android version, the hand-over between Wi-Fi and mobile data,
expedited quota, the Android 15 timeout, Doze delaying the 15-minute re-check, and manufacturer task killers.

## Amendment 2 (2026-12-21): requests for several items, and storage

### User-initiated data transfer jobs (Android 14+)
A request for several items ("Download all" on a series or folder, or a book with more than one format) that the
user confirms while the app is on screen becomes **one** `JobScheduler` job with `setUserInitiated(true)`
(`RUN_USER_INITIATED_JOBS`). Such a job is not held to the Android 15 `dataSync` time limit or to job quotas.
WorkManager does not offer it, so `TransferJobService` is our own; it runs the same per-item code as `DownloadWorker`
(`work/ItemTransfer`), so there is one download implementation.

- It asks for any network (`NETWORK_TYPE_ANY`, never "unmetered": VPN), storage not low, the estimated bytes, an
  exponential backoff from 30 s, and is persisted across reboots. It shows its notification first thing in `onStartJob`.
- WorkManager stays in charge of single taps, Android 8 to 13, a request made while the app is not on screen, and
  any refusal by the system to schedule the job.
- **Wi-Fi only.** The job asks `NetworkPolicy` like a worker does. When the network is not allowed (at the start or
  mid-transfer) it hands its items back to WorkManager, which already has the Wi-Fi callback and the periodic
  re-check. The request does not become user-initiated again by itself.
- **Failures.** 8 real failures per item as before; a failed item is retried in the next run of the job (backoff).
  After 3 failures in a row the job asks whether the server answers at all (`/api/v1/info`): if not, the run stops;
  if it does, the items are at fault and the next ones go on, so a few broken items never hold back the rest.

### One owner per item
`downloads.runner` says who runs an unfinished item: `job` (the user-initiated job), `work` (its own WorkManager job)
or empty (waiting its turn). A worker that finds it is not the owner does nothing; the job cancels an item it loses or
that is deleted. Inside the process one lock per item keeps two transfers off the same file. At sign-in (and so after a
reboot or a killed process) `repair` leaves a job that JobScheduler still has, and gives everything else unfinished
without a job to WorkManager.

### What survives leaving a screen, a removal and sign-out
- Queueing, the Wi-Fi rule change, retry and removal finish even when the screen that asked goes (`NonCancellable`),
  and the rows of a request are written in one transaction: no item is left owned by a job that was never asked for.
- A removal deletes the row first, stops the running transfer, then deletes the directory under the item's lock.
  After a row is created it only changes by column, so a late write cannot bring it back. Sign-out stops the
  transfers and waits for them before it clears the files.

### Order and concurrency
A request keeps the order the user reads in (`batchId`, `queuePos`): a series in the server's series order (volume,
chapter, title, specials last), a folder in its reading order (also the works not cached on the device). At most
**2 items** of one request transfer at a time (`DownloadManager.BULK_CONCURRENCY`); the rest show "Waiting its turn".
The next starts when one completes, fails for good or is removed; an item in its retry backoff keeps its place.
Two requests each have their own 2.

Asking again queues only what is neither complete, queued nor running. A failed item keeps its files: finished files
are not requested again and a cut-off file continues with `Range`. The storage check and the confirmation count only
what is missing. An item that used up its attempts is now marked
**failed** (before, it stayed "queued" with no job and "Download all" skipped it).

### Storage
The Downloads tab shows the space used against the limit (or the free space), sorts by last opened, size or title, and
has "Remove finished books" and "Remove all downloads" (both confirm and say what is freed). A finished book loses
only its **complete** downloads (also with Ask and Undo, looked at again when the removal happens): a format still
arriving, or cut off, stays. A book is *finished* when
its newest read is "finished" and none is open (a re-read is not finished).

**After finishing a book** (device setting): **Ask** (default; dialog with "Don't ask again"), **Remove the download**
(snackbar with Undo; the files go only when the snackbar is gone) or **Keep it**. It is triggered in
`ShelfRepository`, through which every change of a read in the app goes. Reads that arrive by sync (finished on the web
or another phone) do not trigger it; "Remove finished books" covers them.

**Never under an open book.** A book in a reader's screen, or loaded in the audiobook player (also paused), is only
marked (`removeWhenClosed`) and removed when closed; if the process dies first, a few seconds after the next start of
the UI. The same holds for "Remove" on the Downloads tab, and "Check for changes" does not replace an open book's
files. The exception is lost access (404/403): it removes at once, as before.

Room version 7 adds `batchId`, `queuePos`, `runner`, `openedAt` and `removeWhenClosed` to `downloads`.

### Not testable without a device
That the system accepts and runs the user-initiated job and shows its notification, the Task Manager's "Stop", the
job after a real reboot, the hand-over when Wi-Fi drops, and a removal at close with a real reader and player.


## Amendment 3 (2026-12-21): local first, and what "offline" means

Many apps stay "online" on a Wi-Fi without internet, with broken DNS or behind a dropped VPN, and show a spinner or an
error. The offline part must work in all of these.

### Local first
Every screen with stored data shows Room's data at once and asks the server afterwards: the Library's books (the cached
pages, replaced when the first server page arrives), series and folders (the series answers are now kept as JSON in the
Journal's cache table), the book page, the Journal, the readers and the player. A spinner means nothing is stored.

A downloaded book, comic or audiobook, and an ebook still in the cache, open at the position stored on the device
without any request. The server is asked afterwards (and again when it comes back); a position another device saved
later is offered with the "newer position" question, in the comic reader too. Opening is not reading: the place a book
opened at is never saved back, so an old local place cannot overwrite a newer one. While the question is unanswered
nothing is sent. A cached ebook is re-checked in the background, so a changed file is used from the next opening.

### Positions: never over another device's without asking
This replaces "a `409` met by the background sender replaces the local row silently" above. For each item the app keeps
a **base**: the server row reading here started from, or none (`data/sync/PositionRule`, stored in `journal_cache`).
Before every send, from the readers, the player or the outbox, the server is asked. A row that is not the base, not
this device's own and not the same place is another device's news: the position is saved in Room, the send waits, and
the user is asked. Jump takes theirs; Stay makes theirs the base, and ours is sent only if the user really read on.
Waving the dialog away answers nothing: nothing is sent, and the next opening asks again. With the app closed the
outbox row stays (it holds nothing else back), and a sync does not overwrite a position that waits. A clipping visit
takes a later place from another device as the one to go back to.

### "Unreachable" is one thing (`data/net`)
`ServerAnswersInterceptor` on the one `OkHttpClient` judges every answer of the signed-in server. Unreachable: any
`IOException` (no route, DNS, timeout, TLS), a redirect, a web page, 502/503/504/511/407 and 520-530, and a 401, 403
or 404 without our `{error, message}` body; also, where JSON is expected, an answer that is not JSON. All of these mean
stored data and a small offline line. Only our server can end a session or take a download away.

Android's "connected" and "validated" flags decide nothing (Tailscale and AdGuard make them unreliable); a network
change only asks the server again.

One failed or odd request does not flip the app offline: `/info` is asked, and only its failure does. Because no return is counted then, whatever waits after a failed request waits for a recovery or a growing pause (3, 10, 30, then every 60 s) and asks again. A return must
hold for a second before the screens load again. A certificate that is not trusted, and a server name that stays
unknown while other names resolve, have their own words in the offline line.

### Timeouts and coming back
Interactive requests: 3 s to connect, 8 s in all, and a DNS lookup is cut off after 3 s. Downloads, streams, sync and
provider searches have long timeouts. `Reachability` remembers a failure: reads fail at once for 10 s, and `/info` is
asked again after 2, 4, 8, 15, 30, then every 60 s, and at once on a network change, pull to refresh, "Retry" and when
the app comes to the front. On recovery the outbox is sent, a sync runs and the open screens load again.

### First-login setup and books from the phone
The setup of ADR 0025 never appears, and nothing waits for it, while the server is unreachable. Books from the phone
(ADR 0024) are local books like downloads: they open at once and the server is never asked about them.

A server answer that arrives after the stored list loads at least as far as was on screen, so the list does not move.

### What is available
While offline (with a button in the offline line that turns on "On this phone"), books that are neither on the
phone, downloaded nor cached are dimmed and marked "Not on this phone"; tapping one says
so at once and still offers its page.

Amended after v0.2.0: the same mark is on a series of which no volume is on the phone (it still opens, to see what is in
it), and on each volume inside a series.

### Not testable without a device
The real behaviour of a captive portal, Private DNS failures, a Tailscale or AdGuard VPN going down, and how quickly
Android reports network changes.

## Amendment 4 (2026-12-29): one stuck change, and how long a change waits

Found by the safety audit. One change that the server always failed on (a 500, an answer nobody can read) held back every
later one, for up to a month. A change older than a month was dropped without a word, also when the phone had simply been
offline that long, or when its clock had jumped ahead.

This replaces, under "Writes" above: "A row that waits in its backoff holds back every later row ...", "Rows older than a
month are dropped", and that every 5xx counts the same.

### Lanes
Rows still go out oldest first, one at a time. A row that cannot go out holds back only the later rows of its own lane:

| Lane | Kinds |
| --- | --- |
| reviews | reviews, ratings, reading dates |
| folders | everything about folders and their books |
| hidden books | hide, unhide |
| marks | highlights and bookmarks |
| clippings | clippings; they also wait for marks (a quote names its highlight), never the other way round |
| one each | the settings, the libraries to show, the reading goal |
| none | positions and listening time: each row on its own |

Nothing on the server ties one lane to another. A new kind must be given a group (`OutboxGroup`); a test fails until it is.

### Whose fault a failure is
- **The row's:** the server answered 500 or something unreadable, or gave no answer to this request but does answer
  `/info` (asked once after each such request). The row gets its own backoff, its lane waits, the others go on. After 5 such rows a round ends.
- **The server's:** it is away, or takes nothing now (401, 429, 502, 503, 504, 507 for a full disk). The round ends and the **whole queue** pauses, 15 s
  to 15 min, in memory. No row counts it as a failure. Before, a phone that was offline with two changes waiting looked at its
  queue every second.

### Giving up
A change waits as long as the phone is offline. It is given up only when the server itself has failed on it for 30 days
(counted from the first such failure) and at least 20 times; the second rule is for a clock that jumps. Positions are never
given up. What was given up is told once, in a dialog on the next tab the user opens, by kind and number; it stays until it is
answered. The change itself stays on the phone, as before.

Tombstones on the phone are kept for 35 days *and* until what waits has gone out.

Room version 15 adds `outbox.first_failed_at`.

### Consequences
- A change made offline months ago is sent when the phone comes back, and the server takes it as new: it can replace what
  another device wrote to the same review or setting meanwhile. That was already so within the month.
- 10,000 rows per kind are kept, so listening time offline has a limit: about 5 hours a day for a month.

## Amendment 5 (2026-12-29): series among the books

With ADR 0034 the stored library is shown as cards of books and series, put together on the phone. The books of the
series that come by are fetched and stored for that (the server's page names only the series); this is still what was
browsed, not a mirror of the catalogue. A series of which no book is on the phone is dimmed; its page, if it was never
opened, is made from the stored books.

## Amendment 6 (2026-12-31): a server restored from an older copy

See ADR 0038: `GET /me/changes` may answer `restored`, a write may be refused with `412`, and the app then keeps what only it has.
