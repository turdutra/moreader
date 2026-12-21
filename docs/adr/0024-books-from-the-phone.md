# 0024: Books from the phone

Status: accepted (2026-12-21); built in the Android app except the Library (see the amendment)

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
  is signed in; a book added while signed out or offline is checked at the next sync. An answered check is not repeated.

With the setting off, nothing about a phone book leaves the phone unless the user asks. No file, name, title or position
is ever sent for a book that did not match.

**The route.** `GET /api/v1/items/by-fingerprint/{fingerprint}` answers the file and item the signed-in user may see that
has a file with this fingerprint and is on disk (`db::access`), else 404. The app computes the fingerprint itself
(BLAKE3 from commons-codec); `fixtures/phone/expected.json` is checked by both the scanner's test and the app's, so the
two cannot drift apart silently.

**Linking.** Every file of the phone book must match the same item, and the item's download must be made of exactly those
files (all tracks of an audiobook; for a comic, the same number of pages). Then the files are moved into the download
layout, the download is complete without fetching the book, the position, highlights and bookmarks move to the server
item and go through the outbox, and the phone book is gone. An MP3 with other tags matches (its fingerprint leaves them
out) and keeps the phone's bytes; the manifest notes the server's size so it is not fetched again. Otherwise the phone
copy stays as it is. A book open in a reader or the player is linked later.

**On the phone.** A phone book has a negative item id and `serverId` 0 in the position and annotation tables, so it
cannot collide with a server item and sign-out leaves it. Its directory is laid out as a download (with a
`manifest.json`), which is why the readers and the player open it unchanged. Comics are stored as page images, as
downloaded comics are (ADR 0015); CBZ and CBR (including RAR 5, with junrar, UnRAR licence) are read. CB7, CBT and
folders of images cannot be added from the phone.

**Finished and removal.** A phone book is finished when the user marks it so in Downloads (then "After finishing a book"
applies). Removing it deletes the only copy moreader has, with its position, highlights and bookmarks; the dialogs say so.

**Not built yet:** the Library's phone badge and "On this phone" filter, and the Library's own "Add" entry (today it is in
the Downloads screen's top bar). Without a signed-in account a book can be added ("Open with moreader") but not listed or
read until sign-in.
