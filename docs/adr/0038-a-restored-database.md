# 0038: When the server's database is restored from a snapshot

Status: accepted (2026-12-31).

Extends ADR 0015 (offline and sync) and ADR 0018 (deployment). The idea of marking a restore comes from Sanguine
(github.com/OmarGoubail/sanguine, MIT), where every restore starts a new "generation" of the library.

## Context
The README says: roll back by restoring the snapshot of the config dataset. The server then knows what it knew at the
time of the snapshot (T0). The phones know what they learned until the restore (T1). Before this ADR:

- The app asks for what changed since its last sync, a time after T0. The server has no such rows and says "nothing new".
- What was written between T0 and T1 left the phone's outbox when it was sent. The phone shows these reviews,
  highlights, clippings, shelves and places, the server and the web do not have them, and **nobody ever says so**.
- Ids are given out again. An item gets the highest id plus one, and works, reads and shelves the next free number. A
  book found after the restore can get the id of a book added between T0 and T1, which the phone may have downloaded.
- A sign-in that was revoked, or a password that was changed, after T0 is as it was before.

`resync: true`, which exists for a change of access, is not the answer: it makes the app drop its copies and take the
server's. Here the phone's copy is the only one.

## Decision

### The server notices by itself
Nothing may depend on somebody remembering a command after a ZFS rollback, and everything the server could leave as a mark is in
the snapshot too. But the clients come with a time the server gave them (`db::history`, migration 0025):

- The database keeps `synced_until`: no `server_time` later than this was ever handed out. It is moved a minute ahead
  before an answer needs it, so a server that is being synced with writes one row a minute, and an idle one nothing.
- At each start the time from there to now is stored as a **gap**, with the highest item and work id of that moment. In a gap
  nothing was handed out, so a cursor from one comes from a history this database does not have: it was restored.

The gaps are kept: a phone may come back after several more restarts. An ordinary restart leaves a gap too, and nobody has a
time from it. If a phone is ever told of a restore that was none (the disk was full when the time should have been noted), it
fetches everything once more and, finding nothing missing, asks nothing.

### What the server says
`GET /me/changes` gets an optional `restored: {known_until, known_item, known_work}`. The answer is complete, as for `since=0`;
`resync` stays false, so an app that does not know the field goes on as before.

**Until then it takes nothing.** The app sends what waits *before* it asks for news, and a change made for work 120 must not land on
the book that has that id now. So the app says with every write when it synced last (header `moreader-synced`), and the server
refuses one from a gap: `412 restored`. The change stays in the outbox, and the app syncs.

### What the app does (`data/sync/LostChanges`)
In one transaction it sets aside its rows changed after `known_until`, takes the server's, and keeps those the server lacks:
reviews, reads, shelves and their books, hidden books, highlights and bookmarks, clippings, positions; removals too.

- What the phone had **not sent yet** goes out without a question. It was never on the server, so nobody took it back.
- The rest is **asked about once**, with numbers and the date: "Send them" or "Leave them out". Going back may have been the
  purpose. Waved away, the question comes again with the next start of the app; until then the phone shows what the server has.
- They go through the outbox like any other change. A later change on the server stays, and what another phone sent back is not
  made twice (reads and shelves are compared by what they say, since their numbers are given out again).

| The row is about | How it finds its book |
|---|---|
| an item and work up to `known_item`, `known_work` | the ids are the same book |
| a later one | the one book with a later id, too, that has the same title, credits, series and number; its item by kind, files and pages |
| one that is not there (yet), or two that look the same | it waits, is tried again at each sync, and is told of after 30 days like any change that could not be saved (ADR 0015, amendment 4) |

A **download** with a later id becomes a book of the phone with its place and marks, as when a book is deleted (ADR 0030), and is
linked again by its fingerprint, a comic by its name. An unfinished one goes. While a book with such an id is open the sync
waits, because what is read there would be saved under the id. Covers and pages are dropped: their addresses have ids in them.

## Consequences
- One migration, one optional field, one header.
- The web keeps nothing of its own: what was written there after the snapshot, and was never on a phone, is lost. So are the
  listening time that was sent after it (statistics), the account's settings, and the reading goal.
- A highlight or clipping that is sent back has the day it was sent back as its date. Reads and positions keep theirs.
- Not noticed: what a phone synced within the minute after the snapshot, and a restore of a snapshot from before this version.
- **A phone that signed in after the snapshot is not in the restored database.** It is signed out, and with that loses what only it
  had, as at every sign-out.
- After a restore, "Sign out everywhere" for anybody whose access was taken away after the snapshot (README).
- Not tried on a real phone or with a real ZFS rollback; the tests restore a copied database file, and script the server for the app.

## Rejected
- **A `moreader restored` command, or a new generation id on each restore** (as Sanguine has it): right only if it is run,
  and our documented way back is a snapshot.
- **`resync: true`**: it deletes the only copy.
- **Ids that are never used twice** (UUIDs for works and items): solves the third point only, and changes every route and client.
