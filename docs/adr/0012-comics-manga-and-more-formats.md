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

## Implementation notes (2026-12-20, server)

### RAR: the `rars` crate, not `unrar`
RAR is the one format with no good decoder in the usual places, so it was evaluated on its own:

| Option | Licence | Build | Verdict |
|---|---|---|---|
| `unrar` / `unrar_sys` 0.5.8 (FFI to RARLAB's C++ source) | crate MIT/Apache-2.0, bundled C++ under the **unRAR licence** | needs a C++ compiler: **`g++` is not in the dev container, nor in `rust:1-slim-bookworm`** (Dockerfile would need `apt-get install g++`), plus `unsafe` FFI, a C++ parser of hostile files inside the server process | rejected |
| `rars` 0.13.5 (pure Rust) | Apache-2.0 | plain `cargo`, no C | **chosen** |
| `rar-reader` 0.1.0, `rar-rs`, `rar` (nom), `rar-codec` | BSD-2 / Apache-2.0 | pure Rust | `rar-reader` is read-only and brand new; the others had less to show. Revisit if `rars` disappoints |

The unRAR licence allows extracting but forbids using the source to make a RAR-compatible
*compressor*; moreader only reads, so that would have been fine, but it is not an OSI licence and
moreader is MIT, which is a second reason to prefer a pure Rust, Apache-2.0 crate.

`rars` is used with `default-features = false`: sequential parsing and decoding only, no writer,
no encryption (a password-protected RAR is refused with that reason), no recovery records, no
threads. It has limit options moreader sets: header count and bytes at parse time, a per-member
and a total output ceiling, a dictionary size ceiling (256 MiB). **Caveat, honestly:** the crate
describes itself as started as an agentic experiment that "could use more testing at volume". The
RAR files in moreader's tests are written by `rars` itself (its `write` feature, dev-dependency
only), so they prove the plumbing, the limits and the cache, not compatibility with WinRAR's
output. `scanner/tests/real_comics.rs` (ignored; `MOREADER_TEST_COMICS=<folder>`) is the check to
run against real `.cbr` files before trusting it with a library. If it fails on real files, the
fallback is the `unrar` crate plus `g++` in the Dockerfile, with the licence trade-off above.

### Other crates
`zip` (cbz, fb2.zip; deflate and deflate64), `tar` (cbt), `sevenz-rust2` (cb7; LZMA/LZMA2/COPY/BCJ
and deflate; no bzip2/ppmd, which need C), `mobi` (MOBI headers only), `roxmltree` (ComicInfo and
the FB2 title page; DTDs refused), `encoding_rs` (windows-1251 FB2). All pure Rust, all permissive.
**No new C or C++ dependency**: the Dockerfile is unchanged.

### Limits (`scanner::limits`)
Entries per archive 20 000; pages per comic 10 000; one page at most 128 MiB (judged by the bytes
produced, not the size the archive declares); declared total at most 16 GiB; zip-bomb check:
declared total above 256 MiB and more than 200 times the file size is refused; `ComicInfo.xml`
1 MiB; FB2 64 MiB (only `<description>` is parsed as XML); 7z reader 256 MiB. Parsers run behind
`catch_panic`.

### Reading the pages
- Page `index` is **0-based** in the URL and in `pages[].index` (also OPDS-PSE's `{pageNumber}`);
  the progress locator's `page` is **1-based** (`0` = not started) so that `percent = page/pages`
  and the last page is 100%. `PUT .../progress` for a comic needs
  `{"type":"comic","page":n,"pages":count}` and refuses a page past the item's real page count.
- zip and tar: the one entry is read out of the file per request. 7z and RAR (usually solid):
  the first request decodes the whole archive into `<config>/cache/pages/<file id>-<hash of the
  fingerprint>/` (atomic writes, one extraction at a time per archive), later ones read the
  files. Resized pages (`width=` or OPDS `maxWidth=`; JPEG, never enlarged, 1 to 4096) are cached
  in the same folder. The cache is bounded by `MOREADER_PAGE_CACHE_MB` (default 2048): past it
  the least recently used folders are deleted, never one used in the last minute.
- A folder of images is listed and read file by file; every file is opened with the same
  path-confinement check as book files.
- `ETag` is derived from the file's fingerprint, the page and the width, so a replaced archive
  never serves a stale page. Pages are `private, max-age=86400`.

**Changed 2026-12-21** (memory budget, ADR 0018): one page is at most **32 MiB** (was 128). A page
is scaled only if decoding it fits the budget, else the original is sent. Only one solid archive is
extracted at a time on the whole server, and it may not unpack to more than `MOREADER_PAGE_CACHE_MB`
(`422 comic_too_large`); older folders of the cache are deleted first to make room.

### Folders of images
A leaf folder (no subfolders) with at least two images and nothing else except `ComicInfo.xml`,
`Thumbs.db` and hidden files is one comic. Its single "file" row has the folder as its path and
the fingerprint `v2:dir:{count}-{hash}` (names and sizes of the pages and the ends of the first
and last one, not the folder's name), so renaming or moving the folder keeps progress and
ratings. A folder is not offered for download.

### Grouping and names
Fields come from `ComicInfo.xml`, then the file name, then the folders, one field at a time
(`scanner::comic::metadata`). The folder names the series only for a file that has a number but no
series of its own (`Chapter 3.cbz`) or is a special (`Omake.cbz`), so two series sharing a folder
stay two. A bare trailing number is guessed from its width: three or more digits is a chapter
(`Chainsaw Man 097`), one or two a volume (`Akira 01`); ComicInfo overrides the guess. A `(2016)`
before the number stays in the series name (`Batman (2016)` is not `Batman (2011)`). The work title
is `Series - Vol. 1 Ch. 3`; ComicInfo's own title becomes the subtitle. `series_index` is the
volume, else the chapter, so the OPDS series feeds keep their order. All rules, with examples, are
unit tests in `scanner/src/comicname.rs`.

### Database
Migration 0007 rebuilds `items` and `libraries` (CHECKs cannot be widened in place; same procedure
and tests as 0002) and adds `works.volume_number`, `chapter_number`, `reading_direction`,
`age_rating`, `genres`, `tags`. Genres and tags are JSON arrays like `locked_fields`: they are only
shown, never joined or counted, and a table each would add joins to every work load.

### Matching
Comics are left out of the background metadata matcher (`db::matching::pending_works`): the book
providers would rename a manga volume after a novel. A person can still match one by hand.

### MOBI, AZW3, FB2
MOBI/AZW/AZW3/KF8: title, authors, publisher, description (tags stripped), ISBN, ASIN, subjects as
genres, language and the cover (EXTH 201 relative to the first image record). A file whose PalmDOC
header says the text is encrypted is a DRM file: the item is created, flagged `needs_review` with
reason `DrmProtected` and no cover, and a scan error says so. FB2 and `.fb2.zip`: title, authors,
translators, annotation, genres, `<sequence>` as the series, publisher, ISBN, date, language and
the `<coverpage>` binary; the XML declaration's encoding is honoured. Kindle KFX and Topaz
files are not read.
