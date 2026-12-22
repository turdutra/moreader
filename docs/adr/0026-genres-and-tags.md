# 0026: Genres and tags from the metadata providers

Status: accepted (2026-12-22)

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

## Rather no genre than a wrong one (review of 2026-12-22)
- A source that says fiction loses its nonfiction genres, and the other way round; with both,
  the true crime label wins, else the majority. `true-crime` also removes humor, romance and
  mystery.
- Open Library's subject lists are ranked by how many subjects say a genre and how specific it is;
  at most 3, and on a long list a genre said by few of them is dropped.
- `comics` only for comics. A lone "History" or "Historical" is not a historical novel. In
  Portuguese "romance" means novel. Poetry is not literary fiction.
- `domain/tests/quality.rs` holds the real subjects of 52 books with the acceptable genres,
  written before the tuning: at least 85 % of the books with a genre lead with an acceptable one,
  at most 5 % have a wrong one.
- The mapping has a version (a hash of its tables and `RULES_REVISION`): after a change the
  stored lists are computed again at start; locked ones stay. A change of the rules that does not
  touch a table needs `RULES_REVISION` raised.

## API
The contract is `openapi.json`; this is what a client needs to know.

- **Slugs** (44, `domain::genre::GENRES`), each with a name `genre.<slug>` in the catalog:
  fantasy, science-fiction, dystopian, horror, mystery, thriller, crime, romance,
  historical-fiction, literary-fiction, classics, adventure, war, western, humor, short-stories,
  poetry, drama, mythology, young-adult, children, comics, biography, history, true-crime,
  politics, society, philosophy, psychology, religion, science, mathematics, technology,
  business, self-help, health, art, music, travel, cooking, nature, sports, essays, education.
  Show an unknown slug as it is.
- `WorkDetail.genres` and `SeriesDetail.genres` hold slugs. Summaries (`WorkSummary`: works
  list, folders; `SeriesWork`; `ReadWork`: journal, history, clippings) carry `genres` and
  `language` too, so that a client can apply the same filter to what it only listed. A change of
  either moves the work's `updated_at`.
- `GET /api/v1/genres` -> `{items: [{slug, count}]}` and `GET /api/v1/facets` ->
  `{genres, formats: [{kind, count}], languages: [{code, count}]}`. Both take `q`, `library_id`,
  `kind`, `filter` and `include_hidden` as the works list does. To count the choices of one group,
  leave that group's condition out of `filter`. Libraries: `GET /api/v1/libraries/summary`.
- **Filtering** (works, series `filter`, folders `filter`, smart folders): the filter language.
  `genre`, `language`, `kind`, `library_id` and `read_status` each take a value or a list (any of
  them); combine groups with `all`. "Not started" is `read_status: ["unread", "want"]`. Show
  hidden is `include_hidden=true`; needs review is `{"match_state": "needs_review"}`. Example:
  `{"all": [{"kind": ["epub","pdf"]}, {"genre": ["fantasy"]}, {"read_status": ["unread","want"]}]}`.
- **Default filter:** `AccountSettings.library_filter` (`GET/PATCH /api/v1/me/settings`, also in
  the changes feed): `{formats, genres, statuses, libraries, languages, show_hidden,
  needs_review}` or null. PATCH sends the whole object, or `null` to remove it. At most 100
  values of 40 characters per group. Answers leave out genres that are not on the list,
  libraries you cannot use and, for those who may not identify books, `needs_review`.
- **Statistics:** `ScopeInfo.genres: [{slug, books}]`, most books first.
- **Editing:** `PATCH /api/v1/works/{id}` takes `genres` (slugs, at most 5) and `tags` (at most
  15); both lock like other fields and `unlock` gives them back.

## Amendment (2026-12-22, after v0.2.0): one kind of tag in the app
Genres and tags are one row of equal chips, genres first, on the book page and the series page (`TagChips`). More than
nine are folded behind "+7". A tag that repeats a genre's name is left out. Age rating, language, year and reading
direction are a line of text. A tap on a genre filters the Library; the other tags do nothing in the app yet.
