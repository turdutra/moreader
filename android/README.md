# moreader for Android

Native Kotlin + Jetpack Compose client for a moreader server (ADR 0002). Phase 6a: connect to a server, sign
in, browse the library with covers, open a book's details. Phase 6b-1 (this): read EPUB, PDF, MOBI/AZW3 and FB2
(ADR 0013). Listening (Media3), downloads for offline use and the rest of sync come next. See `PLAN.md`.

What works now:

- Onboarding: server address (checked with `GET /api/v1/info`, shows name and version, tells you to finish
  the setup in the web UI on a fresh server), login with a device name (defaults to the phone model),
  sign out (revokes the token on the server, then wipes the device).
- Library: grid of works with covers, search, format filter (EPUB / PDF / audiobooks), paging, a Continue
  row, pull to refresh, empty/error/offline states. On a tablet (840 dp or wider) the list and the detail
  of the selected book sit side by side.
- Work detail: cover, title, authors/narrators/translators, series, description as plain text, your rating
  and read status (read only), the formats with duration, pages and files.
- Reading: the work detail has **Read** / **Continue at 42%** / **Read again** for every EPUB, PDF, MOBI/AZW3 and
  FB2 file. The book is downloaded with the app's own HTTP client into the cache (re-checked with the server's
  ETag on each open; the last six stay) and opened from there. EPUB and PDF use the Readium toolkit, MOBI/AZW3/FB2
  use foliate-js (the web client's engine) in a locked-down WebView. One screen for all of them: table of
  contents, progress slider, tap zones (outer quarters turn the page, the middle shows the bars) and swipe, and
  a settings sheet (paper/sepia/night/auto theme in the brand colours, text size, font including a
  dyslexia-friendly one for EPUB, line spacing, margins, pages or scroll, the book's own styles on or off, keep
  the screen on). The position is saved to the server 5 s after you stop turning pages and when the screen
  pauses, in the same Readium Locator format the web client writes, so a book continues where you left it on the
  other device. If another device saved a newer position meanwhile, the app asks whether to jump to it.
- Offline browsing: everything that was loaded is cached in Room. With the server unreachable the library
  can still be browsed, searched and filtered from the cache, and a banner says so.

## Build

You need JDK 21 and the Android SDK with platform **37.1** and build-tools **36.1.0** (`ANDROID_HOME` set,
or `sdk.dir` in `android/local.properties`, which is git-ignored). On the dev machine
`. ~/projects/.toolchains/android/env.sh` sets everything up, and the `just` recipes source it when it exists.

```sh
just android-build   # app/build/outputs/apk/debug/app-debug.apk
just android-test    # ktlint, Android lint, unit tests, Robolectric UI tests, API contract test
just android-fmt     # ktlint --format
```

or directly: `cd android && ./gradlew --no-daemon ktlintCheck lint test assembleDebug`.

`gradle.properties` caps Gradle (1.5 GB) and the Kotlin daemon (1 GB) and uses two workers, because the dev
machine shares its memory with Rust builds. Use `--no-daemon`; raise the limits on a bigger machine.

Why compileSdk is 37.1 but targetSdk 36: current androidx (Compose 1.13, core 1.19, lifecycle 2.11) is
built against API 37.1, and Gradle refuses to merge it into an app compiled against 36. `targetSdk` is what
opts the app into new runtime behaviour, and it stays 36 until the changes of 37 have been tested on a device.

## Install the debug APK on a phone

1. Get `app-debug.apk`: build it (above), or open the latest run of the `ci` workflow on GitHub, scroll to
   **Artifacts** and download `moreader-debug-apk`.
2. With a USB cable (developer options and USB debugging on): `adb install -r app-debug.apk`.
   Or copy the file to the phone, open it, and allow "install unknown apps" for your file manager.
3. Debug APKs are signed with a debug key that differs per machine (and per CI runner). Android refuses to
   update an app signed with another key: uninstall moreader first when you switch between a local build and a
   CI build. Nothing is lost: the library is on the server and the session is one login away.

## Connect over Tailscale

ADR 0005: the phone reaches the server over Tailscale, nothing is opened to the internet.

1. Install Tailscale on the phone and sign in to the same tailnet as the server.
2. **Preferred: HTTPS.** On the machine that runs moreader (or a Tailscale sidecar next to the container):

   ```sh
   tailscale serve --bg 8080
   ```

   Tailscale gets a certificate and serves `https://<machine>.<tailnet>.ts.net` (port 443) to your tailnet.
   Type that address into the app. No cleartext exception is needed, and nothing else changes.
3. **Alternative: plain http** to the MagicDNS name or the tailnet IP, e.g. `http://truenas.tailnet.ts.net:8080`
   or `http://100.101.102.103:8080`. The app explains the risk and asks you to confirm that exact host and
   port before it sends a single request (see below). Tailscale encrypts the traffic between your devices
   anyway, so on a tailnet this is acceptable; on Wi-Fi without Tailscale it is not.

The address needs no `/api`; a path prefix (a reverse proxy under `/moreader`) is kept. Without a scheme the
app assumes `https://`: type `http://` explicitly for plain http.

## Cleartext and Tailscale: the decision

Android's `networkSecurityConfig` is static XML. It can allow cleartext for named domains, but it cannot
name "the host the user typed into the app" (that exists only at runtime) and it cannot express a CIDR range
such as the tailnet's `100.64.0.0/10`: it takes domain names, and an IP only as a literal single address.
OkHttp also asks the platform before it connects over `http://`, so a platform-level "no" would make a
confirmed host impossible.

The options were:

1. Cleartext off in the platform config, `https` only. Safest, but then `tailscale serve` is mandatory, and the
   user's own ADR 0005 names plain `http://truenas...:8080` as a supported setup.
2. Cleartext allowed in the platform config only for `*.ts.net`, `localhost` and the emulator host. Covers
   MagicDNS names but not tailnet IPs, LAN names or a custom domain.
3. **Chosen:** the platform allows cleartext (`res/xml/network_security_config.xml`, with the reason written
   in it) and the app enforces the rule itself, for every request, in one place:
   - `CleartextPolicy` holds the "host:port" pairs the user confirmed in the dialog. It starts empty and is
     filled from Room before the first request (fail closed).
   - `CleartextGuardInterceptor` on the app's single `OkHttpClient` rejects any `http://` request whose host
     and port are not in the policy, before a connection is opened. Confirming `host:8080` does not allow
     `host:9090` or `other:8080`.
   - Redirects are not followed (the server never redirects), so a response cannot move a request to
     another scheme or host behind the guard.
   - That one client is the only way to the network: the API, covers (Coil), and later downloads, Media3 and
     Readium use it. `StrayNetworkingTest` fails if main code builds another client or opens a
     `HttpURLConnection`, so nobody adds a bypass by accident.
   - The bearer token is attached only to requests for the signed-in server's scheme, host and port.

Residual risk, and why it is acceptable: an `http://` request from code that does not use the app's client
(a future SDK doing its own networking) would not hit the guard. There is no such code today and the test
above guards the app's own. If you only ever use `tailscale serve`, set `cleartextTrafficPermitted="false"`
in the XML (a one-word change) and the platform enforces https-only on top of the guard.

## API client

The client is **hand-written** (`data/api`), not generated. `openapi.json` is OpenAPI 3.1: nullable fields are
`type: ["string","null"]`, optional objects are `oneOf: [{$ref}, {type: "null"}]`, and enums are `$ref`s. I did
not try the `openapi-generator` Kotlin generator: its 3.1 support is partial and these exact constructs are
where it is known to produce wrapper classes and wrong nullability, it adds a large Gradle plugin to a
memory-starved build, and the app needs about eight operations. (If that turns out to be wrong, the swap is
confined to `data/api`.)

To make a hand-written client safe, `ApiContractTest` (a plain JVM test, part of `just android-test` and the
CI job, rerun by Gradle whenever `openapi.json` changes) reads `../openapi.json` and fails when:

- an operation in `Endpoints` is missing, has another `operationId`, or sends an undeclared query parameter;
- a wire type in `Dto.kt` has a field the schema does not have, a non-defaulted field the schema does not
  require, or a non-null field the schema allows to be null;
- a request type lacks a field the server requires;
- an enum value the app knows was removed from the server (new values are fine: they decode to `Unknown`).

Workflow when the API changes: `just openapi` (server and web), then `just android-test`, fix `data/api`.

## Code map

```
app/src/main/kotlin/app/moreader/
  AppContainer.kt        hand-wired dependencies, one OkHttpClient, one Room database
  data/api/              Dto.kt, Endpoints.kt (+ schema registry), MoreaderApi.kt
  data/net/              ServerUrl (validation), CleartextPolicy + interceptors, HttpClientFactory
  data/auth/             TokenStore (DataStore), SecretCipher (AES-GCM key in the Android Keystore)
  data/db/               Room: servers, sessions, works, work_details, items, continue_entries
  data/repo/             SessionManager, LibraryRepository, WorksPagingSource (network, cache fallback)
  data/model/            what the UI shows (separate from wire and database types)
  ui/                    AppRoot (loading / onboarding / signed in, phone and tablet), onboarding,
                         library, detail, reader (download screen + ViewModel), common components,
                         theme (Color.kt holds every colour)
feature/comic/           the comic and manga reader (its own README)
feature/reader/          the ebook reader: Readium for EPUB/PDF, foliate-js WebView for MOBI/AZW3/FB2
                         (its own README; the security model is in docs/adr/0013-android-readers.md)
```
`data/repo/BookRepository` finds the item's file, downloads it and reads and writes the position;
`ui/reader/ReaderViewModel` saves positions (debounced) and handles the server's `409 stale_progress`.

- **Token storage:** the session token is encrypted with AES-256-GCM using a non-exportable key in the Android
  Keystore, bound to its server id as associated data, and kept in a DataStore file. Never in plaintext, and
  excluded from backups (`allowBackup=false` and data extraction rules). If the key is lost the app just treats
  the session as ended.
- **Offline cache:** every page of works and every detail that arrives is written to Room. When a request
  fails with an I/O error the same page is served from the cache (same title order, same words-must-all-match
  search, same format filter). With an empty cache the error is shown instead of an empty library. Items that
  were deleted on the server stay in the cache until you sign out (no sync yet, phase 7).
- **Sign out** revokes the token on the server (`POST /auth/logout`), then wipes the token, the session, the
  cached library and the image cache. If the server is unreachable it still wipes the device and tells you to
  remove the device in the web UI. A 401 anywhere does the same wipe and returns to the login screen.
- **Theme:** Material 3 with a custom light and dark scheme, dynamic colour off. All colours are in
  `ui/theme/Color.kt`; swap them when `docs/brand/BRAND.md` lands.
- **Icon:** `tools/make_icons.py` builds the adaptive icon layers from `docs/brand/logo-transparent.png`
  (logo scaled into the 66 dp safe zone, Ivory background colour, plus a monochrome layer for themed icons).

## Tests

All run on the JVM (no emulator): unit tests with MockWebServer for the API client, repository and session
manager; Room in memory under Robolectric; Compose UI tests under Robolectric for onboarding (including the
cleartext dialog and a login against a scripted server), the library grid and its states, the detail screen
(with its Read buttons) and the phone / tablet navigation. The reader has its own tests in `feature/reader`:
locators the web client wrote (generated by the web's own code) restore to the same chapter and progression and
the other way round, preference persistence (DataStore), the debounced saver, the 409 flow against a scripted
server (`ReaderViewModelTest`), the WebView's request policy and lock-down, the sanitizer (and a test that its
three copies have the same rules), and a Compose smoke test that opens a small EPUB (`fixtures/mini.epub`,
built by `tools/make_test_epub.py`) in a real Readium navigator under Robolectric.

**Not tested without a device (reader):** how EPUB and PDF actually look and turn pages (Readium's WebView,
PDFium rendering, swipes and taps, text selection), the foliate-js reader in a real WebView (layout, scrolling,
RTL, fixed layout, `addWebMessageListener` on the installed WebView, the `blob:` chapter frames under the page's
CSP), the Content-Security-Policy `<meta>` added to Readium's pages (it is meant to block everything but
Readium's own scripts; only a device shows that it blocks nothing Readium needs), the OpenDyslexic font,
system bars and keep-screen-on, and a book downloaded over a real tailnet.

**Not tested without a device (app):** the real Android Keystore (`AndroidKeystoreCipher`, Robolectric has no
`AndroidKeyStore` provider; the token store itself is tested with a stand-in cipher), real image loading and
caching by Coil, the launcher icon on a real launcher (adaptive and themed rendering), edge-to-edge and
system bars, the IME behaviour of the login form, pull to refresh by touch, TalkBack, the look of the
colours on a real screen, and behaviour on a real tailnet (MagicDNS, `tailscale serve`).

## Dependency versions

`gradle/libs.versions.toml` pins stable releases at least two weeks old (checked 2026-12-20): Gradle 9.9.3,
AGP 9.5.3, Kotlin 2.4.21, KSP 2.3.14, Compose BOM 2026.11.01, Material 3 adaptive 1.3.0, Navigation 2.10.2,
Lifecycle 2.11.1, Room 2.8.5, Paging 3.5.3, DataStore 1.3.0, OkHttp 5.5.1, kotlinx.serialization 1.13.0,
Coil 3.6.3, Robolectric 4.18.1, ktlint 1.8.0, Readium 3.4.0 (with webkit 1.17.0, fragment 1.9.0, jsoup 1.23.2 and
desugar_jdk_libs 2.1.5, which Readium's AARs require). Media3 1.11.1 and WorkManager 2.12.0 are listed for phase 7
and are not dependencies yet. Readium's PDF adapter needs two libraries that exist only on JitPack
(`com.github.marain87`): `settings.gradle.kts` allows that one group from there (ADR 0013). Room schemas are exported to `app/schemas/` and committed: a released
database version is never edited, change it with a new version and a migration.
