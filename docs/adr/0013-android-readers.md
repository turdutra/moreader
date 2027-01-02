# 0013: Android ebook readers: Readium for EPUB and PDF, foliate-js in a locked-down WebView for MOBI, AZW3 and FB2

Status: accepted (2026-12-20)

## Decision
- **EPUB and PDF** are read with the **Readium Kotlin toolkit** (3.4.0): `EpubNavigatorFragment` and
  `PdfNavigatorFragment` (PDFium), hosted in Compose (`feature/reader`, `ReadiumReaderHost`).
- **MOBI, AZW3 and FB2** (also a zipped FB2) are read with **foliate-js** in a **WebView**, the same library
  and the same pinned commit as the web client (ADR 0010). Readium cannot open these formats.
- Both sit behind one screen, `BookReader`: the same bars, table of contents, progress slider, settings
  sheet (theme paper/sepia/night, text size, font, line spacing, margins, page or scroll, the book's own
  styles on or off, keep the screen on), tap zones and swipe. The three engines differ only in the hosts.
- Positions are the Readium Locator JSON the web client writes (ADR 0010), see "Positions" below.
- The module is `:feature:reader`. It knows nothing about the server: the app downloads the book and
  passes a local file, a saved position and callbacks.

## Why not one engine for everything
| Option | Verdict |
|--|--|
| Readium for everything | Cannot open MOBI/AZW3/FB2 (ADR 0012 promised them). |
| foliate-js for everything | No native PDF; a WebView for every book is the slow, battery-hungry path PLAN.md avoided; Readium brings text-to-speech, search, decorations and the preferences model that F10 to F13 build on. |
| Convert MOBI/FB2 to EPUB on the server | Out of scope (PLAN.md: "converting formats"), and it would need an extra tool in the image. |

## How Readium gets authenticated bytes
Readium never touches the network. The app downloads the file with its **one `OkHttpClient`** (the
cleartext guard, the bearer token, the user agent; `MoreaderApi.downloadFile`, `BookRepository`) into
`cacheDir/books/<server>/<item>-<file>-<size>.<ext>`, re-checking it with the server's `ETag`
(`If-None-Match`) on every open, and opens that local file with Readium's `FileResourceFactory`.
`StrayNetworkingTest` keeps it that way.

Plugging Readium's HTTP layer into OkHttp (streaming ranges out of the zip) was the alternative. It was
rejected: an EPUB read through many small range requests is slow and fragile on a phone, the offline
downloads of phase 7 need a local file anyway, and the single place where the token, the guard and the
redirect rule live stays `data/net/Http.kt`. The one Readium class that takes an `HttpClient` (the EPUB
parser, which would fetch remote resources a book names by absolute URL) is given `NoNetworkHttpClient`,
which refuses every request. Its default would be a second, unauthenticated stack.

The download uses `client.newBuilder()` of the app's client with the 90 s whole-call limit removed (a
large book on a slow link would hit it). That shares the interceptors and the connection pool; it is not
a second client.

## Security model
Book content is untrusted, as on the web (ADR 0009). The rule is the same: **a book must never run script
with the user's credentials**, and it must not reach the network. Credentials are never in a WebView in
the first place: the token lives in the OkHttp client and the encrypted token store, and no cookie or
header is ever given to a WebView. What a script in a book could still do is call the app's own
JavaScript bridge and talk to the network, so both readers stop scripts and the network.

### Readium (EPUB): verified in the 3.4.0 sources, not assumed
- Readium's EPUB navigator **does not disable book scripts**. It sets `javaScriptEnabled = true`
  (`R2EpubPageFragment`: needed for its own scripts), adds a JavaScript interface named `Android` to every
  page, and injects no Content-Security-Policy. The task description assumed "book scripts off is
  Readium's default"; that is not so.
- What Readium does limit: every request of the WebView goes through its `WebViewServer`
  (`shouldInterceptRequest`) and is answered from the publication or from `https://readium_assets/`, so
  XHR, `fetch` and `<img>` cannot reach the network. A WebSocket is not intercepted by Android's WebView.
- So there are two layers of ours (`MarkupSanitizer`, `ReadiumBook`):
  1. **A sanitizing container.** The publication's container is wrapped in a `TransformingContainer`:
     every HTML, XHTML and SVG page is parsed (jsoup) and stripped of what `web/src/lib/reader/sanitize.ts`
     strips (`script`, `iframe`, `object`, `embed`, `form`, `base`, `foreignObject`, `<meta refresh>`,
     `<link rel=preload|import|...>`, SVG `<use>` to anything but `#id`, `<animate>` of an `href` or `on*`,
     `on*` attributes, `javascript:` URLs, `formaction`, `srcdoc`). It fails closed (a page that cannot be
     parsed, or is over 16 MB, is replaced by a placeholder or refused), and writes UTF-8.
  2. **A policy in the page.** Each (X)HTML page gets a `<meta http-equiv="Content-Security-Policy">` as the
     first child of `<head>`: only Readium's own injected scripts run, nothing can connect (this also closes the
     WebSocket gap) and nothing is loaded from another host. **The policy as first written was wrong and is
     replaced: see "Amendment: the EPUB page policy" at the end.**
  3. `NoNetworkHttpClient` (above), and no JavaScript interface of ours is registered.
- A DRM-protected EPUB is refused (Readium's fallback content protection marks it restricted).
- The sanitizer exists three times (web TypeScript, the page's JavaScript, this Kotlin). `SanitizerParityTest`
  fails when their lists of names differ.

### foliate-js in a WebView (MOBI, AZW3, FB2)
- **Origin and loading.** The page, foliate-js and the book are served from
  `https://appassets.androidplatform.net/` by `WebViewAssetLoader`: `/reader/` (our page, `reader.js`,
  `sanitize.js`, from the APK's assets), `/foliate/` (foliate-js, copied from `web/src/vendor/foliate-js`
  into the APK's assets by the Gradle task `copyFoliate`, only the modules the reader imports; nothing is
  committed twice), and `/book/<random>.<ext>`, the one file of this session, in the app's cache, which
  the page `fetch`es (same origin). No bytes go through a JavaScript bridge. Only `.html`, `.js` and `.css`
  files go out of the asset folders.
- **Nothing else loads.** Every request goes through `BookRequestPolicy.decide` (a pure function, tested):
  only GET/HEAD to that host and those three prefixes, no `..`, no other host, scheme, port or user info;
  `data:` and our own `blob:` are fine. All the rest gets an empty `403`, whatever asked (a remote
  `<img>`, a script that slipped through). `blockNetworkLoads` is on as a second lock.
- **No file or content access**: `allowFileAccess`, `allowContentAccess`, the file-URL flags, DOM storage,
  database, geolocation, multiple windows, `window.open`, mixed content, Safe Browsing network calls and
  caching are off (`ReaderWebView.lockDown`, pinned by a test). Navigation away from the page is refused;
  a tapped web link is offered to the user in a dialog and opened in the browser (http/https only).
- **JavaScript only for our page.** foliate-js is JavaScript, so JavaScript is on, but the page's
  Content-Security-Policy is a **header** on our HTML (the WebView enforces it, and the chapters, which are
  `blob:` frames of the same origin, inherit it): `default-src 'none'; script-src 'self'; ... connect-src
  'self' blob:; worker-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'` (no
  `unsafe-inline`, `unsafe-eval`, `blob:`, `data:` or host in `script-src`; tested). It is the web policy
  (ADR 0009, 0010) made stricter.
- **The sanitizer, as on the web.** `reader.js` refuses script resources and runs `sanitize.js` (a port of
  `sanitize.ts`) over every chapter before foliate shows it.
- **The bridge is one-way and checked.** The page reaches the app with `WebViewCompat.addWebMessageListener`,
  restricted to our origin. That object is injected into every frame of the origin, including the chapters
  (blob frames), so the app **ignores every message that does not come from the main frame**
  (`isMainFrame`), and `FoliateMessages.parse` accepts only the known message shapes. The app talks to the
  page with `evaluateJavascript` on the main frame, with JSON it built, never with book text.
  `addJavascriptInterface` is not used. If the device's WebView has no web-message-listener support the
  book is not opened (an explanation is shown).
- The iframe sandbox of foliate-js is not a boundary (ADR 0009's second amendment): the CSP and the
  request policy are.

### PDF
Rendered natively by PDFium through Readium's adapter: no JavaScript, no WebView, no network. PDF
JavaScript is not executed. Residual risk: a memory-safety bug in PDFium's parser (`PdfiumAndroid` is a
fork, bundled with the app; update with Readium).

## Positions
`href` + `locations.progression` + `locations.totalProgression` (+ `position`), exactly the shape of
`web/src/lib/reader/locator.ts` (ADR 0010). EPUB `href` is the chapter's path inside the zip, **decoded**
(`OEBPS/text/chapter 3.xhtml`; Readium's own URL is percent-encoded, so both are compared decoded);
MOBI/FB2 `href` is the section number as text; PDF is `{href: "pdf", type: "application/pdf",
locations: {position, progression, totalProgression}}` with the page as `position` and
`percent = page / pages`. Android writes a `cfi` only from the foliate WebView (it is what foliate gives
and what the web restores from first); Readium has none, and the web falls back to href + progression,
which is what it was designed for. `BookPosition` is the model, `BookPositionTest`/`ReadiumBookTest` run
locators written by the web's own code through it and back, and tests compare the constants with the
web source so they cannot drift apart silently.

Saving: 5 s after the position stops changing, at most 30 s after the first unsaved change, and at once
when the screen pauses, stops or closes. A `409 stale_progress` (another device wrote later) opens the
dialog "Jump to the newer position from <device>?"; "Stay here" writes our position again dated after
theirs.

## Consequences
- The app is a `FragmentActivity` (Readium's navigators are fragments), installs `SafeFragmentFactory`
  before `super.onCreate` (a restored navigator fragment cannot be re-created by name), and enables core
  library desugaring (Readium's AARs require it).
- The PDF adapter depends on `com.github.marain87:PdfiumAndroid` and `AndroidPdfViewer`, which exist
  **only on JitPack**. `settings.gradle.kts` adds JitPack restricted to that one group, with exact
  versions fixed by Readium 3.4.0's POM. This is a supply-chain dependency worth revisiting when Readium
  publishes its PDF adapter without it.
- APK size grew by Readium, PDFium (native libraries) and foliate-js (about 230 KB of JavaScript).
- The dyslexia-friendly font (OpenDyslexic, shipped with Readium) applies to EPUB only; the WebView reader
  has no copy of it and falls back to sans-serif.
- Downloaded books are cache (re-validated, trimmed to six), not offline downloads; those are phase 7.

## Not verified without a device (see android/README.md)
The CSP `<meta>` in Readium pages (it follows the documented behaviour of Readium's injection point, which
adds its scripts at the end of `<head>`, but only a real WebView proves nothing else Readium needs is
blocked), PDFium rendering, the foliate-js layout (columns, scrolling, RTL, fixed layout) inside the real
WebView, `addWebMessageListener` on the installed WebView version, the `blob:` frames and the CSP together,
and everything about touch (taps, swipe, selection).

## Rejected
- Readium's `readium-navigator-web-*` (Compose-native, experimental) navigators: newer, with less of the
  preferences and decoration surface F10 to F13 need.
- A shared secret or cookie for the WebView so it could fetch the book itself: it would put credentials in
  a context that renders untrusted content.
- `addJavascriptInterface` for the bridge: no origin or frame information, exposed to every frame.
- Sending the book's bytes to the page through the bridge (base64): memory and time for nothing, when the
  asset loader can stream a cache file.

## Amendment (2026-12-20): the EPUB page policy
Found in the security and memory review of the Android app; no decision above is reversed, the page policy of
"Readium (EPUB)" 2. is corrected and extended.

**What was wrong.**
- The policy named Readium's host: `script-src https://readium_assets`. Readium 3.4.0 serves the book from
  `https://readium_package/` and its own files (`readium/scripts/readium-reflowable.js`, ReadiumCSS, fonts) from
  `https://readium_assets/` (`WebViewServer.PACKAGE_HOSTNAME` and `ASSETS_HOSTNAME`, read from the 3.4.0 binaries).
  A CSP host source may not contain an underscore: Chromium answers "The source list ... contains an invalid source:
  'https://readium_assets'. It will be ignored." and then the directive allows nothing. Checked in headless Chromium
  with stand-ins for the two hosts: **the old policy blocked Readium's own script and style sheets**, i.e. it would
  have broken page turning, not secured it. (No device was available; the ADR's "not verified" list had named this risk.)
- It had no `default-src`, `img-src`, `style-src`, `font-src` or `media-src`, so a book's `<img src="http://tracker/">`,
  `url()`, `@import` or `<video>` was not stopped by the page.
- A standalone SVG spine item has no `<head>` and got no policy at all.

**What Readium does and does not do** (3.4.0, bytecode of `WebViewServer` and `HtmlInjector`): every request of the
EPUB WebView goes through `WebViewServer.shouldInterceptRequest`, which answers from the publication, from its assets
(only paths in `servedAssets`) or with an error response, for every host that has a host and a path: a remote
`<img>` is not fetched from the network by the WebView. The only gaps are requests without host or path and the
WebSocket. The injected markup is an external `<script type="text/javascript" src="https://readium_assets/...">`
(no inline script, no nonce), `<link rel="stylesheet">` for ReadiumCSS, inline `<style>` elements and a `style`
attribute on `<html>` for the user's settings. I found no hook for a request policy of our own in the public API.

**The policy now** (`ReadiumBook.PAGE_CSP`, on every (X)HTML page, as the first child of `<head>`):

    default-src 'none'; script-src https:; style-src https: 'unsafe-inline'; font-src https: data: blob:;
    img-src 'self' data: blob:; media-src 'self' data: blob:; connect-src 'none'; object-src 'none';
    frame-src 'none'; base-uri 'none'; form-action 'none'

- Images and media come from the book (`'self'` is `https://readium_package`), a `data:` URI or a `blob:`; never
  from another host. Connections, frames, objects, base and forms: none. Inline scripts, handlers and `eval` stay
  blocked (no `'unsafe-inline'`/`'unsafe-eval'` in `script-src`).
- Scripts, style sheets and fonts get the scheme `https:` because Readium's assets host cannot be written as a
  source. That is not as open as it looks, and `ReadiumBook.sanitizingContainer` makes it hold: what can answer an
  `https:` request in that WebView is Readium's server only; the book's `<script>` elements and handlers are removed
  (`MarkupSanitizer`), and **a book's script files are served empty**, so no book file can be loaded as a script
  even if an element slipped through.
- `style-src` needs `'unsafe-inline'`: Readium writes inline `<style>` and a `style` attribute and adds no nonce. CSS
  cannot run code; what it can load is limited by `img-src`, `font-src` and the next item.
- **No remote references in the markup either** (`RemoteReferences`, Readium path only): remote `src`, `href` (except
  links the reader may follow), `poster`, `srcset`, `ping`, `@import` and `url()` with a remote or escaped target, and
  `image-set()` are removed from pages, inline styles and the book's style sheets. This is what covers a standalone
  SVG (no head for a policy): its remote `<image>`, styles and `url()` are gone before Readium serves it, and
  Readium's own handling answers anything that remains.

Tests: the policy's directives (`ReadiumBookTest`: default of nothing, no remote host in images/media/connections,
no host name at all so no underscore), the policy on every page of a fixture EPUB (including a page whose `<html>`
starts after 4 KB of comment, which the old "looks like html" check missed), SVG, script and style resources, and
`RemoteReferencesTest`. The policy against a real Chromium: scripted with stand-in hosts in the review, not part of
the build.

## Amendment (2026-12-31): notes and the way back
As on the web (ADR 0010, amendment of the same day), in every book reader of the app:

- **EPUB**: Readium finds the text behind a link that the book marks as `noteref` (`FootnoteContext`); we show it as plain text in a
  sheet. A link the book does not mark is followed, with the way back.
- **MOBI, AZW3, FB2**: `assets/reader/notes.js` is `web/src/lib/reader/notes.ts` without types. The web test `notes.test.ts` runs its
  cases on both. The page posts `link` with the note; the app shows it or goes there.
- **The way back** is in `ReaderSession` (`jump`, `turned`, `wayBack`): over the page while the bars are hidden and no page was
  turned, and in the bottom bar. A jump during a visit to a clipping leads back to the saved place.
- Drags are watched on the page only, no longer on the bars: dragging the slider is not turning a page.
