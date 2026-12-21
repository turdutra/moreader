# 0020: Reader 2: annotations, search in book, read aloud, dictionary and translation

Status: accepted (2026-12-21)

## Context
PLAN.md v1 features still missing after phase 7: F10 read aloud, F11 highlights/notes/audiobook
bookmarks/Markdown export, F12 search inside the open book, F13 dictionary and translation (ADR
0007 + its 2026-12-21 amendment). They share positions (Readium Locators, ADR 0010/0013) and the
`annotations` table (ADR 0014), so they are built together.

## Decision

### Annotations (F11)
- `annotations` rows (migration 0008) are used for all kinds:
  - `highlight`: ebook locator (Readium Locator JSON incl. `text.before/highlight/after`),
    `color` one of yellow|green|blue|pink|purple, optional `note` (a highlight with a note is a
    note; there is no separate note-without-highlight in v1).
  - `bookmark`: ebook locator, comic `{type:"comic",page,pages}` (exists), or audio
    `{type:"audio", position_s, file_id?}`.
- API (server agent; existing comic bookmark routes keep working):
  `GET /api/v1/items/{id}/annotations?kind=`, `POST /api/v1/items/{id}/annotations`
  `{kind, locator, color?, note?}`, `PATCH /api/v1/annotations/{id}` `{color?, note?}`,
  `DELETE /api/v1/annotations/{id}`, `GET /api/v1/me/annotations?limit&offset` (all mine, newest
  first, with work title), `GET /api/v1/works/{id}/annotations/export.md` (Markdown: title,
  authors, then per chapter the quotes with notes and dates; audio bookmarks as timestamps).
  Validation: locator JSON <= 16 KiB, highlight text <= 4 KiB, note <= 10 KiB, at most 5000
  annotations per item. Access-checked like every route (ADR 0014); they appear in /me/changes.
- Clients render highlights in the readers (Readium decorations on Android; foliate overlays on
  the web), with a per-book list panel (jump, edit colour/note, delete) and an export button.

### Search in book (F12)
Client-side only, offline: foliate-js search on the web (EPUB/MOBI/FB2; PDF via PDF.js text
search), Readium `SearchService` on Android (EPUB; PDF if supported). Results list with context,
jump to result, highlight the match. No server index.

### Read aloud (F10)
Client-side: the browser's `speechSynthesis` on the web (voice, speed; sentence highlighting via
foliate's TTS support if available), Readium TTS navigator on Android (Android TTS voices) with
the current sentence highlighted, play/pause/skip, speed, and it continues in the background via
a media notification. No server work.

### Dictionary and translation (F13, ADR 0007 + amendment)
- Server builds dictionaries: `moreader dict build --lang <code> --input <kaikki.org JSONL>`
  writes `<config>/dictionaries/<lang>.sqlite` with: lemmas and their senses (part of speech,
  glosses, short examples), inflected forms -> lemma (so "kicked" finds "kick"), multiword
  entries (idioms, phrasal verbs, phrases) indexed by their lemmatised word sequence (so
  "kicked the bucket" finds "kick the bucket"), and translations per target language from
  Wiktionary's translation tables. Size-capped and documented (`just build-dict` downloads the
  kaikki file for a language into a cache dir and builds; nothing is committed). Licence:
  Wiktionary CC BY-SA, attribution shown in the popup.
- API: `GET /api/v1/dictionaries` (installed: lang, size, entry counts, built_at),
  `GET /api/v1/dictionaries/{lang}/file` (the SQLite for Android, ETag),
  `GET /api/v1/dictionaries/{lang}/lookup?q=<selection>&target=<lang>` (web: entries for the
  selection as a phrase first, then per word), `POST /api/v1/translate {text, source, target}`
  (only when `MOREADER_LIBRETRANSLATE_URL` is set; otherwise 404 and `info.features.translate`
  false; text <= 1000 chars; per-user rate limit; outbound only to that URL).
- Android: downloads dictionaries per language in a "Languages" screen, looks up locally;
  translation with ML Kit on-device models downloaded from the same screen (ADR 0007).
- Popup (both clients): opens on selection; shows the phrase entry if any, else word entries,
  plus the translation (Android: ML Kit; web: server translate if available). No whole-sentence
  line. Buttons: Highlight, Copy.

## Implementation notes (2026-12-21, Android)
No decision above is changed; this is what the Android implementation settled.

- **PDF gets bookmarks only.** Readium 3.4.0's `PdfNavigatorFragment` implements neither `SelectableNavigator` nor
  `DecorableNavigator` and extracts no text, so no highlights, search, read aloud or lookup.
- **MOBI/AZW3/FB2 are read aloud** through foliate's `tts.js`: the page cuts blocks into sentences, the app speaks them
  with `TextToSpeech`. It stops if the screen is recreated; EPUB (Readium's TTS navigator) does not.
- **One media session.** `PlaybackService` shows either the audiobook player or the read-aloud one; starting one pauses
  the other. The service now registers its session with `addSession`: nothing in the app connects a controller, so
  Media3 would otherwise show no notification.
- **Amendment to ADR 0013** ("the app talks to the page with JSON it built, never with book text"): a highlight made by
  another client has no CFI, only the words it marked, so those words (and the search words the user types) are sent to
  the foliate page as JSON string literals. They are compared with the chapter's text nodes and never parsed as markup
  or code. Highlights made on Android carry a CFI and no text.
- **Dictionary file:** the schema and lookup rules of `server/crates/dictionary` (`meta.format_version` 1) are mirrored
  by `LocalDictionary`; change both together.

## Consequences
- The web CSP is unchanged (no WebAssembly translation engine in the browser).
- Wiktionary data is large (the English JSONL is gigabytes); building happens on the server or a
  workstation, once per language, not in CI (CI builds a tiny fixture dictionary).
