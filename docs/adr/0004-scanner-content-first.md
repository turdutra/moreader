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
- The library stays read-only. An optional drop folder + organiser may come in v2.

See PLAN.md, "Scanner for a messy library".

## Rejected
- Requiring an `Author/Title/` layout: does not match how the library is actually used.
- Moving files into order automatically: needs write access to the whole library; risky.
