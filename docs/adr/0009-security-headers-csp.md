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
`default-src` for the whole app.

## Rejected
- `script-src 'self' 'unsafe-inline'`: makes the CSP useless against injected scripts.
- Nonces: need a dynamic page; the app is static and the nonce would be reused on every load.
- A server-only CSP with a hard-coded script hash: breaks whenever SvelteKit's bootstrap changes.
