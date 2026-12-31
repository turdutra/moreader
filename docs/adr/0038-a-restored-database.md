# 0038: When the server's database is restored from a snapshot

Status: **proposed** (2026-12-31). Nothing of this is built. Two questions for the owner are at the end.

Would extend ADR 0015 (offline and sync) and ADR 0018 (deployment). The idea of marking a restore comes from Sanguine
(github.com/OmarGoubail/sanguine, MIT), where every restore starts a new "generation" of the library.

## Context
The README says: roll back by restoring the snapshot of the config dataset. The server then knows what it knew at the
time of the snapshot (T0). The phones know what they learned until the restore (T1). Read in the code, not tried:

- The app asks for what changed since its last sync, a time after T0. The server has no such rows and says "nothing new".
- What was written between T0 and T1 left the phone's outbox when it was sent. The phone shows these reviews,
  highlights, clippings, shelves and places, the server and the web do not have them, and **nobody ever says so**.
- Ids are given out again. An item gets the highest id plus one, and works, reads and shelves the next free number. A
  book found after the restore can get the id of a book added between T0 and T1, which the phone may have downloaded.
- A sign-in that was revoked, or a password that was changed, after T0 is as it was before.

`resync: true`, which exists for a change of access, is not the answer: it makes the app drop its copies and take the
server's. Here the phone's copy is the only one.

## Decision (proposed)

**The server notices by itself.** Nothing may depend on somebody remembering a command after a ZFS rollback, and
everything the server could leave as a mark is in the snapshot too. But the clients come with a time the server gave them:

- The database keeps `synced_until`: no `server_time` later than this was ever handed out. It is moved a minute ahead
  before an answer needs it, so a server that is being synced with writes one row a minute, and an idle one nothing.
- When it starts, the server remembers that value (L), its own start (B) and the highest item and work id (N).
- A cursor `since` is known when it is at most L, or between B and now. Any other was handed out by a history this database
  does not have (or by a clock that was wrong): the database was restored.

What falls within the minute behind L is missed. An ordinary restart is never taken for a restore, because L is ahead.

**The answer says so, and leaves the phone its copies.** `GET /me/changes` and `GET /progress` get an optional
`restored: {known_until: L, known_item: N, known_work: N}`. `resync` stays false, so an app that does not know the field goes on
as today.

**The app sends back what only it has.** Before it takes over the server's state, it looks for its own rows changed after
`known_until`, deletions included, and puts them in the outbox. They go the usual way, with the usual rules: a newer row on
the server stays, and a place that another device moved is asked about (ADR 0015).

| Row | How it finds its book |
|---|---|
| item and work ids up to `known_item`, `known_work` | the ids are the same book |
| a higher id, of a book that is on the phone | by its fingerprint (`GET /items/by-fingerprint`, ADR 0024) |
| a higher id, of a book that is not | kept on the phone and listed as not placed; tried again after the next scan |

Then everything cached from the server is dropped and fetched, as after a `resync`. A download with a higher id is linked by its
fingerprint, or becomes a phone book (ADR 0030, as when a book is deleted).

**The README says the rest:** after a restore, "Sign out everywhere" for anybody whose access was taken away after the snapshot.

## Consequences
- One migration, one optional field in two answers, and a step in the app's sync that runs only after a restore.
- The web keeps nothing of its own: what was written there after the snapshot, and was never on a phone, is lost.
- To test: a server on a copied database, a client that synced after the copy, and each kind of row; an ordinary restart; a clock
  that was wrong.

## Rejected
- **A `moreader restored` command, or a new generation id on each restore** (as Sanguine has it): right only if it is run,
  and our documented way back is a snapshot.
- **`resync: true`**: it deletes the only copy.
- **Ids that are never used twice** (UUIDs for works and items): solves the third point only, and changes every route and client.

## Questions for the owner
1. **Ask before sending back, or do it silently?** Proposed: ask once, with numbers ("The server went back to 29 December.
   This phone has 4 highlights, 2 reviews and 3 places it no longer has. Send them / Leave them out"), because going back may have
   been the purpose.
2. **Is it worth building now?** It matters only after a restore. Until then the README says what happens.
