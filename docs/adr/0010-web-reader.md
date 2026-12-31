# 0010: Web reader: foliate-js for EPUB, PDF.js for PDF, one audio element for audiobooks

Status: accepted (2026-12-20)

## Decision
- **EPUB**: [foliate-js](https://github.com/johnfactotum/foliate-js) (MIT), copied into
  `web/src/vendor/foliate-js` at a pinned commit (its README, `COMMIT`, `update.sh`). The files are
  unmodified. Only `web/src/lib/reader/epub.ts` imports them; the page talks to a small `EpubEngine`
  interface (open, restore, next/prev, goTo, apply settings, relocate/action events), so the engine
  can be replaced.
- **PDF**: `pdfjs-dist` from npm, one page on a canvas (`web/src/lib/reader/pdf.ts`). The worker
  is bundled by Vite and served from our origin; character maps, standard fonts, wasm decoders and
  ICC profiles are copied to `/pdfjs/` by `scripts/copy-pdfjs.mjs` (no CDN).
- **Audio**: one `<audio>` element owned by a module (`web/src/lib/player/player.svelte.ts`), shown
  by a mini player in the root layout, so playback survives navigation. A multi-file audiobook is
  one timeline; positions are saved every ~15 s and when playback pauses or the page closes. Lock
  screen controls use the Media Session API.
- **Positions** are Readium Locators for books (`href`, `locations.progression`,
  `totalProgression`, `position`, plus `cfi`) and `{file_id, position_s, offset_s, total_s}` for
  audio. The server stores them as opaque JSON with a percent, per user and item (ADR 0006).
  `PUT /items/{id}/progress` is last-write-wins by the client's `updated_at`; an older write gets
  `409` with the stored row, so an offline client can sync later and nothing newer is lost.

## Why foliate-js (and not the Readium ts-toolkit)
| | foliate-js | Readium ts-toolkit |
|--|--|--|
| Drop-in EPUB view | yes: `<foliate-view>` with paginated and scrolled modes, TOC, progress, CFI, search, TTS, overlays for highlights | navigator packages, still moving, more glue |
| Locator model | CFI + fraction; mapped to a Readium Locator in `locator.ts` | native, same as the Android app |
| Dependencies | none (zip.js, fflate are bundled in the repo) | several npm packages |
| Releases | none: pin a commit; API "may break at any time" | versioned |
| Security | no script support; needs a CSP (done, ADR 0009) | similar |
| Formats | EPUB, MOBI/AZW3, FB2, CBZ | EPUB, webpub, audio manifests |

The deciding points were that it works as a view without a build step of its own, that it already
does page and scroll modes with restore-by-CFI, and that PLAN.md already named it. The Locator
fit with Android is solved at our layer: we always write `href` + `progression` +
`totalProgression` next to the CFI, and restore from the CFI first, then from the chapter and
`progression`, then from `totalProgression` (what the Android app writes). If foliate-js is
abandoned or breaks, swap `epub.ts` for a Readium-based engine without changing the page, the
storage or the server.

## Consequences
- The vendored folder is excluded from eslint, prettier and svelte-check; a hand-written
  `view.d.ts` types the few things we use. Updating is `update.sh <sha>` plus a manual check.
- The CSP changed for the EPUB reader: ADR 0009, amendment of 2026-12-20.
- Fixed-layout EPUBs open, but font size, margins and themes do not apply to them.
- PDF has no text layer yet (no selection, no search); a page is one canvas. Highlights, search
  in the book and dictionary lookups (F10-F13) come later and will need a text layer or foliate's
  overlays.
- Position saving is a plain debounce in the page (`SaveQueue`, tested): offline reading keeps the
  latest position in memory and retries until the tab closes. A persistent outbox for the whole
  offline story is the Android app's job (phase 7).

## Rejected
- PDF through foliate-js's experimental PDF adapter: it ships its own 6 MB PDF.js build and a
  proof-of-concept renderer.
- Rendering EPUB sections ourselves with `srcdoc`: foliate-js already solved pagination and
  restoring positions.
- A separate `<audio>` per page: playback would stop on navigation.

## Amendment (2026-12-31): notes open in place, and a jump has a way back
Both ideas come from Sanguine (github.com/OmarGoubail/sanguine, MIT); no code was taken.

**Notes.** The page hid footnotes, endnotes and other notes (`epubCss`) and nothing showed them: pressing the number led to
hidden text and moved the saved place. Now a link says where it leads before anything moves (`EpubEngine.onLink`), and
`reader/notes.ts` decides whether that is a note:

- the book says so (`epub:type` or `role`, on the link or on the note), or
- the link looks like a reference (raised, `[3]`, `*`) **and** leads forwards to a paragraph of at most 1,500 characters. A link
  backwards is the way back from a note.

The note is shown as plain text in a popup of the app: the book's markup stays in its sandboxed frame (ADR 0009). "Go to the note"
goes to its place. Only `aside` footnotes are still hidden; endnotes and other notes stay on their page, where a chapter of notes would
otherwise be empty.

**The way back.** Contents, links, the slider, search and highlights count as reading there, as before: the place is saved. But the
place the reader came from is kept (`reader/returnPoint.svelte.ts`) and offered in the bottom bar, also after turning pages, until it is
used or the book is closed. Jumping again without turning a page keeps the first place. This is not a visit (ADR 0023), which does not
move the saved place and ends with a page turn. PDF has it too; comics and audio do not.

A report of the same page again (foliate sends one when a link gets the focus) no longer saves anything.
