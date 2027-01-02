# 0033: When something goes wrong

Status: accepted (2026-12-29)

## Context
The server had been made for hostile files (ADR 0017), and an audit asked what else can go wrong on a NAS at home: a full
disk, a dataset that is not mounted, a kill or a power cut at any moment, a wrong clock, two servers on one folder, a job
that breaks. Each was tried or read through. This is what holds from now on, so that new code keeps to it.

## Decision
**Reading goes on.** What is only noted in passing (when a session was last used) never fails a request. A write that the
disk refuses is told as such, `507 storage_unavailable`, with one clear line in the log; a database that is in use for too
long is `503`. Clients keep and repeat what gets either.

**"Saved" means committed.** A statement with `RETURNING` outside of a transaction is fetched with `fetch_all`: sqlx's
`fetch_one` and `fetch_optional` end at the first row and drop the error of the commit after it (`db/tests/commits.rs`
looks for them in the sources).

**Nothing found is not everything deleted.**
- A library folder with nothing in it, where there were books, is one that is not mounted: the scan stops with an error
  and changes nothing. (An empty folder *inside* a library cannot be told from deleted books: they are missing for 30
  days, and the log warns when many go at once.)
- What a scan cannot look at is reported and left as it is.
- A library that is in the database does not have to be there when the server starts.

**Deleting for good trusts the clock only a little.** The daily clean-up (trash, missing books) notes when it ran. More
than a week since the last one means that the server was off or that its clock is ahead: that clean-up is left out, and the
next one, a day later, is not. Positions and sync times from the future are not believed either.

**What a book says is bounded**, as in the editor: title and subtitle 500 characters, description 20,000, names 300, 100
people, 10,000 chapters.

**One server per config folder** (`moreader.lock`, held while the process lives). The next one waits 15 seconds, then says
why it stops.

**A stop takes less than 10 seconds**, after which Docker kills: 4 for requests, 2 for the database, 2 for threads. A scan
is not waited for: any step of it may be interrupted.

**Background jobs start again** 5 minutes after a panic, with an error in the log. A book that breaks the matching waits
like one that failed. A handler that panics answers 500.

**Connections** that nobody uses for an hour are closed.

**A search looks for 16 words**, those that are not part of another one, the longest first; all the text conditions of a
filter for 64; at most 200 smart folders are counted for one list. KOReader's hashes are made by one job in the
background, which a request waits 3 seconds for.

## Rejected
- **Marking missing folder by folder** (an empty folder in a library means "not mounted"): many tools leave the empty
  folder of a deleted book behind; such books would stay for ever.
- **A clean-up that asks an admin**: nobody would answer; a day is enough for a clock.
- **`synchronous = FULL`**: every commit would wait for a disk that turns. Only the entry of a deleted book does, before
  its files move.
- **A time limit for requests**: SQLite finishes a statement nobody waits for any more, so it would not free anything.
- **`tower-http`** for panics and time limits: 20 lines do it.

## Consequences
- An admin who empties a library folder by hand sees "it is empty, and there were books in it" until something is in it.
- After a week or more off, the trash is emptied a day later than it could be.
- There are two more small files in the config folder: `moreader.lock` and `last-clean-up`.

## Amendment: the new parts of ADR 0039 and 0040 (2027-01-02)
The same rules, after an audit of what came since:
- **What a read only keeps for later does not fail it:** the noted pages of a comic, the map of an ebook and its audiobook, the times given to the
  devices that sync, at the start of the server too.
- **"Not now" is not "never".** A book that took too long to be paired with its audiobook is tried again after an hour. A scan that could not store
  what it found (a full disk, a database in use) is repeated after 65 seconds, as for files that are still being written.
- **The end of a long job is stored, however late.** The result of an alignment is kept in memory until the database takes it.
- **A file that was set aside (ADR 0017) is opened by nobody by itself,** the pass over the comics after a scan included.
- A job that waits for a retry waits for the end of a provider's rate limit as well.

**Known limit:** SQLite cannot open its database on a disk without any room (it has to make a file of 32 KB first), so a server that is *started* then
stops with "disk I/O error" and is started again until there is room. One that is running goes on.

## Amendment 2027-01-02: the website (security and stability audit)
The same rules for the pages in a browser. Each was broken somewhere and has a test (`web/e2e/troubles.spec.ts` and beside the code).

- **A place that cannot be read is not "never opened".** Readers and player do not open then, and offer "Try again": the first page turn would be saved over the real place.
- **Only what moved is saved.** `updated_at` says when somebody was at a place. Closing a tab or a player that was paused for hours sends nothing, or it would win over the phone.
- **Leaving in the middle of a save** sends the place again with `keepalive`. The server takes the same `updated_at` twice.
- **A browser has one session, whatever its tabs show.** `moreader.account.signedIn` holds the id of whoever is signed in. A tab of somebody else sends nothing more and is loaded anew
  (`takenOver`, checked before every request). Time that waits to be sent (`outbox.ts`) belongs to who read, and is never sent for the next person.
- **Signing out** first finishes what needs the session. If the server is away, the session ends at the next start, before anything is shown.
- **What was typed is kept** in a field that is saved without a button, also when Escape or "Close" takes it away (`savesItself.ts`). What could not be saved is said, and is still there.
- **No page without words**, also when the code or the texts of the app do not come: `routes/+error.svelte`, and `src/error.html` in both languages.
