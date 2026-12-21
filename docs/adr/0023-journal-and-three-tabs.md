# 0023: Journal (Diário) and a three-tab layout

Status: accepted (2026-12-21), not built yet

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
  includes quotes, moments as timestamps and regions/pages as image files next to the Markdown.
- **Highlights are only highlights**: coloured markup in the text with an optional note, listed in the
  reader's own annotations panel, and **never** shown in the Journal or counted as clippings. Existing
  highlights stay highlights; a highlight offers "Save as clipping" to copy it into one.
- Not now: sharing clippings as image cards.
