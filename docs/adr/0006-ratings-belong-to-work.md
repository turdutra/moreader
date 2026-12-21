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

## Amendment (2026-12-21): linking by title and author
An EPUB without accents and a MOBI with them became two works on a real library: only ISBN/ASIN
linked formats. Ratings belong to the book, so the formats have to be one work.

- **When** a new item has no ISBN/ASIN match, it joins the one work with the same title and at
  least one author in common (`domain::link`, `db::link`). Ebook formats and audiobooks link with
  each other; comics never (series and volumes are their own logic).
- **Compared:** Unicode NFKD, accents of Latin and Greek letters removed (marks that make a letter
  in other scripts stay), case folded, punctuation dropped (`C++`, `C#` kept). A leading article
  (English, Portuguese, Spanish, French) may be missing on *one* side; two different articles do not
  match, so no language has to be guessed. Authors: the same folding after `Last, First` is turned
  round; `Unknown`/`Various` are nobody.
- **Not linked:** `Title: Subtitle` against `Title`; two different subtitle fields; different series
  index, volume or chapter; two candidates; libraries that are not visible to the same users
  (a book's title, cover and description belong to the work, so linking must not show them to
  anyone new). A subtitle *field* only one side has is ignored.
- **Taken from the joining format:** what the work lacks (description, series, narrators, ...), a
  better accented spelling of the same title, and the **stricter** age rating of the two. Locked
  fields are not touched.
- **Splits are remembered** (`unlinked_works`, `unlinked_files`, keyed by file content): neither a
  scan (also after the item was purged and the file came back) nor the pass joins them again. A merge
  by hand forgets it. Splits made before migration 0015 were not recorded.
- **One-off pass** at the first start after migration 0015 (and on demand, admin): merges groups in
  which every work matches every other. The work edited by hand survives, else the one with the most
  of cover, provider match and description. Left alone: split, edited by hand on both sides, or a
  user's two reviews with different text (a merge would delete one).
- **Merging** (also by hand) now moves folder and reading-list entries, folder covers and the split
  records too, which deleting the old work used to drop. A user keeps the merged book hidden only if
  they had hidden both.
