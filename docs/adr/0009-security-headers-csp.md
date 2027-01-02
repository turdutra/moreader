# 0009: Security headers and Content-Security-Policy

Status: accepted (2026-12-20)

## Context
The server serves the API and the web client (ADR 0001) from one origin, and the web client will
render book content (EPUB, covers, later audio). A cross-site scripting hole there could use the
user's session. Browsers can block most of that if the server says what a page may load.

## Decision
- `webui::with_security_headers` wraps the whole router once (in `main.rs`), so API and web
  responses both get: `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin`,
  `X-Frame-Options: SAMEORIGIN`. A header a handler already set is not overwritten.
- HTML responses also get a `Content-Security-Policy`:
  `default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:;
  style-src 'self' 'unsafe-inline'; script-src 'self'; object-src 'none'; base-uri 'self';
  frame-ancestors 'self'`.
- The static build has one inline script (SvelteKit's bootstrap). `kit.csp` in `vite.config.ts`
  (mode `hash`) puts the same policy in `index.html` as a `<meta>` tag, with the hash of that
  script added to `script-src`. Scripts therefore never need `'unsafe-inline'`.
- If the HTML page already carries a `<meta http-equiv="content-security-policy">`, the server does
  not send its own policy. It sends only `Content-Security-Policy: frame-ancestors 'self'`, because
  browsers ignore `frame-ancestors` in a `<meta>` tag (several policies are enforced together, so
  the page's hashes stay valid). `X-Frame-Options` covers older browsers.
- A test checks the real embedded `index.html`: an inline script without its own `<meta>` policy
  (someone removed `kit.csp`) fails the build instead of giving a blank page.
- `style-src` keeps `'unsafe-inline'`: Svelte and the layout use `style` attributes, and a
  style-injection hole is far less dangerous than a script one.

## Consequences
- Do not add inline `<script>` or `javascript:` URLs to the web client; load code from files.
- No third-party origins (fonts, CDNs, analytics) are allowed. Adding one means changing this ADR.
- `vite dev` serves the same policy; the HMR websocket is same-origin, so it works.

## Revisit: the EPUB reader
Book content is untrusted HTML/JS. The reader (foliate-js or Readium) will probably render each
chapter in a sandboxed iframe fed from a `blob:` or `srcdoc` URL, which needs `frame-src blob:`
(or `child-src`), possibly `worker-src blob:` and a separate, stricter policy for the book frame.
That work must revisit this ADR: write a new ADR for the reader's policy instead of loosening
`default-src` for the whole app. (Done: see the amendment below and ADR 0010.)

## Amendment 2026-12-20: what the web reader loosened (see ADR 0010)
The EPUB reader (foliate-js) shows each chapter in an `<iframe sandbox="allow-same-origin allow-scripts">`
whose `src` is a `blob:` URL, and gives the chapter its images, style sheets and fonts as `blob:`
URLs too. A `blob:` document inherits the CSP of the page that created it, so the page's policy is
also the book's policy. Exactly three directives changed, in `kit.csp` (`web/vite.config.ts`) and
`DEFAULT_CSP` (`webui` crate), and nothing else:

| Directive | Before | Now | Why |
|-----------|--------|-----|-----|
| `frame-src` | (fell back to `default-src 'self'`) | `blob:` | the chapter iframes |
| `font-src` | (fell back to `'self'`) | `'self' data: blob:` | fonts inside the book's CSS (`blob:`) or embedded in it (`data:`) |
| `style-src` | `'self' 'unsafe-inline'` | `'self' 'unsafe-inline' blob:` | the book's style sheets, rewritten to `blob:` URLs |

`script-src` is **unchanged** (`'self'` plus the bootstrap hash): `blob:` is not allowed there, so a
script inside a book (inline, `javascript:` URL, event handler, or a `<script src>` that foliate
turned into a `blob:` URL) is blocked by the browser. This is what foliate-js's own README demands
("use a CSP to block all scripts except `'self'`"): its iframe sandbox cannot do it, because
`allow-scripts` is needed for a WebKit bug and `allow-same-origin` for reading the chapter.
`img-src` and `media-src` already had `blob:` and `data:`. `connect-src`, `worker-src` and the
others still fall back to `default-src 'self'`: the PDF.js worker and its data files are our own
static files (`/_app/immutable/assets/pdf.worker.min.*.mjs`, `/pdfjs/`), and the book is fetched
from `/api/v1/files/{id}/content`; a book cannot make network requests (no remote images, fonts,
style sheets, frames).

Second layer, in code (`web/src/lib/reader/epub.ts`, `sanitize.ts`): script resources of the EPUB
are refused when the book is loaded, and every chapter is stripped of `<script>`, `<iframe>`,
`<embed>`, `<object>`, `<base>`, `meta refresh`, `on*` attributes and `javascript:` URLs before it
is shown. If the CSP were ever weakened by mistake, books still could not run scripts (until both
layers fail), and a test pins that `script-src` never contains `blob:`.

Not decided here: a stricter policy for the book frame alone (the iframe shares the page's origin,
so it cannot have its own CSP header; a `<meta>` CSP injected into each chapter is possible later).

## Amendment 2026-12-20 (security review): the iframe sandbox is not a boundary, the CSP is
The chapter iframes of the reader (`<iframe sandbox="allow-same-origin allow-scripts">` on a
same-origin `blob:` URL, above) are **not** a security boundary. A document with both
`allow-same-origin` and `allow-scripts` can reach its parent (`window.parent`, shared origin and
cookies) and remove its own sandbox; the flags are there only because foliate-js needs them to
read the chapter and for a WebKit bug. What really stops a script in a book is this CSP, which the
`blob:` chapter inherits. Consequences, now enforced by tests:

- `script-src` is exactly `'self'` plus `sha256-` hashes of our own inline bootstrap script. It
  must never get `'unsafe-inline'`, `'unsafe-eval'`, `'unsafe-hashes'`, `blob:`, `data:`, a host,
  `https:` or `*`, and `script-src-elem`, `script-src-attr` and `worker-src` follow the same rule
  (`default-src` too, since they fall back to it). Needing one of them for a feature means the
  feature is wrong, or this ADR gets a new decision first; it is not a quick fix.
- Tests: `server/crates/webui/tests/csp_guard.rs` checks `DEFAULT_CSP` and the `<meta>` CSP of the
  real built `index.html`; `web/src/lib/csp.test.ts` checks `kit.csp` in `web/vite.config.ts`.
- The code-level cleaning (`sanitize.ts`) is a second layer only, and fails closed: a chapter that
  does not parse is replaced by a placeholder page. It also removes SVG `<foreignObject>`, `<use>`
  with an external or `data:` target, `<animate>`/`<set>` that change an `href` or an `on*`
  attribute, `<form>`, `formaction`, `<link rel=import|preload|prefetch>`, `<meta http-equiv=refresh>`
  and `<base>`.
- Files of the library are never served as pages or scripts: `content_type_for` is an allow-list
  (EPUB, PDF, audio), and every other type (HTML, XHTML, SVG, JS, XML...) is
  `application/octet-stream` with `Content-Disposition: attachment` and `nosniff`.

## Rejected
- `script-src 'self' 'unsafe-inline'`: makes the CSP useless against injected scripts.
- Nonces: need a dynamic page; the app is static and the nonce would be reused on every load.
- A server-only CSP with a hard-coded script hash: breaks whenever SvelteKit's bootstrap changes.

## Amendment 2027-01-02: fonts of one's own (ADR 0039 slice 7): nothing changed
The chosen font reaches a chapter through `@font-face` with a same-origin URL (`/api/v1/me/fonts/{id}/file`, or a file of the build), which
`font-src 'self'` allows already, also from the `blob:` chapter. The server names the type (`font/ttf`, `font/otf`, `font/woff2`) with
`nosniff`, serves a font only to its owner, and takes only files whose first bytes and table directory are a font's. Pictures shown large are
`blob:` or `data:` in an `<img>` of the app's page, where an SVG runs and loads nothing (`img-src` unchanged).

## Amendment 2027-01-02 (security audit of the website): every format is cleaned
No hole was found in the policy: nothing of a hostile EPUB or MOBI ran, and nothing was fetched from elsewhere. The second layer had gaps, though, which a test
without the policy showed. MOBI, AZW and AZW3 chapters were not cleaned at all (foliate-js sends only the chapters of an EPUB through its `transformTarget`),
nor those of an EPUB with a type such as `text/xml` or `application/xhtml+xml; charset=utf-8`, and a script link of an SVG passed under another prefix than `xlink`.

- `cleanBook` (`sanitize.ts`) is the one place now: it hooks into what each format has (the files of an EPUB or KF8, the serializer of a MOBI, the parse the search reads).
  FB2 needs none: foliate-js builds its pages from a fixed list of elements. A page of the spine is markup **whatever type the book gives it**.
- Links that foliate-js does not see (an SVG's `xlink:href`, an image map) never load in the chapter's frame: web addresses open outside as all others do (`noopener`), the rest does nothing.
- `web/e2e/troubles.spec.ts` opens hostile books twice, with the policy and without it. Both have to hold.
