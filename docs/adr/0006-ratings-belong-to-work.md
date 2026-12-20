# 0006: Ratings, reviews and reads belong to the work

Status: accepted (2026-12-20)

## Decision
`works` is the abstract book; `items` are files (EPUB, PDF, audiobook). Ratings, reviews and
`reads` (finished dates, stats) point to the work, so the ebook and the audiobook of the same book
share them. Progress and annotations point to the item, because positions differ per format.

## Consequences
- Finishing the audiobook counts as reading the book once, not twice.
- The scanner/Inbox must be able to link items to the same work, and to split them again.
