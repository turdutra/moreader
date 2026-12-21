# 0006: Ratings, reviews and reads belong to the work

Status: accepted (2026-12-20)

## Decision
`works` is the abstract book; `items` are files (EPUB, PDF, audiobook). Ratings, reviews and
`reads` (finished dates, stats) point to the work, so the ebook and the audiobook of the same book
share them. Progress and annotations point to the item, because positions differ per format.

## Consequences
- Finishing the audiobook counts as reading the book once, not twice.
- The scanner/Inbox must be able to link items to the same work, and to split them again.

## Amendment (2026-12-20): merge and split
- Merging works moves every user's review and reads to the target in the same transaction as the
  items (`db::reviews::move_reviews_and_reads_tx`): the newer live review wins, the stronger open
  read wins, finished/abandoned reads are all kept.
- Splitting an item off leaves reviews and reads on the original work: they cannot be assigned to
  one of the two books, and copying them would double-count stats. Progress follows the item.

## Amendment (2026-12-21): reviews are private
Arthur's decision: a review is read by its author only, admins included in "nobody else". The route
that listed other users' reviews (`GET /api/v1/works/{id}/reviews`) is removed, and the web client
has no "private" switch any more. `private` stays in the API shapes so that the Android app keeps
working: it is always `true` in answers and ignored in requests. The database column stays too
(written as 1, never read); dropping it is not worth a table rebuild.
