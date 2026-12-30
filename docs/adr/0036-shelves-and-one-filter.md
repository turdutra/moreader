# 0036: Shelves in place of folders, one list of filters, genres that can be corrected

Status: accepted (2026-12-29; the owner asked for it). Server, web client and Android built.

## Context
The Library has "Books · Folders" since ADR 0034. Folders (ADR 0014) are a tree of their own beside the books, and what
people use them for is a mark on a book: "Read next", "For the trip". Genres and tags (ADR 0026) are marks too, but of
another kind: they say what the book **is**, for everyone, and come from the metadata. Both must not look alike. Wrong
genres can only be corrected by an admin on the web. The Filter button lists six file formats, and few readers care
whether a book is an EPUB or a PDF.

## Decision
**The Library is one list.** The Folders view goes; there are no tabs. What it did is in the Filter button and on the
page of a book.

**Shelves** are a reader's own: they name them, put books on them, and nobody else sees them.
- A shelf is a normal folder of ADR 0014 underneath, at the top of the tree. Routes, storage, sync and offline use stay,
  and so does everything people have: no data is converted or deleted.
- An old folder inside another is a shelf with its path as its name ("Fiction / Fantasy"). Renaming it gives it a name
  of its own.
- A reading list is a shelf that keeps an order: filtered by that shelf alone, the Sort button also offers "My order".
- Deleting a shelf never deletes another one: what is directly inside its folder moves to the top first, and nothing is
  deleted if a move fails.
- A saved filter that names a shelf that is gone is not applied without it (that would show more books): the client says
  so and the reader edits or deletes it.
- A smart folder is a **saved filter**. The Filter button lists them above the groups; "Save this filter" makes one.
- The clients no longer offer sharing. A folder that is shared already stays readable by its followers through the API.
- With the Library filtered by one shelf, its ⋮ menu offers "Download all" in the app: the books of that shelf that are
  shown, as a folder's "Download all" did. It needs the server.
- A book's page shows its shelves with "+ Add" (a list to tick, and a field for a new one). Selecting several books
  offers "Add to shelf".

**The Filter button is one list**, without headings that sort the groups by whose they are. In this order: saved filters
(if there are any), Shelves, On this phone (app only), Status, Format, Genre, Tags, Language, Location, then Show hidden
and Needs review.
- **Long groups are folded.** Shelves and Genre show the few used most: those this reader filters by most often on this
  device, then those of most books. "More" opens the rest in place, by name. Tags, Language and Location start closed.
  Opened, Tags shows those of most books and a field to find one. What is ticked is always visible.
- **Format is Ebook, Audiobook or Comic.** EPUB, PDF, MOBI and FB2 are all "Ebook", on cards and in the filter. The
  exact format is named only where a file is chosen: Read with several formats, Download, file details. A stored default
  with some of the ebook formats counts as Ebook.
- **"Library" is called "Location"** there (pt-BR "Local"): the word already names the whole screen. Only the name.

**Genres and tags can be corrected** on the page of a book, in the app and on the web: a pencil beside them opens the
fixed list of genres (at most 5) and the tags (at most 15). It changes the book for everyone, so it is for those who may
identify books (ADR 0022), not only for admins. A correction locks the field, as an edit does today, and "As found" in the
same dialog unlocks it. The page shows the first genres and tags, the others after "+5". A tap on either filters the
Library by it.

**Amended 2026-12-30 (the owner's choice): no row under the search field.** With the switch gone the row held only the
Sort and Filter icons. The Filter button is now at the end of the search field, with its badge (after the ✕ when there is
text). The Sort button is on a line above the books, below Continue, which scrolls with them: "All books", or "Results"
while searching or filtering, and the order in words (with an arrow only when it is turned around). On the web it also says how many books there are
("All books · 10"), which stood beside the search field. The line is also in
"My order" and "On this phone", and is left out where no books are listed. An app on an older server keeps its row.

## Server
- `PATCH /api/v1/works/{id}` with nothing but `genres`, `tags` and `unlock` of these two: for who may identify. Anything
  else stays for admins.
- `tag` in the filter language takes a list, like `genre`; `in_collection` too.
- `GET /api/v1/facets` also answers `tags` (the 50 of most books, or those that contain `tag_q`) and `shelves` (the
  reader's own, with how many of the matching books each has).
- `AccountSettings.library_filter` gains `shelves` and `tags`. A shelf that is gone is left out of the answers.
- `GET /api/v1/library` takes `sort=shelf` with exactly one shelf in the filter: the books of a reading list in its
  order, without series cards.
- `features.shelves` in `GET /api/v1/info`. No migration.

### API notes (built 2026-12-29)
- The `PATCH`: a body with any other field, an `unlock` of another field or nothing at all stays `403
  admin_required` for who is not an admin. A book they cannot see (trash included) is `404`, whatever the body.
- `tag` and `in_collection` take 1 to 50 values. A list with a folder that is gone or cannot be used is
  `400 invalid_filter`, as one missing folder was; a saved smart folder that names it matches nothing there.
- Facets: `tags: [{tag, count}]` (most books first, at most 50, ASCII case ignored; `tag_q` also ignores accents
  and punctuation) and `shelves: [{id, name, parent_id, count}]` (your normal folders by name, 0 included).
- Default filter: `shelves` up to 100 ids and `tags` up to 100 of 60 characters, the longest a tag can be. A
  `PATCH` whose `library_filter` lacks either keeps the stored one, so that an older client does not drop it; `[]`
  drops it and `library_filter: null` everything.
- `sort=shelf` (`-shelf`) takes any normal folder, a reading list or not (then in the order books were added), and
  only one `in_collection` with one id on its own or in the outermost `all`; else `400 invalid_sort`.
- `features.shelves` in `/info` covers all of the above.
- Speed, 20,000 books with 5 to 15 tags, release build, no migration: facets 77 to 105 ms (about 135 ms with a tag
  chosen), a list filtered by a tag 65 to 95 ms, a shelf of 2,000 books in its order 60 to 70 ms.

## Rejected
- **"My tags"**: the word already means something about the book.
- **Headings** ("Yours", "My reading", "The book"): the order and the names say enough.
- **Shelves as tabs above the books**: crowded with more than about four. Pinning a few can be added later.
- **"Path", or real folders as a filter**: series, genres and shelves cover it.

## Consequences
- An app on an older server keeps the Folders view.
- Folders inside folders are no longer shown as a tree. Moving a folder is gone from the clients.
