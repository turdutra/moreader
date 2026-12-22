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

## Implementation notes (2026-12-21, server)
The server side is built. `openapi.json` has the exact shapes; this is what was filled in or
differs from the text above.

### Annotations
- `AnnotationInfo` = `{id, item_id, kind, locator, page, color, note, created_at, updated_at}`
  (the fields of the comic `BookmarkInfo`, so the changes feed did not change shape). The
  highlighted text is in `locator.text.highlight`.
- `POST` also takes an optional client `id` (UUID), for offline clients: `201`, or `200` for a
  retry of the same id (or a second bookmark on the same comic page), `409` if the id is something
  else. Kind `note` is refused (`422`), as is a colour outside the five. A highlight without a
  colour is yellow and its colour cannot be cleared.
- Locators: ebooks need a text `href` (a highlight also `text.highlight`); comics
  `{type:"comic",page,pages}` (the server writes the real `pages`); audio
  `{type:"audio",position_s,file_id?}`, `position_s` from the start of the whole book (as in
  progress), `file_id` checked to belong to the item. Highlights of comics and audiobooks are
  `400 unsupported_item`.
- Limits: locator 16 KiB, highlight 4 KiB, note 10 KiB (bytes); 5000 live annotations per user and
  item, all kinds together (this replaces the 1000 comic bookmarks). The `/bookmarks` routes keep
  their old limits (note 2000 characters, any colour up to 32).
- `GET /items/{id}/annotations` is an array in reading order. `GET /me/annotations` is
  `{total, limit, offset, items}` (limit 100, at most 500); each item adds `work_id`, `work_title`
  and `item_kind`.
- Reading order (lists and export) comes from `locator.locations.totalProgression` (else
  `position`), and chapter headings from `locator.title`: **clients should put both in ebook
  locators**, or the entries are listed by creation time without chapters.
- The export escapes everything, the notes included (they are plain text in the apps), and puts
  web and mail addresses in code spans so that no viewer links them.

### Dictionary file (the contract with the Android app)
`<config>/dictionaries/<lang>.sqlite`, `meta.format_version = "1"`:

| Table | Columns |
|---|---|
| `meta` | `key`, `value`: `format_version`, `lang`, `targets` (JSON array), `built_at` (unix s), `source`, `license`, `attribution`, `entries`, `forms`, `phrases`, `translations` |
| `entries` | `id` INTEGER PK, `word`, `key` (indexed), `pos`, `senses`: JSON `[{"g":[gloss…],"x":[example…]}]`, `x` omitted when empty |
| `forms` | `form`, `entry_id` (PK both) |
| `phrases` | `tokens`, `entry_id` (PK both): the entries whose key has two or more words |
| `translations` | `entry_id`, `lang` (PK both), `words`: JSON array of text |

**Normalising** (keys, forms, phrase tokens and selections alike): Unicode NFC; remove soft
hyphens; `’ ‘ ʼ` become `'`; split at white space, control characters, `–`, `—`, `…`; trim from
each word's ends everything that is not a letter, digit or combining mark; lower-case; join with one
space.

**Lookup** of a selection (at most 200 characters and 12 words) with key `k`:
1. *phrase*: entries with `key = k` (those whose `word` equals the trimmed selection first), then
   the entries of `forms.form = k`; with two or more words also the `phrases` that match word by
   word, where each word may be replaced by a lemma (`key` of an entry of `forms.form = word`,
   single words only) and, for `lang = en`, `my/your/his/its/our/their` by `one's`/`someone's`,
   `her` by those or `someone`, `me/you/him/us/them` by `someone`, `…self/…selves` by `oneself`.
   At most 8 entries.
2. *words* (two or more words): each word's `key` entries, then its `forms` entries, at most 6.

At most 20 senses of an entry are shown (40 are stored). Inflected forms that have no sense of
their own ("kicked") are only in `forms`; other records without a gloss are left out.

### Dictionary API and builder
- `GET /dictionaries`: array of `{lang, size, entries, forms, phrases, translations, targets,
  built_at, source, license, attribution}`.
- `lookup`: `{lang, query, target, phrase: [entry], words: [{word, entries}], license,
  attribution}`, `entry = {word, pos, senses: [{glosses, examples}], translations}`. For one word
  `words` is empty and the word's entries are in `phrase`.
- Without `--targets` a dictionary has no translations. The builder takes the per-language file or
  the all-language raw dump, gzipped or not (kaikki.org calls the per-language files deprecated).
  English with Portuguese is about 200 MB (estimated from a 100 MB sample of the 3.4 GB file).

### Translation
`POST /translate` answers `{translation, source, target, detected_source}`; `source` may be
`auto`. 60 requests a minute per user, 4 at a time in all. Errors: `404 translate_disabled`,
`400 unsupported_language`, `429 rate_limited`, `502 translator_unavailable` / `translate_failed`,
`503 translator_busy` / `server_busy`. The only request the server makes to an address that may be
private is this one, through `matcher::ssrf::ConfiguredEndpoint` (fixed URL, no redirects, no
proxy, capped answer). `GET /info` has `features.translate` (always sent; optional in
`openapi.json`, so clients treat its absence as false).

## Amendment (2026-12-21): installing dictionaries from the web

Downloading gigabytes by hand and running the CLI with `docker exec` was too hard. An admin now
installs, rebuilds and removes dictionaries on the Admin page. The builder, the file format and the
CLI are unchanged.

- **Routes**, admin only, answering **404 to other users** (they are the only admin routes that do
  not answer 403): `GET /api/v1/dictionary-jobs` (languages that can be installed, translation
  languages, the running or last job), `POST` `{lang, targets, source: "download"|"server_file"}`
  (202, `409 job_running`), `DELETE` (cancel), `DELETE /api/v1/dictionaries/{lang}`.
- **One job at a time**, kept in memory like the scan status; the web page polls it. After a restart
  the job is gone, and `.download/` and the builder's temporary files are deleted at startup. No
  resume: start it again.
- **Source:** `https://kaikki.org/dictionary/<Name>/kaikki.org-dictionary-<Name>.jsonl`, for the
  languages listed in `api/src/dictionary_jobs.rs` (the one list). The request asks for gzip:
  kaikki.org keeps a compressed copy of each file (Italian: 77 MB instead of 779 MB), which is stored
  as it comes and unpacked by the builder while reading. The address is fixed, redirects are followed
  only within it, the download is capped at 8 GiB, a minute without data fails it, and there is no
  total timeout. User agent `moreader/<version>`. `MOREADER_DICT_SOURCE_URL` replaces the base
  address, for tests only.
- **Kaikki's per-language files are deprecated** (by kaikki.org). If they go away, the download needs
  to move to the dump of all languages (about 3 GB compressed for any one language).
- **Without internet:** `<config>/dictionaries/import/<lang>.jsonl[.gz]` can be built from the page.
- **Cost:** the file is streamed to disk and read line by line, so memory stays flat (measured below).
  The builder runs on a blocking thread and can be cancelled at any read; its last steps (linking
  forms, compacting) cannot be interrupted, and a cancel then takes effect before the new file
  replaces the old one.
- **Disk:** `/config` also holds the database, so a job always leaves 1 GiB free, or 5% of the
  filesystem if that is more. It asks before (download + a quarter of the uncompressed size, at most
  2 GiB for the build), every 64 MiB of the download and as the build reports, and stops with a
  message when the room is gone.
- **A bad file cannot take the server down** (the build now runs inside it): at most 64 GiB are read,
  decompressed; a line over 8 MiB is skipped (the longest of the English file is 2.1 MB, "water");
  of each list in a record only so many elements are parsed (senses 1,000, translations and forms
  20,000, ...; the most in the English file: 157, 4,047, 114). The worst line built to fit under
  these caps takes 218 MB to build. Not covered: the step that links
  inflected forms to their entries is one SQL statement, and a file made so that very many forms
  point at very many entries of one spelling would make it large and slow.
- **One build per language**, also across processes: `.<lang>.lock` in the dictionaries folder
  (`flock`), so the CLI and the web cannot delete each other's temporary files.

Measured with the release server installing English with Portuguese from kaikki.org (2026-12-21,
a loaded dev machine): 534 MB downloaded, 229 s in all, peak resident memory 151 MB (39 MB idle),
no SQLite temporary files (the container's `/tmp` is a small tmpfs), at most 985 MB on disk,
`/healthz` never slower than 18 ms; the result is 210 MB with 961,146 entries. Not measured inside
the 1 GB container on the NAS.

## Amendment (2026-12-22, v0.2.0): "Look up" and "Translate" are two things
Arthur: the difference between dictionary and translation was not clear, and the selection popup opened the look-up by
itself. On web and app:

- **Two buttons** in the popup of a selection: **Look up** (the dictionary: what a word means) and **Translate** (the
  selected text in the user's language). Selecting text shows only the buttons. **Nothing opens, loads or is sent
  before a button is pressed**, and the next selection starts closed again: the open state is not remembered.
- Pressing a button opens its result under the buttons; pressing it again closes it. One of the two is open at a time.
- A button is there when the feature can work. If only a download is missing (the dictionary or the translation model
  on the phone), its panel says so with a **Download** button right there, and shows the result when the download is
  done. Where it can never work (a book already in the user's language, no translation service on the web) "Translate"
  is left out. Reasons that the user can change (selection too long) are said in the panel.
- **First login** explains both in one line each and offers both: "Translate" with the language (the app downloads its
  model) and "Look up words" with the dictionaries to tick. The Languages screen and the web settings use the same
  names and lines.
- **Look up is for 1 to 3 words** (8 characters in languages written without spaces): with more selected there is only
  "Translate", without a message.
- **Adding a dictionary** (Admin) asks only for the language of the books. English words can also be shown in other
  languages; that is optional, behind "Add languages (optional)", and **none is ticked, Portuguese neither** (Arthur:
  "If I want to add a language I add it"). They can be changed later on the installed dictionary ("Change languages…").
