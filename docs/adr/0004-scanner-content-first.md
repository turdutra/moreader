# 0004: Scanner identifies books by content, folders are only hints

Status: accepted (2026-12-20)

## Context
The library is not organised consistently: loose PDFs/EPUBs in the root, some books in folders.

## Decision
- One ebook file = one book, wherever it is. Audio files in one folder are grouped into one
  audiobook only when tags or track numbers say so.
- Identity comes from clues in order of trust: earlier user corrections, ISBN/ASIN in metadata,
  ISBN found in the text, title/author metadata, file name, folder names.
- Low-confidence matches, duplicates and loose audio go to an Inbox screen for review.
- Files are recognised by a fingerprint (size + hash of first/last 64 KB), so moving or renaming
  keeps ratings, progress and highlights. Missing files are kept for 30 days.
- The library stays read-only (2026-12-28: except for deleting books, where an admin allows it, ADR
  0030). An optional drop folder + organiser may come in v2.
- *Amendment (2026-12-20), fingerprints:* the fingerprint is `v2:{size}-{blake3}` where the hash
  covers the size and the first and last 64 KB of the file. For files named `.mp3` it is
  `v2:mp3:{size}-{blake3}`: the ID3v2 tag at the start (header size, plus footer if flagged) and
  the ID3v1 / APEv2 tags at the end are left out, so `size` is the size of the audio payload and
  the 64 KB ends are those of the payload. Re-tagging an MP3, or tagging an untagged one, keeps
  its identity, and with it ratings, progress and highlights. Re-muxing an M4B (tag editors that
  rewrite the container, chapter tools) or re-encoding any file changes the content, so it gets a
  new fingerprint and needs a manual merge in the Inbox. The `v2:` prefix names the scheme, so a
  future change is detectable instead of silently never matching. A file modified less than 60
  seconds ago is skipped for that scan ("file is still being written"), so a copy in progress is
  never fingerprinted half done.

See PLAN.md, "Scanner for a messy library".

## Rejected
- Requiring an `Author/Title/` layout: does not match how the library is actually used.
- Moving files into order automatically: needs write access to the whole library; risky.

## Note (2026-12-21)
The "Inbox" screen is replaced by a "Needs review" filter in the library and "Identify…" in each
book's menu (see ADR 0014, amendment of the same date). The matching rules are unchanged.

## Note (2026-12-21): title and author link formats
"title/author metadata" above also decides which work a new file joins when there is no ISBN/ASIN
match; rules and limits in ADR 0006, amendment "linking by title and author".
