# 0030: Deleting books, with a trash

Status: accepted (2026-12-28). Changes ADR 0004 ("the library stays read-only"): it still does, except for this.

## Context
A book could only be deleted by hand on the NAS; moreader then took it for missing and forgot it after 30 days. Arthur
wants to delete books from moreader. The danger is the reason for the old rule: a bug, a mistake or a stolen admin
session must not be able to destroy a library that took years to collect.

## Decision
- **Off by default, per library.** An admin turns on "Allow deleting books" (`libraries.allow_delete`). It is refused
  when the server cannot write to the folder, so the real switch is the mount: `compose.yaml` keeps `:ro`, and only
  who edits it can make deleting possible. While it is off the server changes nothing in the folder, its trash included.
- **Admins only.** There is no permission for other users (it could come later, like the one of ADR 0022).
- **A trash.** A deleted file moves to `.moreader-trash/<entry>/<its old path>` in the folder of its library. That is a
  rename: immediate, and no space is needed. After **30 days** the daily clean-up deletes it; until then it can be
  restored, or deleted for good at once to free the space.
- **One format or the whole book.** The unit is the item (a book in one format). The question before deleting names the
  files and their size, and says that the book goes for every user.
- **What people wrote stays.** In the trash a book is in no catalogue, for admins neither, and to its readers it looks
  like a gone book (ADR 0023): reads, review and clippings stay in the Journal. Restoring brings everything back,
  positions and highlights included, since the rows were never deleted. When it is deleted for good the rules of ADR
  0023 apply: positions, highlights and listening time go; reads, reviews and clippings stay.
- **No bulk delete** in this version: "Select all" can mean 10,000 books (ADR 0028).

The server still never edits, renames or sorts files. Deleting through the trash is the only exception, and
`ingest::trash` is the only code that does it.

## How it is kept safe
- Only files in the database, one by one, and only if size and time are those the last scan saw; else "scan first".
  Folders are only removed inside the trash, when empty. The folder a book was in stays, with whatever else is in it.
- A comic that is a folder of loose images cannot be deleted: that would be deleting a folder.
- Paths are walked from the library's folder through real folders only: no `..`, no symlink. A book that is itself a
  symlink loses the link, never the target.
- Files are renamed, never copied, and never over an existing file. A file on another file system (a dataset mounted
  inside the library) is refused.
- All files of a request move, or none.
- The database says "in the trash" before a file moves there, and forgets an entry after its files are back or deleted.
- A deletion that stopped half way (the server died between two files of an audiobook) is put back by the daily
  clean-up, not finished: an entry with a file that never left its place, or whose book a scan found again without one
  of its files, is not deleted for good (`409 partly_in_library`).
- Nothing of this runs beside a scan: a request waits 5 seconds, then answers `409 scan_running`.
- If the library's folder is empty or not there (not mounted), its trash is not emptied. If none of the files of an entry
  can be found (the library was pointed at another folder), the entry stays, unless an admin deletes that very one.

## In the database (migration 0023)
- `items.trashed_at`. `missing_since` is set with it, so what already copes with missing files copes with these.
- `trash_entries` and `trash_files`: what was deleted, by whom, when, from where.
- `deleted_items`: the ids of items that are gone for good, with their library and age rating, for the question above.
  An id is never given to another item: a phone would take that one for its copy.
- `db::access`: `item_cond` and `work_cond` leave out what is in the trash. Queries about what a user did (positions in
  the changes feed, clippings, statistics) use `kept_item_cond`, which does not.
- A file that a scan finds again (the same content, anywhere in the library) takes its item out of the trash. The copy
  in the trash is then only a file.

## API
- `PATCH /api/v1/libraries/{id}` `{allow_delete}`; `409 library_not_writable` or `library_unavailable`.
- `GET /api/v1/works/{id}`: every item has `deletable`.
- `POST /api/v1/trash` `{item_ids}` (1 to 100, all or none) -> the new entries.
- `GET /api/v1/trash` -> `{entries, total_size}`; an entry has its files, `size`, `deleted_at`, `deleted_by`,
  `expires_at` and `can_change` (the library still allows it).
- `POST /api/v1/trash/{id}/restore` -> `{work_id, item_id}`; `409 path_taken` when another file is there now.
- `DELETE /api/v1/trash/{id}` and `DELETE /api/v1/trash` (everything): for good, now.
- `POST /api/v1/items/deleted` `{item_ids}` (at most 500, any user) -> `{item_ids}`: those that were deleted, or were
  missing for 30 days, and that the user could see otherwise. An item they may not see is left out, like one that never
  existed.

## Clients
- Book page, gear or ⋮ menu: "Delete…", when an item is `deletable`. With several formats the dialog asks which.
- A Trash page among the admin tools: title, format, library, size, who and when, days left; Restore, Delete for good,
  Empty trash. The last two ask first.
- The switch is in the library's settings on the web's Admin page.
- Deleting needs a connection.
- **Copies on phones** (Arthur, 2026-12-28), on every phone, also the one that deleted the book:
  - A book somebody **downloaded** (tapped Download) becomes a book from the phone (ADR 0024): it stays under "On this
    phone", with its position, highlights and bookmarks, on this phone only.
  - A **temporary copy** (here only because the book was opened) goes.
  - Clippings are not copied: they stay in the Journal on the server.
  - When the server has the book again (restored), the phone book is linked back to it, as ADR 0024 links any.
  - A book its user may **not see any more** is removed from the phone as before (ADR 0015). Both answer 404, so the app
    asks `POST /api/v1/items/deleted`. With an older server, without that route, copies are removed as before.

## Known limits
- The empty folder of a deleted book stays in the library.
- A device that signs in or starts over while a book is in the trash learns its folder entries again only when it next
  reads them in full.
- Restoring an older copy of the database leaves files in `.moreader-trash` that no entry knows. They are never deleted.
- Whoever can sign in as an admin can delete for good. Snapshots of the dataset are the protection against that.
