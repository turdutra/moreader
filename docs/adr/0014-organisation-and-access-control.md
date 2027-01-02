
## Amendment (2027-01-01): imported books (ADR 0039, slice 6)
A book of a Goodreads or StoryGraph file that is found nowhere becomes a gone work with no items,
`works.gone_at` set and `works.imported_by` the importer. It never had a file, so "the library
restriction to the remembered libraries" has nothing to remember. The rules:

- **Who sees it:** its importer, and nobody else, admins included (`gone_cond` requires
  `imported_by IS NULL OR imported_by = viewer`, whatever rows are on it). As every gone work it is
  in no catalogue and is reached through the routes about the viewer's own data. The routes that
  change a book answer an admin 404 for it as well (2027-01-02): it is not edited, given a cover,
  looked up at a provider or merged, which would have made it everybody's.
- **Library limit:** none applies to the importer. It holds only what they uploaded, and no file of
  any library, so there is nothing a restriction could protect.
- **Age limit:** nobody rated it, so it counts as unrated. A user who may not see unrated books is
  told so by the preview and such books are not imported; a limit set later hides those already there.
- **Two users, one book:** each gets a work of their own. Lines are only matched against works the
  importer may see (their catalogue, then their own gone works), so nothing tells them who else has
  a book. Author rows are shared only with authors the importer can already see; otherwise they get
  a key of the user's own (`\x01<user>:<name>`), which no scan and no other import takes over. No
  series row is made.
- **A file never joins it.** `link::find_by_identifiers` and `find_same_book` leave imported works
  out, so the text of a CSV file never becomes the title or authors of a catalogue book. The scan
  makes the book from the file as always; after the scan `db::imports::join_arrived` looks for the
  imported works of each user in **that user's** catalogue (the same matching as the import). Where
  exactly one book is it, their reads and review move there (what is there wins). A book in a library
  they may not use, or above their age limit, is not a candidate; if access is granted later, the
  next scan joins them. The imported work stays behind with nothing live on it: phones hear of the
  deleted review under its id, and the id is not given to another book.
- **Purge and "Merge duplicate books":** neither touches them (they have no items and are `gone_at`;
  `delete_without_items` leaves gone works).
- **Search, OPDS, KOReader, metadata providers, suggestions:** catalogue rules (`work_cond`) leave
  gone works out, so none of these shows them, and no provider is asked about them.
- **"Similar" and "For you":** ratings imported onto books of the library teach them like ratings
  given by hand, for the same user. A book that is not in the library is no starting point (as every
  gone book), but one its user read is not suggested to them again.
- **Sync:** reads and reviews travel in the changes feed as all of theirs do (`kept_row_cond`).

### Matching and what is written
ISBN first (10 and 13 equal), then title and author as `db::link` compares them (comics by ISBN
only). Two books it could be are neither: it is treated as not found. Nothing is overwritten: a live
rating or review wins; a read that ended on the same day (or in the same month, when one side knows
no more) is the same read; an undated one is not added beside one of its kind; "reading" and "want"
are not added beside an open read, "want" beside any. A date of only a year counts as unknown. Shelves
become the user's **private** top-level folders, for books of the library only.

An import marks the rows it writes (`reads.import_id`, `reviews.import_id`; triggers take the mark
away when a row is changed). Taking it back within 30 days deletes, as a person would, the rows that
still have the mark, the folder entries that were not touched since, and the folders it made that are
untouched and empty.
