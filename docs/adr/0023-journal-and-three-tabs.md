# 0023: Journal (Diário) and a three-tab layout

Status: accepted (2026-12-21). Server built (see "API"); web and Android not yet.

## Context
Reviews are private (ADR 0006 amendment), yet the book page shows them in its body next to the
publisher's description, where they read like part of the blurb. History (every read with its dates)
and Stats are two web pages and do not exist in the Android app. The app has four tabs (Library,
Series, Folders, Downloads) and the web menu has Library, Series, Folders, History, Stats (+ Admin).

## Decision
**Three places, the same on web and Android** (Downloads is app-only):

| Tab | Content |
|---|---|
| Library / Biblioteca | books, series and folders, switched by a segmented button **Books · Series · Folders** |
| Journal / Diário | reading now, the timeline of reads with reviews, and the stats |
| Downloads | what is on this phone and the space it takes (the offline screen) |

### Journal
- From top to bottom: a stats strip for the chosen year (books finished, hours listened, pages,
  average rating, optional reading goal) that expands in place into the full charts; "Reading
  now" with progress; the timeline of finished and abandoned reads grouped by month, newest first.
- A timeline entry: cover, title, start and end dates, the user's stars, the first lines of the
  review (expand to read, pencil to edit in place, "Write a review" when there is none), and the
  user's highlights of that book collapsed underneath ("Quotes").
- Filters: year, status, "with review only", search within the journal.
- A book read twice appears twice (every read is an entry). **One review per book** (as today,
  ADR 0006): it is shown on the book's newest read entry.
- A review for a book with no read yet (read before moreader): "Write a review" asks "When did you
  read it?" (month and year, or "I don't remember", which files it under "Earlier" at the bottom)
  and creates a finished read for it.
- Ideas accepted for later in the same area: reading goal, year in review card, export of the
  journal as Markdown.

### Book page ↔ Journal
- The book page's personal part is one line: stars + the first words of the review + "→". It opens
  the Journal scrolled to that book's entry, highlighted and expanded.
- "Write a review" on the book page opens the Journal at that entry with the editor open; after
  saving, the book page shows the line above; Back returns to the book page.
- Every entry has an address (web `/journal?read=<id>` and `&edit=1`; the app uses the same
  values in its navigation), so a link, a reload or the book page always lands on the exact entry.

### Library: Books · Series · Folders
(Replaced by "Books · Folders": [ADR 0034](0034-books-and-series-in-one-list.md).)
- Rows: search (placeholder follows the view) + account button; the segmented view switch; the
  filter chips. The chips row hides while scrolling down and returns when scrolling up.
- Chips filter **books**; each view applies them to its content: Books shows matching books;
  Series shows series with at least one matching volume ("3 of 7 as audiobook") and filters inside;
  Folders keeps every folder listed with its count of matching books (0 = greyed, not removed) and
  filters inside. Smart folders show their own rules as locked chips before the user's extra ones.
- View, chips and search are remembered per view while the app runs; after a restart only the last
  view is restored. On the web the URL carries them (`?view=series&kind=audio&q=`).

## Consequences
- History and Stats pages become the Journal (old web URLs redirect to it).
- The Android bottom bar has three destinations; Series and Folders move into Library.
- Built after the pt-BR translation (all new text in both languages) and the identify work merge,
  because all three touch the same navigation code.

## Amendment (2026-12-21): Clippings / Recortes
Arthur wants to keep favourite quotes, manga panels and audiobook moments, and to jump from the
Journal back to the exact place. Highlighting did not say that it saves anything, and only text could
be highlighted.

- **Clippings** (pt-BR **Recortes**) are what the Journal keeps. Kinds, each with an optional note:
  - **Quote**: selected text (EPUB, MOBI, FB2, text PDFs): "Save as clipping" in the selection popup.
  - **Region**: a free-crop rectangle of a page (comics, manga, scanned PDFs, images in books):
    long-press the page, a crop frame (whole page by default), drag, Save. No automatic panel
    detection.
  - **Page**: the whole page of a visual book ("Save page" in the reader menu).
  - **Moment**: an audiobook position (time + an adjustable span of context, default 30 s).
- Each clipping stores its exact place (text locator; page + normalised rectangle; time) and has its
  own address. Tapping it in the Journal opens the reader there (the quote scrolled into view and
  flashed, the region outlined, the moment playing); Back returns to the same clipping.
- After saving: "Saved to your Journal · View". The reader menu shows "N clippings in this book".
- In the Journal: a "Clippings (N)" strip under each book's entry, and a **Clippings** view (next to
  the timeline) with all clippings across books: filter by kind and book, search. The Markdown export
  includes quotes, moments as timestamps and regions/pages by page number (image files next to
  the Markdown are a later step).
- **Highlights are only highlights**: coloured markup in the text with an optional note, listed in the
  reader's own annotations panel, and **never** shown in the Journal or counted as clippings. Existing
  highlights stay highlights; a highlight offers "Save as clipping" to copy it into one.
- Not now: sharing clippings as image cards.

## API (server, migration 0016)
`openapi.json` has the exact shapes. Every route is the signed-in user's own data; a book, item,
read or clipping the user may not see answers 404 (ADR 0014).

### Clippings
| Route | |
|---|---|
| `POST /api/v1/items/{id}/clippings` | create: `{kind, id?, note?, ...}`; 201, or 200 if it exists already |
| `GET /api/v1/works/{id}/clippings` | one book: `?kind=&q=&limit=&offset=` |
| `GET /api/v1/me/clippings` | all books: `?kind=&work_id=&q=&limit=&offset=` |
| `GET /api/v1/clippings/{id}` | **resolve a link** (`/journal/clippings/<id>`): the clipping, its book and the place |
| `PATCH /api/v1/clippings/{id}` | `{note?, rect? (region), position_s?, span_s? (moment)}` |
| `DELETE /api/v1/clippings/{id}` | 204 |

| kind | items | send | open the reader with |
|---|---|---|---|
| `quote` | EPUB, MOBI, FB2, PDF | `locator` (Readium, `text.highlight` = the words) or `source_highlight_id` | `item_id` + `locator` |
| `region` | comic, PDF | `page_index`, `rect` | comic: `locator`; PDF: `page_index`; outline `rect` |
| `region` | EPUB, MOBI, FB2 (an image) | `locator`, `rect` | `locator` + `rect` |
| `page` | comic, PDF | `page_index` | comic: `locator`; PDF: `page_index` |
| `moment` | audio | `position_s`, `span_s?` (30) | `position_s` |

- `page_index` is **0 for the first page** (as `/items/{id}/pages/{index}`); the comic `locator`
  in answers has the 1-based `page` of progress and bookmarks. `rect` is `{x,y,w,h}` in 0..1 from
  the top left. No image is stored: clients draw a region from the page.
- A moment covers `position_s` to `position_s + span_s`. A client saving what was just heard sends
  `position_s = now - span_s`.
- "Save as clipping" on a highlight: `{kind: "quote", source_highlight_id}`. Saving the same
  highlight twice returns the first clipping. The copy does not change with the highlight.
- `id` is an optional client UUID (offline creation; a retry is harmless, a re-send after a delete
  brings it back). `GET /me/changes` carries `clippings` (with `deleted`).
- `item_id` is **null** when the file was purged (missing for 30 days): the text and note stay in
  the Journal, with nothing to open. The change shows in `/me/changes`. See "Gone books".
- `q` ignores case, accents and punctuation. Limits: quote 4 KiB, note 10 KiB, locator 16 KiB,
  5000 per user and item.

### Journal
- `GET /api/v1/me/journal?year=&status=finished|abandoned&has_review=&q=&limit=&offset=&read=`
  returns `{total, limit, offset, items, reading_now, reviews_without_read, years}`.
  - An item is `{read, date, work, review, has_review, clippings, progress}`. Every finished or
    abandoned read is an entry, newest first by `date` (end, else start, else creation); entries
    with `date: null` are "Earlier", last. Group by month on the client; with
    `read.date_precision = "month"` show no day.
  - `review` is on one entry per book (the newest finished or abandoned read, else the open one);
    `has_review` is on all of them.
  - `read=<id>` (from `/journal?read=<id>`) returns the page that has that read; `offset` in the
    answer says where it starts. 404 if it is not a read of yours.
  - `reading_now`: open reads with status `reading`, with `progress` (`item_id`, `percent`) from
    the most recently saved position. Not filtered.
  - `reviews_without_read`: reviews of books with no read at all (ratings given from the book
    page). Show them under "Earlier"; a `journal-review` gives them a read. Not paged.
  - `q` matches title, author, review text, quotes and notes.
  - Highlights are never here (amendment above); clippings are fetched per book on expand.
- `GET /api/v1/me/journal/summary?year=&tz_offset_minutes=`: the stats strip, with `goal` (the
  numbers of `GET /me/stats`, which stays for the full charts).
- `POST /api/v1/works/{id}/journal-review` `{rating_half_stars?, body?, year?, month?,
  format_hint?}` returns `{read, review}`: "I read this before". Year and month together, or
  neither ("I don't remember"). `409 read_exists` if the book already has a finished or abandoned
  read: then `PUT /works/{id}/review`.
- `GET/PUT /api/v1/me/reading-goals/{year}` `{books}` (null removes it).
- `GET /api/v1/me/journal/export.md?year=`: Markdown, per book its reads, rating, review and
  clippings (regions and pages by page number; images are a later step).

### Library: counts for Series and Folders
The chips filter books, so the Series and Folders views need counts per entry. Both list routes
take the parameters of the works list (`kind`, `filter`, `library_id`, `include_hidden`) and count
with the same conditions, from the same code: what the viewer may see, without gone books, and
without hidden works and libraries unless `include_hidden=true`.
- `GET /api/v1/series`: every entry has `work_count`, `matching_count` ("3 of 7"; equal to
  `work_count` without chips) and `finished_count`. With `kind` or `filter`, only series with a
  match are listed (and counted in `total`). `q` still searches series names.
- `GET /api/v1/collections?counts=true` (implied by `kind`, `filter` or `library_id`): every folder,
  smart ones included, has `work_count`, `matching_count` and `finished_count`; all folders stay
  listed, with 0 where nothing matches. A normal folder counts its own works, not its
  subfolders'. Without counts the answer is as before (`work_count` includes hidden works and is
  null for smart folders). Opening a normal folder shows its hidden works, so pass
  `include_hidden=true` for counts that agree with its contents.
- Cost, measured at 10,000 books for a restricted user (optimised SQLite): about 85 ms per pass
  over the series (a page takes two, for the rows and the total), one grouped query of about 50 ms
  for 20 folders, and about 20 ms per smart folder (one scan of the books for every 50 of them).

### Gone books
The purge of files missing for 30 days never deletes a book somebody has a read, a review or a
clipping of (ADR 0014, amendment): it stays without files, in no catalogue, and only those people
see it, from their Journal (entries with `work.gone = true`, reads, review, clippings, export,
cover). Do not link such an entry to a book page.

A file for it again makes it an ordinary book, with its history:
- by the same ISBN or ASIN (a book that still has files comes first), or by a merge;
- by title and author, under the rules of ADR 0006: one match only, recorded splits respected,
  and the same audience rule, judged by the libraries its last files were in. Books that still
  have files are looked at first; a gone one only when none of them matches. The purge remembers
  the kinds of the files (`gone_work_kinds`, migration 0018), so comics still never link and the
  volume and ISBN rules still apply within one format. Books gone before migration 0018 have no
  kinds recorded and are not joined by title.
- If all of its libraries have been deleted since, it joins by title only a library that no user
  is limited to.

The admin's "Merge duplicate books" pass leaves gone books alone, so a copy that was added as a
book of its own before this stays separate.

Library ids can be given out again, so deleting a library also forgets what gone books and
clippings without a file remember of it (they are then visible to unrestricted users only).

### Reads with an inexact date
`ReadInfo.date_precision` is `day` (default), `month` (`finished_on` is the 1st) or `unknown`
(finished, both dates null). Changing the status or `finished_on` of such a read makes it `day`,
unless `PATCH /reads/{id}` says `date_precision` itself (`day`, `month` or `unknown`); send `day`
to make a month read exact on the very day it is stored as. A month read takes a `started_on` on
any day up to the end of its month.
Reads of unknown date sort as the oldest, belong to no year and are **not counted in statistics**
(also not in "all time"); month reads count in their month.

## Amendment (2026-12-22): clippings belong to a book; one filter button
Arthur after the first look at v0.1.7. This replaces the separate Clippings view and the chips row above.

**Clippings live in the book's Journal card.**
- No Clippings view, tab or switch any more, on web and app. The Journal is one list of books.
- Saving a clipping makes the book appear in the Journal, also without a read or a review: a card dated by its
  newest clipping, without a reading status. When the book gets a read, its clippings are on the newest read's card.
- Every card of a book with clippings shows a row "12 clippings" with up to three small previews. Tapping it opens
  **that book's clippings** (web `/journal/works/<work_id>/clippings`), newest first or in book order, with the notes,
  edit, delete, "Open in book" and a kind filter. The book page's line and the reader's "N clippings in this book"
  open the same page.
- A link to one clipping opens that page at the clipping. `/journal/clippings` redirects to `/journal`,
  `/journal/clippings/<id>` to the clipping on its book's page.
- Searching the Journal also searches quotes and notes, and says which clipping matched.
- Phone-only books (ADR 0024) get the same card and page.

**One Filter button in Library** instead of the chips row, next to Books · Series · Folders.
- It opens a sheet (dialog on the web) with: Format (several), Genre (several, with counts), Reading status (not
  started, reading, finished, abandoned), Library, Language, "On this phone" (app only), Show hidden, and Needs review
  for those who may identify. Within a group any choice matches, between groups all must.
  (Amendment of 2026-12-29) The order is by how often a choice changes: On this phone, Reading status (reading first),
  Format, Genre, Language, Library, then Show hidden and Needs review. Of the genres the 8 with most books and the ticked
  ones are listed, the others after "Show all". The line of active filters names them in the same order.
- Buttons: **Apply**, **Make default**, **Clear**. Apply uses the choice until the app or page is closed. Make default
  applies it and saves it to the account, so that opening Library starts with it on every device. "On this phone" is
  the exception: its default stays on that device.
- The button shows how many filters are on. While any is on, one thin line names them ("EPUB, Fantasy · Clear"); when
  they differ from the default it also offers "Back to default". So books never go missing without a visible reason.
- Search works within the filter; an empty result offers "Search without filters".
- The same filter applies to Series and Folders (counts, and the books inside), as the chips did.

**Also decided on 2026-12-22**
- **Sorting.** A Sort button next to Filter, on web and app: Title, Author, Recently added, Recently read, Year
  published, Series, My rating; choosing the active one again reverses it. Books without the value come last in both
  directions. Series sorts by name, recently added or recently read; folders keep their own order. The choice holds
  until the app or page is closed.
- **Default sorting** is an account setting of its own (`library_sort`), independent of the default filter. It is set
  from the Sort menu ("Use as default") or in the settings, where a **Library** section shows the default sorting
  (changeable there) and the default filter (named, with Change and Remove). In the app this section is reached from
  the account menu.
- **The gear** of a book page is at the top right, on web and app.
- **The reading goal** is visible and settable on the Journal's collapsed statistics card; it counts distinct books.

### API (amendment of 2026-12-22)
- `GET /api/v1/me/journal?include_clipped=true` (always send it; without it the answer is as
  before, for older clients): books with clippings and no read come in `clipped`, a list beside
  `items`, each with `work`, `date` (day of the newest clipping), `clipped_at`, `review`,
  `has_review`, `clippings`, `clipping_previews`, `matched_clipping`, `position`. They have no
  read and no status. `total`, `limit` and `offset` count `items` and `clipped` together; show
  both as one list ordered by `position`. They are left out of `reviews_without_read`. The
  `status` filter leaves them out; `year`, `has_review` and `q` apply to them.
- Every card (`items`, `clipped`, `reading_now`, `reviews_without_read`) has `clippings` (count)
  and `clipping_previews`: up to three, newest first, `{id, kind, text, note, item_id,
  item_kind, page_index, rect, position_s, created_at}`. `text` and `note` are excerpts of at
  most 200 characters.
- With `q`, `matched_clipping` is the newest clipping of the book whose quote or note matches,
  its excerpt taken around the match; null when none does.
- A book's clippings: `GET /api/v1/works/{id}/clippings?sort=newest|book&kind=&q=&limit=&offset=`.
  For a link to one clipping add `clipping=<id>`: the answer is the page that has it, and
  `offset` says where that page starts.

### API (sorting)
- `GET /api/v1/works?sort=`: `title` (default, A to Z), `author` (name of the first author, A to
  Z), `added` (newest first), `published` (newest year first), `series`, `rating` (yours, best
  first), `last_read` (yours, latest first). `-` in front reverses any of them. Books without the
  value come last in both directions; ties are by title (A to Z), then id. Titles and names are
  compared without case and accents. The same applies to a folder's works.
- `author` goes by surname: the first credit with the role `author`, filed as
  `domain::author::author_sort` says ("Miller, Madeline", "Assis, Machado de", "Le Guin, Ursula
  K."), or as the file says (EPUB `file-as`, kept when it differs from the name). Stored per
  author (migration 0020) and on the work, indexed. `WorkSummary.author_sort` is that name; to
  sort the same offline, compare it lower-cased, without accents and with punctuation as spaces.
  A library read before this has derived names only: `file-as` is picked up from files that are
  new or changed.
- `GET /api/v1/series?sort=`: `name` (default), `added` (a book added last first), `last_read`
  (yours, latest first), with `-`.
- To sort offline, `WorkSummary` has `author_sort`, `added_at`, `published_year`, `last_read_at`,
  `my_rating_half_stars`, `authors` and `series.index`.
- `AccountSettings.library_sort`: one of the works sorts, or null (by title). PATCH it with the
  value or `null`; a bad value is 400 `invalid_sort`. It is also in the changes feed.


## Amendment (2026-12-22, v0.2.0): Library, Journal, Menu
App only (the web has no downloads and keeps its account menu). The bottom bar is **Library · Journal · Menu**.
This replaces the Downloads tab and the account button.

**Library.** Downloaded books are read from here. The place of the old account button holds an "On this phone"
toggle: one tap shows only what is on the phone, a second tap shows everything. It is the filter's "On this phone",
not a second state, so the line of active filters names it and "Make default" still works. Offline the banner keeps
offering it.

**Menu.** One plain list, with the user and the server as a label on top: Downloads and storage, Library settings,
Languages, Libraries, Appearance, Check for updates, Sign out. Each row keeps the conditions it had in the account
menu. "Downloads and storage" says its state in a second line ("3 downloading", "2 failed", or the space used), and
the Menu tab has a dot while a download has failed or an app update is waiting.

**Downloads and storage** is one page, without a gear:
1. the space used, and the reason when something blocks downloads;
2. running, waiting and failed downloads with Cancel and Retry (nothing when there are none);
3. "Books on this phone (12)", which opens the list that was the Downloads tab: sort (also by size), remove, a phone
   book's own actions, and the menu (check for changes, remove finished, remove all);
4. the download settings, in place.

Adding books from the phone stays in Library. Everything here works offline: no row or page waits for the server.

## Amendment (2026-12-22, v0.2.0): a note on every clipping, clippings of a series
**A note for every kind.** Saving a quote, a page or a moment asks for an optional note, as saving a region does: a
small sheet (dialog on the web) with what is being saved (the words, the page, the time and its span), a note field,
Save and Cancel. The keyboard does not open by itself, so Save stays one tap away. A moment keeps the time at which
its button was pressed, however long the note takes, and the audio goes on. A note being written is never lost by
rotation, a refused save or a tap outside.

**Clippings of a series.** A Journal card stays one per volume, because dates, rating and review belong to a volume.
The clippings page of a book in a series gets the switch **This book · Whole series**. Whole series shows the clippings
of all volumes the user may see, under a heading per volume, in reading order, with the same search, kinds and
actions. Comics and manga open on Whole series, other books on This book; a link to one clipping opens where that
clipping is. The switch is not shown when no other volume has clippings.

- API: `GET /api/v1/series/{id}/clippings?kind=&q=&limit=&offset=&clipping=` with the answer of
  `GET /api/v1/works/{id}/clippings`, each clipping with its `work`, volumes in reading order and in a volume in book
  order. Access as everywhere: 404 for a series the user may not see, nothing of a volume they may not see. A gone
  volume's clippings are included.
- The app does this from what is stored on the phone, also offline.

## Amendment (2026-12-22, after v0.2.0): "On this phone" is only a filter
The toggle beside the search field is gone (Arthur did not want the button there). "On this phone" is a chip in the
Filter sheet; the line of active filters names it, and the offline line still offers it.

## Amendment (2026-12-29): Continue is what is read now
The Continue row listed up to 12 books that were begun, however long ago. Books that nobody goes on with piled up there. It lists
those read in the last 14 days, and always the 3 latest, so that it is not empty after a holiday. The server decides
(`GET /api/v1/continue`), so every client shows the same. The others are found with the Filter: Status, Reading. Their places
are kept as before.

## Amendment (2027-01-02): one card for a series and for a book in Continue
Every started file had a card: volumes that were left at the credits (97%) stayed for two weeks, and an ebook and its audiobook were two
(Arthur). The server still decides (`GET /api/v1/continue`); the 14 days and the 3 latest stay as they are.
- **A series has one card: the volume read last.** So reading it again from the start is followed too. When that volume is finished
  (99%, or "Finished" chosen after it was last read) the card is the volume after it, `next`: "Next" in place of a percentage. Without one
  the series leaves the row. Two volumes read side by side show only the later; the other is on the series page, and "Just look" opens an
  old volume without taking the card.
- **"Next" opens at the beginning** when the place in it is of an earlier reading, that is when other volumes were read since; else where they
  were. The clients give the reader the moment the volume before was finished (`since`): a place up to then does not count. A reload, or an app
  that Android ended, so finds what was read after it.
- **A book has one card**, of the format used last; a round button on the cover opens the other, shown when that was used in the last 14
  days too (`other`). When both were saved within a minute ("Listen" on the page) the card is the ebook's.
- "Did not finish" takes a book out of the row, also without a next volume.
- **The book page has a button to read and one to listen**, each with its own place, when the book has both. The one used last stands out.
  The other formats, "Just look" and the offers of ADR 0040 stay behind the ▾ of the first.
