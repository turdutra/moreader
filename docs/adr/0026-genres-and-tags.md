# 0026: Genres and tags from the metadata providers

Status: accepted (2026-12-22), not built yet

## Context
Works have `genres` and `tags`, and the filter language knows both, but only files fill them (comics, MOBI, FB2). All
providers send something: Hardcover genres, moods, tags and content warnings; Open Library many uneven subjects, plus
places and times; Google Books broad categories; Audnexus Audible's genres. Arthur wants to filter by genre.

## Decision
- **Genres are a short fixed list** (about 40) of slugs in `domain` (`fantasy`, `historical-fiction`, `biography`, ...),
  each with a name in the shared i18n catalog (`genre.<slug>`), in English and Brazilian Portuguese. `works.genres`
  holds slugs only.
- **Mapping** in `domain` (no IO): provider and file genres, subjects and categories go through a table of folded names
  and patterns in English and Portuguese to slugs. "Fiction" alone maps to nothing. At most 5 genres per work: those
  named by the better source first (Hardcover, Audnexus, file, Open Library, Google Books).
- **Tags** keep what is useful and isn't a genre ("Trojan War", "Ancient Greece"): cleaned of library codes, duplicates
  after folding and shelf words, at most 15. Content warnings are not imported.
- **Order:** a user's edit (locked field) always wins, then providers, then the file.
- **Existing works** are filled once in the background, from the stored provider records where they have the data, else
  by asking again slowly within the providers' limits; it survives restarts and doesn't use up match attempts.
- **API:** `GET /api/v1/genres` lists the slugs in use with counts, under the same access rules and filters as the works
  list. Account settings (ADR 0025) gain `library_filter`, a bounded object: `formats`, `genres`, `statuses`,
  `libraries`, `languages`, `show_hidden`, `needs_review`; null means no default.
- **Statistics** gain books finished per genre.

## Rejected
- Showing the providers' subjects as they are: codes, other languages and near-duplicates ("Fiction, historical,
  general").
- Letting users invent genres: tags are for that.
