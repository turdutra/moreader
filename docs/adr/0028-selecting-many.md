# 0028: Selecting many books and series

Status: accepted (2026-12-22, v0.2.0)

## Context
Arthur wants to search, select everything found, and hide it or put it in a folder, for books and for whole series.
The web can select books, but "Select all" takes only the loaded page, and series cannot be selected. The app has no
selection.

## Decision
- **A ⋮ menu at the end of the search row** of Library, in Books and in Series. Nothing selected: "Select" and
  "Select all (37)". With a selection: "Add to folder…", "Hide from my library", "Unhide" (when a selected book is
  hidden), "Select all (37)" and "Clear selection". In the app "Add books from this phone" moves into it too.
- **Selecting by hand.** Web: a tick box at the top left of every cover, shown on hover and focus, and always while
  something is selected or on a touch screen. App: a long press selects; after that a tap selects or deselects, and
  Back ends the selection. On both, opening a book works as before while nothing is selected.
- **While selecting**, a line shows "12 selected" with ✕. The search field and the filter stay usable and the selection
  stays when they change, so several searches can be collected. It ends with ✕, after an action that worked, or on
  leaving the Library or switching between Books and Series.
- **Select all means everything that matches** the search and filter, also what is not loaded yet, not only what is on
  screen. It adds to the selection.
- **A series means all its volumes the user may see**, also those the filter leaves out: "Add to folder" puts them in
  reading order. Volumes that arrive later are not hidden or added by themselves. The dialog says the number of books.
- **Hiding** more than one book asks first ("Hide 37 books from your library?") and afterwards offers **Undo**, which
  unhides exactly the books that this action hid.
- A selection is at most 10,000 books. Books that exist only on the phone cannot be hidden or put in a folder: they
  are left out and the message says how many.
- The app does all this offline with the books it knows, and sends it later in batches, not one request per book.

## API
All under the access rules (ADR 0014).

- `GET /api/v1/works/ids`: the parameters of `GET /api/v1/works` without `limit` and `offset`, in the same order ->
  `{total, ids}`. At most 10,000 ids; `total` says how many match.
- `GET /api/v1/series/ids`: the same for `GET /api/v1/series`.
- `POST /api/v1/series/works` `{series_ids}` (at most 500) -> `{ids}`: the works of these series, series by series in
  reading order, hidden ones left out unless `include_hidden: true`. A series the user may not see is 404.
- `POST /api/v1/me/hidden` `{work_ids}` (at most 500, as before) answers `{hidden, work_ids}`; the new `work_ids` are
  those newly hidden, for Undo.
- `POST /api/v1/me/hidden/remove` `{work_ids}` (at most 500) -> `{shown}`. Works that are not hidden are ignored.
- `POST /api/v1/collections/{id}/works` as before (at most 500 per request).
