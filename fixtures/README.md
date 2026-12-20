# Test fixtures

Public domain books and audiobooks used by the integration tests. **Never add copyrighted files.**

`just fixtures` downloads them into `fixtures/library/` (git-ignored, about 10 MB):

| Path | Source | What it tests |
|------|--------|---------------|
| `pg11.epub` | Gutenberg #11 (Alice in Wonderland) | Loose file with a meaningless name |
| `Mary Shelley/Frankenstein.epub` | Gutenberg #84 | Book in an author folder |
| `Poe - The Raven.epub` | Gutenberg #17192 | `Author - Title` file name |
| `The Raven and The Philosophy of Composition/*.mp3` | LibriVox | Audiobook split into MP3 tracks, with a gap (tracks 00 and 02) |
| `the_raven_librivox.m4b` | LibriVox | Loose single-file audiobook; same work as the EPUB above (ADR 0006) |

One more download, kept out of `fixtures/library/` so the library tests keep their counts (ADR 0012):

| Path | Source | What it tests |
|------|--------|---------------|
| `fixtures/formats/pg17192.mobi` | Gutenberg #17192 (The Raven) | A real MOBI: title, author, language and cover from the EXTH header (`scanner/tests/fixtures.rs`) |

`just test` does not download anything: run `just fixtures` first (CI does). The scanner's
integration test (`server/crates/scanner/tests/fixtures.rs`) fails with a message saying so when
`fixtures/library/` is missing.

Generated in the tests, not downloaded (Gutenberg does not offer PDFs):

| What | Made by | What it tests |
|------|---------|---------------|
| Tiny PDF with Info title/author and 7 empty pages | `lopdf`, in `scanner/tests/fixtures.rs` | PDF metadata and page count, a second library root |
| Minimal EPUB 2/3 files, silent MP3s with ID3 tags, broken files | helpers in `scanner/src/testutil.rs` | Grouping, companion files, error handling, in temp dirs |
| Comic archives (`.cbz`, `.cbt`, `.cb7`, `.cbr`, solid or not), folders of images, `ComicInfo.xml` | `scanner::testutil` (`write_zip`, `write_tar`, `write_7z`, `write_rar`), tiny PNGs | Pages in natural order, covers, caps, series grouping, the page API and OPDS-PSE |
| Minimal MOBI/AZW files (with EXTH records, a cover, a DRM flag) | `scanner::testutil::write_mobi` | MOBI metadata, DRM detection |
| FB2 and `.fb2.zip` (UTF-8 and windows-1251) | written by hand in the tests | FictionBook title page, cover, encodings |

No comic or RAR file is checked in: nothing public-domain with a clear licence was at hand that is
smaller than the code that makes one. The RAR files of the tests are written by the same `rars`
crate that reads them (`rars` with its `write` feature, a dev-dependency only), so they prove the
plumbing and the limits, not compatibility with archives made by WinRAR. To try real ones, point
the ignored test at a folder: `MOREADER_TEST_COMICS=/path/to/comics cargo test -p scanner --test
real_comics -- --ignored`.
