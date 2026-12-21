# 0024: Books from the phone

Status: accepted (2026-12-21), not built yet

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
