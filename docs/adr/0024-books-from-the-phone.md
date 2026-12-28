# 0024: Books from the phone

Status: accepted (2026-12-21); built in the Android app (see the amendments)

## Context
Arthur wants to read books on the phone that did not come from the server, in any format the app
reads, and have them behave like downloaded books and appear in the Library.

## Decision
- **Adding:** "Add books from this phone" in the Library (Android's file picker, several files at
  once) and "Open with moreader" / Share → moreader from other apps. The app **copies** the file into
  its own storage (next to the downloads); the original is not touched or needed afterwards.
- **Formats:** whatever the app already reads (EPUB, PDF, MOBI/AZW3, FB2, CBZ/CBR/folders of
  images, audiobook files). Metadata and cover come from the file itself, read on the phone.
- **In the Library:** mixed with the server's books, with a phone badge and an **"On this phone"**
  filter chip; also listed in Downloads (storage bar, sort, "Remove", "Remove finished books") and
  covered by the "After finishing a book" setting.
- **Same readers and features:** reading position, highlights, bookmarks and clippings work as for
  downloaded books and are kept **on this phone only**.
- **Linking to the server:** the app computes the server's content fingerprint (ADR 0004). When the
  server has a book with the same fingerprint, the phone copy is linked to it: from then on it is that
  server book (progress, highlights, clippings, Journal sync as usual) and no longer a separate entry.
- **Otherwise strictly local:** nothing about a phone-only book is sent to the server (no file, no
  fingerprint, no position). Signing out keeps phone-only books unless the user removes them (the
  sign-out dialog says so).

## Rejected (for now)
- Uploading books to the server (a writable uploads library): would change the rule that the server
  never writes book files; not wanted now.
- Syncing positions of phone-only books between devices through the server.

## Amendment (2026-12-21): how it was built

**What is sent to the server.** "Otherwise strictly local" has one exception, which finding a match needs: the
fingerprints. They are sent
- when the user taps **Look for this book on my server** on a phone book, and
- for a **new** phone book when the setting **Check new phone books against my server** is on (the default) and somebody
  is signed in. The check belongs to the server and user who added the book: it is never made for another account, and a
  book added while signed out is never checked on its own. A check that could not be made (offline) is made at that
  account's next sync; an answered one is not repeated. The setting is in Download settings, and turning
  it off also stops the look-up of an import that is still copying.

With the setting off, nothing about a phone book leaves the phone unless the user asks. No file, name, title or position
is ever sent for a book that did not match.

**The route.** `GET /api/v1/items/by-fingerprint/{fingerprint}` answers the file and item the signed-in user may see that
has a file with this fingerprint and is on disk (`db::access`), else 404. The app computes the fingerprint itself
(BLAKE3 from commons-codec); `fixtures/phone/expected.json` is checked by both the scanner's test and the app's, so the
two cannot drift apart silently.

**Linking.** Every file of the phone book must match the same item, and what a download of that item holds must be
exactly those files (all tracks of an audiobook; for a comic, the same number of pages), also when the item is already
downloaded. Nothing of the phone book is given up early:
1. the files are hard-linked, or copied where Android refuses the link, into the download layout; the download is
   recorded only once it verifies;
2. the position, highlights, bookmarks and "finished" are copied to the server item and queued in the outbox, in one
   transaction (marks under ids derived from the phone's, so a second run does not overwrite later edits);
3. only then are the phone book's row and files erased.

A link cut short at any point (killed process, no space, a removed download) leaves the phone book usable and is
finished by the next one. A book open in a reader or the player is linked later. An MP3 with other tags matches (its
fingerprint leaves them out) and keeps the phone's bytes; the manifest notes the server's size so it is not fetched
again. A book marked as finished becomes a finished read of the work with the day it was marked, unless the user
already has a finished read of it.

**On the phone.** A phone book has a negative item id and `serverId` 0 in the position and annotation tables, so it
cannot collide with a server item and sign-out leaves it. Its directory is laid out as a download (with a
`manifest.json`), which is why the readers and the player open it unchanged. Comics are stored as page images, as
downloaded comics are (ADR 0015); CBZ and CBR (including RAR 5, with junrar, UnRAR licence) are read. CB7, CBT and
folders of images cannot be added from the phone.

**Finished and removal.** A phone book is finished when the user marks it so in Downloads (then "After finishing a book"
applies). Removing it deletes the only copy moreader has, with its position, highlights and bookmarks; the dialogs say so.

Without a signed-in account a book can be added ("Open with moreader") but not listed or read until sign-in.

## Amendment (2026-12-21): in the Library

- **"On this phone" chip** (Books view): the server's books that have a complete download, and the phone books, with the
  search and the format chips, in the Library's order (title). It is read **only from Room**: it never waits for the
  server and is there when the server is away or hanging, which is what the offline view needs. The chips filter by
  what is on the phone (a book with only its audiobook downloaded matches "Audio" and not "EPUB").
- **Mixed into the Books view**, with a small phone badge on the cover. The server's list is paged by title, so the rule
  is simple: *a phone book stands before the first loaded server book whose title sorts after its own*. Phone books that
  sort after everything loaded so far wait until the list has been read to its end, so scrolling down reaches them in
  their place; while no server book is loaded (still loading, error, away) all of them show. A search and the format
  chips apply to them as to the rest. The mix is made by the grid over the loaded pages and the in-memory list, so the
  server pager itself is untouched.
- **Never twice:** a linked phone book is erased. While a link is cut short, the phone book remembers which server item
  its link already made a download of (`linkedServerId`, `linkedItemId`, Room 11), and is left out of the lists as long
  as that download exists; if the download goes, the phone book is the book again.
- **Not in** Series, Folders or smart folders (their chips leave out the phone chip, and a phone book belongs to no
  series or folder).
- **"+"** in the Library's top row (Books view) starts the same "Add books from this phone" flow as the Downloads menu.
- **A phone book's page** (a tap in the Library or the chip): cover, title, author, format and size, Read or Listen, its
  clippings (kept on the phone, as the book's other marks), and a menu to mark it finished, look it up on the server
  and remove it. The page is also what the Library's detail pane shows on a tablet.

## Amendment (2026-12-22, after v0.2.0): temporary copies in "On this phone"
"On this phone" also lists the ebooks that are here only because they were opened (the reader's cache, the last six).
They open without the server like the others, but go when newer ones take their place, so they are marked. A book with a complete download is never shown as temporary. Comics and audiobooks
that were only streamed are not listed: the phone does not hold all of them.

**Marks on covers** (Arthur, 2026-12-22): everywhere in the Library, in series and in folders, a book on the phone has a
download arrow on its cover: green when downloaded, yellow (and with a broken line) when it is a temporary copy. No mark:
not on the phone. A book that is only on the phone keeps its phone badge.

## Amendment (2026-12-28): downloads of deleted books
A download whose book was deleted on the server becomes a book from the phone (ADR 0030, "Copies on phones").
