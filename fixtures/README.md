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

No PDF yet: Gutenberg does not offer PDFs. Phase 1 will generate one in the tests.
