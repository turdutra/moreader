# moreader web client

TypeScript + SvelteKit, built as a static single-page app (ADR 0001) and embedded in the Rust
server binary (`server/crates/webui`). There is no Node.js at runtime.

Needs **Node 24 or later (npm 11)**. CI and the Dockerfile use Node 24: npm 10 (Node 22) rejects
the peer dependency ranges of SvelteKit 3, so `npm ci` fails there.

## Scripts

Run them from this folder, or use the `just` recipes from the repository root.

| Script                  | What                                                                              |
| ----------------------- | --------------------------------------------------------------------------------- |
| `npm run dev`           | Dev server on :5173, proxies `/api` and `/healthz` to the server from `just dev`  |
| `npm run build`         | Static build into `build/` (`just web-build`); the server embeds it when compiled |
| `npm run check`         | `svelte-kit sync` and `svelte-check` (type check)                                 |
| `npm run lint`          | `prettier --check` and `eslint`                                                   |
| `npm run format`        | `prettier --write`                                                                |
| `npm test`              | `vitest run`                                                                      |
| `npm run gen:api`       | Regenerate the API types (below)                                                  |
| `npm run gen:api:check` | Fail if the generated API types are stale (part of `just lint`)                   |
| `npx playwright test`   | Browser smoke test; run it with `just web-e2e`                                    |

## Browser smoke test (`just web-e2e`)

Playwright drives Chromium against the real server binary with the embedded web client
(`e2e/smoke.spec.ts`): log in, 5 covers in the grid, search, the library filter, an audiobook with a
`Range` request (206), the organisation features of ADR 0014 (hide and unhide, folders and
subfolders, multi-select, reading order, move and delete, a filter saved as a smart folder, comic
bookmarks, a second user limited to one library and to "Teen", no send-to-e-reader without SMTP),
every action of the book page (buttons, menus and dialogs) as the admin and as a user, who gets no
admin section in the gear, settings, admin, log out. It fails on any console error, which includes Content-Security-Policy
violations (a step that provokes an error on purpose, such as the 404 of a book a user may not see,
says which one it expects). It is **not** part of `just test`; CI runs it as the separate
`e2e` job after the `server` job.

- Once: `just fixtures` (the public domain books) and `just web-e2e-install` (downloads Chromium
  into `~/.cache/ms-playwright`, or into `$PLAYWRIGHT_BROWSERS_PATH`; on a fresh Linux machine use
  `npx playwright install --with-deps chromium` in this folder, which needs root for the system
  libraries).
- `e2e/global-setup.ts` starts the server on a free port with a temp config folder, an admin from
  the environment and a temp copy of `fixtures/library` (timestamps kept: the scanner skips files
  younger than a few seconds), and waits for the startup scan through the scan-status API.
  `E2E_KEEP_TMP=1` keeps the temp folder (with `server.log`) after the run.
- `@playwright/test` is pinned exactly: a Playwright update changes the Chromium it downloads.

## Structure

- `src/routes/`: `/` the Library (ADR 0023 and 0034: `?view=` Books or Folders, series as cards among the books, with the Continue
  row and format chips), `/series/[id]` (series detail, ADR 0012), `/folders/[id]` (the tree of my
  folders, a folder's books, reading lists, smart folders; ADR 0014), `/journal` (timeline, stats,
  reviews; `?read=<id>&edit=1` opens one entry), `/journal/clippings[/<id>]`, `/works/[id]`,
  `/read/[itemId]` (EPUB, MOBI, AZW3, FB2, PDF and comic readers; `?clipping=<id>` opens at it),
  `/settings`, `/admin`, `/login`, `/setup`. `/history`, `/stats`, `/series` and `/folders` redirect.
- `src/lib/journal/` and `src/lib/library/`: the pure, tested parts of the Journal, Clippings and
  the Library views (URL state, grouping, crop maths, chip filters); `journal/saved.svelte.ts` is
  the one place a clipping is saved and `ClipToast.svelte` says so.
- `src/lib/api/`: the API layer. `client.ts` builds the one typed client (openapi-fetch with the
  generated schema): it always sends the session cookie and `X-Requested-With: moreader`, turns
  errors into `ApiError` (`status`, `code`, `message`, `retryAfter`) and calls the unauthorized
  handler on a 401. The other files are small typed wrappers (`auth`, `works`, `libraries`, `admin`, `info`).
- `src/lib/session.svelte.ts`: who is signed in (`/info` + `/auth/me`). The root layout reads it and
  redirects (`guardRedirect` in `src/lib/url.ts`): no users -> `/setup`, not signed in -> `/login`
  (with `?next=`), `/admin` only for admins. A 401 anywhere clears the user, so the layout sends
  the visitor to `/login`.
- `src/styles/`: the design tokens (`tokens.css`: colours for light and dark, type, radii, spacing,
  shadows, motion) and `fonts.css` (self-hosted fonts in `static/fonts`). `src/app.css` has the base
  styles. Components use the tokens, never raw colours (a test enforces it). The identity, the
  contrast checks and how to change a colour are in `../docs/brand/BRAND.md`.
- `src/lib/theme.ts` and `theme.svelte.ts`: the light/dark/system choice (localStorage, `data-theme`
  on `<html>`, no inline script); the picker is in Settings.
- `src/lib/components/`: small shared components. `src/lib/format.ts`, `src/lib/url.ts`: pure helpers.
  `MiniPlayer.svelte` is mounted once in the root layout (see below); `EpubReader.svelte` and
  `PdfReader.svelte` fill the screen on `/read/[itemId]`; so does `ComicReader.svelte` (with
  `ComicWebtoon.svelte` and `ComicThumbs.svelte`). `EpubReader` also opens MOBI/AZW3/FB2: foliate-js
  reads them, `epub.ts` only passes the right file name and type (`bookFileHint`).
- `src/lib/api/comics.ts`: the API of ADR 0012 (pages, series, the new work fields) through the typed
  client; its types are aliases of the generated schema.
- `src/lib/api/organise.ts`: the API of ADR 0014 (hiding, folders, the filter language, comic
  bookmarks, e-reader addresses and sending, per-user access), also aliases of the generated schema
  and calls through the typed client. The works list with `filter`, `sort` and `include_hidden` is
  `listWorks` in `works.ts`. `organisationSupported(info)` (the `features` that `/info` carries) gates
  the pages that need these endpoints, `ageRatings(info)` gives the canonical rating names the age
  limit and filter selects offer.
- `src/lib/organise/`: the pure, tested parts of it: `filter.ts` (the filter builder's model, the JSON
  the server takes, reading it back, checks before a request, `?filter=` in the library URL),
  `tree.ts` (folder tree, move checks, the tree widget's keys), `reorder.ts`, `hidden.ts`,
  `bookmarks.ts`, `access.ts`, `send.ts`; `folders.svelte.ts` holds the folder list the tree, the
  "Add to folder" dialog and the filter builder share.
- `src/lib/reader/`: reading. `locator.ts` (Readium Locators), `saveQueue.ts` + `progressSaver.ts`
  (debounced, retried, flushed on `pagehide`), `settings.ts`, `pageActions.ts`, `pdfMath.ts` are
  pure and tested; `comic.ts` (spreads, RTL, swipes, zoom, image widths, preloading, webtoon scroll
  maths, per-series settings, the `{type: "comic", page, pages}` locator) and `route.ts` (which
  reader opens which item kind) too. `epub.ts` (the only importer of foliate-js) and `pdf.ts` (the only importer of
  pdfjs-dist) are thin engines behind small interfaces.
- Admin → Dictionaries: `components/DictionariesAdmin.svelte`, `api/dictionaries.ts`,
  `dictionary/admin.ts` (the job is polled once a second while it runs).
- Reader 2 (ADR 0020). `src/lib/api/reader2.ts`: annotations, dictionaries and translation, with
  hand-written types until they are in `openapi.json` (`TODO(openapi)`); `reader2Supported(info)`
  hides all of it on an older server. `src/lib/annotations/` (order, locators, the store),
  `src/lib/dictionary/` (lookup state, target language), `src/lib/search/` and `src/lib/speech/`
  (results, sentence queue) are pure and tested; `reader/textAnchor.ts` finds a quoted passage
  again (highlights without a CFI, and every PDF highlight), `reader/tools.svelte.ts` is what the
  ebook and PDF readers share. Search and read aloud run in the browser only. The highlight colours
  are the `--highlight-*` tokens of `styles/tokens.css`.
- `src/lib/player/`: the audio player. `timeline.ts`, `sleepTimer.ts`, `listening.ts` are pure and
  tested; `player.svelte.ts` owns the one `<audio>` element, the Media Session and the saving.
- `src/vendor/foliate-js/`: vendored EPUB renderer at a pinned commit, not edited by hand (its
  README says how to update it). Ignored by eslint, prettier and svelte-check.
- `static/pdfjs/` (git-ignored) is filled by `scripts/copy-pdfjs.mjs` before `dev` and `build`.
- Never use `{@html}` (book text is untrusted); the CSP forbids inline scripts and handlers.
- Component tests render with `svelte/server` (no DOM needed), see `components.test.ts`.

## API types

`src/lib/api/schema.d.ts` is generated from `../openapi.json` (itself generated from the server
code) by `scripts/gen-api.mjs`. Never edit it by hand: change the server, then run `just openapi`,
which regenerates `openapi.json` and this file.

## Why `"prepare": "svelte-kit sync || true"`

`npm ci` / `npm install` run `prepare` automatically. `svelte-kit sync` writes `.svelte-kit/`
(generated types and `tsconfig`), which the editor and `svelte-check` need, so it should run right
after the install. The `|| true` is deliberate: `prepare` also runs in situations where the sync
cannot work yet (for example a Docker layer that has `package.json` but not the sources, or a
partial checkout), and a failing `prepare` would fail the whole install. A broken sync is not lost:
`npm run check` and `npm run build` run it again and fail loudly. `package.json` cannot hold a
comment, so the reason is here.

## Content-Security-Policy

`vite.config.ts` sets `kit.csp` (mode `hash`): the build writes the policy into `build/index.html`
as a `<meta>` tag with the hash of SvelteKit's inline bootstrap script, so no `'unsafe-inline'` is
needed for scripts. The server adds the other security headers. See ADR 0009. Do not add other
inline scripts; load code from files. The EPUB reader needs `frame-src blob:`, `font-src` and
`style-src` with `blob:` (ADR 0009, amendment): never add `blob:` to `script-src`, that is what
keeps scripts inside books from running.
