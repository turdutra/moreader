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

`just test` does not download anything: run `just fixtures` first (CI does). The scanner's
integration test (`server/crates/scanner/tests/fixtures.rs`) fails with a message saying so when
`fixtures/library/` is missing.

Generated in the tests, not downloaded (Gutenberg does not offer PDFs):

| What | Made by | What it tests |
|------|---------|---------------|
| Tiny PDF with Info title/author and 7 empty pages | `lopdf`, in `scanner/tests/fixtures.rs` | PDF metadata and page count, a second library root |
| Minimal EPUB 2/3 files, silent MP3s with ID3 tags, broken files | helpers in `scanner/src/testutil.rs` | Grouping, companion files, error handling, in temp dirs |
