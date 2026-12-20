# 0012: Comics, manga and more ebook formats (on par with Kavita)

Status: accepted (2026-12-20). Reverses the "comics/manga out of scope" line in PLAN.md.

## Decision
moreader supports the formats people commonly keep, at least what Kavita supports:

| Kind (`items.kind`) | Files | Read with |
|---|---|---|
| `epub` | `.epub` (existing) | foliate-js |
| `pdf` | `.pdf` (existing) | PDF.js |
| `audio` | mp3, m4b, ... (existing) | audio player |
| `comic` | `.cbz`/`.zip`, `.cbr`/`.rar`, `.cb7`/`.7z`, `.cbt`/`.tar`, and a folder of images (jpg, jpeg, png, webp, avif, gif) with no other book files | new comic reader, pages served by the server |
| `mobi` | `.mobi`, `.azw`, `.azw3`, `.kf8` (DRM-free only) | foliate-js |
| `fb2` | `.fb2`, `.fb2.zip` | foliate-js |

Migration `0007` widens the `items.kind` CHECK (table rebuild, like 0002) and adds comic fields.

### Series, volumes, chapters
- Works keep being the unit for ratings/reads (ADR 0006). A comic/manga file is one item of one
  work; the work belongs to a `series` with `series_index` (existing) plus new nullable
  `volume_number REAL`, `chapter_number REAL` on works (a file can be a whole volume, a chapter,
  or a special/one-shot).
- Grouping comes from, in order: ComicInfo.xml inside the archive (`Series`, `Volume`, `Number`,
  `Title`, `Writer`, `Penciller`..., `Summary`, `Manga`, `LanguageISO`, `Year`, `AgeRating`,
  `Genre`, `Tags`), EPUB OPF series, then file and folder names in Kavita's style
  (`Series Name v01 c003`, `Vol.1 Ch.3`, `#003`, `Series - 003`, folder = series). Series without
  any volume/chapter number are specials.
- Reading direction per work: `ltr` (default), `rtl` (ComicInfo `Manga=YesAndRightToLeft`, or set
  by an admin), `webtoon` (vertical scroll; set by an admin or by very tall pages).

### API contract (agents build against this)
- `GET /api/v1/items/{id}/pages` -> `{count, pages: [{index, name, width, height}]}` (natural sort
  of image entries; width/height may be null if unknown without decoding).
- `GET /api/v1/items/{id}/pages/{index}?width=` -> the image bytes (original, or resized to at most
  `width` px wide, cached), correct content type, ETag, private cache. Cookie auth works (img src).
- `GET /api/v1/series?limit&offset&q&library_id` -> series with work counts and a cover;
  `GET /api/v1/series/{id}` -> series detail with its works ordered by volume, chapter, title
  (specials last), each with my read status and progress percent.
- `WorkDetail` gains `volume_number`, `chapter_number`, `reading_direction`, `age_rating`,
  `genres`, `tags`; `ItemInfo.kind` gains `comic`, `mobi`, `fb2`.
- Progress for comics: the existing progress API, locator `{type: "comic", page: n, pages: count}`,
  percent = page/count.
- OPDS: comics get an OPDS Page Streaming Extension link (`pse:count`, `/opds/files/{id}/pages/{n}`)
  so apps like Panels/Chunky can stream pages.

### Libraries
`libraries.kind_hint` gains `comics` (only a hint: the scanner still decides per file).

## Why
Arthur wants parity with Kavita for formats and manga reading. foliate-js already renders MOBI,
AZW3 and FB2, so those cost only server metadata. Comics need server-side page extraction (archives
can be large; the browser should fetch one page at a time).

## Consequences
- RAR needs a native decoder: prefer a pure-Rust or permissively licensed one; the unRAR licence
  allows extraction but not creating RAR files, which is all we need (document the choice).
- The Android app needs its own comic reader (Readium does not do comics).
- Out of scope still: DRM removal, writing to book files, converting formats.
