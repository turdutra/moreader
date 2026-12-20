# foliate-js (vendored)

[foliate-js](https://github.com/johnfactotum/foliate-js) by John Factotum, MIT licence (`LICENSE`).
It renders EPUB (and MOBI, FB2, CBZ) in the browser. It has no npm release and says its API can
change at any time, so the files are copied here at a **pinned commit**:

    78914aef4466eb960965702401634c2cb348e9b1   2026-05-01   "Use original hrefs for external links
                                                            and add isExternal in fb2.js (#129)"

The same SHA is in `COMMIT`. ADR 0010 explains why foliate-js was chosen.

## What is here, and what is not

- Here: the library modules (`view.js`, `epub.js`, `epubcfi.js`, `paginator.js`, `fixed-layout.js`,
  `overlayer.js`, `progress.js`, `search.js`, `text-walker.js`, `tts.js`, and the other formats
  `view.js` can load) and the two bundled helpers `vendor/zip.js` and `vendor/fflate.js`. They are
  **unmodified**.
- Not here: foliate's demo reader (`reader.js`, `reader.html`, `ui/`), its tests and its bundled
  PDF.js (6 MB; PDFs are read with `pdfjs-dist` from npm instead, see `src/lib/reader/pdf.ts`).
- `vendor/pdfjs/pdf.mjs` is **our** empty stub: foliate's `pdf.js` imports a file that is not here.
  It is never executed (nothing opens a PDF through foliate).
- The folder is ignored by eslint, prettier and svelte-check (`eslint.config.js`, `.prettierignore`).

## Rules

- Do not edit these files. Change behaviour in `src/lib/reader/epub.ts`, the only module that
  imports from here (the rest of the app talks to its small `EpubEngine` interface, so the engine
  can be swapped).
- EPUB books may contain scripts. foliate-js renders sections in `blob:` iframes of our own origin
  and cannot sandbox them (its README, "Security"), so **the page's CSP must block scripts**
  (`script-src 'self'`, no `blob:`; ADR 0009). `epub.ts` additionally refuses script resources and
  strips `<script>` elements and `on*` attributes from every section before it is shown.

## Updating

    cd web/src/vendor/foliate-js
    ./update.sh                # re-vendor the pinned commit: `git diff` must stay empty
    ./update.sh <new-sha>      # try a newer commit

Then run `npm run check`, `npm test`, `just web-build`, open an EPUB in the reader (paginated and
scrolled, restore a position) and update the SHA and date in this file.
