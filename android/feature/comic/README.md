# :feature:comic

The comic and manga reader of the Android app (ADR 0012), as a library module. It does no
networking and knows nothing about auth: the app gives it a `PageSource` and a Coil `ImageLoader`.

```kotlin
ComicReader(
    source = object : PageSource {
        override suspend fun pages() = api.pages(itemId).map { PageInfo(it.index, it.name, it.width, it.height) }
        // maxWidthPx <= 0 means the original image: leave `width` out of the URL.
        override fun imageRequest(index: Int, maxWidthPx: Int): Any = pageUrl(itemId, index, maxWidthPx)
    },
    settings = settings,                    // ComicSettings, stored per series by the app
    startPage = locator.page,               // 1-based, like the progress locator {type:"comic", page, pages}
    onPageChanged = { page, pages -> reporter.report(page, pages) },
    onSettingsChanged = { settings = it; store(it) },
    onExit = navigateBack,
    nextLabel = "Vol. 3", onNext = openNextVolume,   // both null: no end card
    imageLoader = authImageLoader,          // adds the session cookie / token to the page requests
    title = "One Piece, Vol. 2",
)
```

- **Bookmarks** (ADR 0014): pass `bookmarks = ComicBookmarks(pages = listOf(3, 17), onToggle = { page, pageCount -> ... })`
  and the top bar gets a star (marks the current page, or removes the bookmark there) and a list button (a card with the
  bookmarked pages: tap one to go there, the bin removes it). `pages` are 1-based, in page order. The module stores
  nothing: `onToggle` is the app's job (the app writes Room and the outbox, so it works offline). `null` (the default)
  hides both buttons.
- A `PageSource` may serve files: `imageRequest` can return a `File` of a downloaded page (the app's `LocalPageSource`,
  ADR 0015); equal arguments must still give equal models.
- `onPageChanged` is not called on open, only when the reader moves; the page is 1-based, and in a
  double-page spread it is the last of the two in reading order. Wrap the saving in
  `rememberPageReporter { page, pages -> ... }`: it debounces (2 s) and flushes on `onPause` and when
  the screen leaves.
- `ComicSettings.cutMargins`, `splitWide`, `brightness`, `warmth` and `grey` (all neutral by default) change what of a
  page is shown and how it is drawn; `onUseForAll` adds "Use for all comics" to the settings panel. A half of a wide
  page is a screen of its own, but page numbers, `onPageChanged`, bookmarks and outlines stay those of whole pages.
- The reader draws on the reader theme (paper, sepia, night) of `ComicSettings.theme`, not the app
  theme. It hides the system bars while its own bars are hidden and restores them on exit.
- The module's `ImageLoader` requests carry an explicit width-only size, so the pages it preloads
  (next 3, previous 1) hit the same memory-cache key as the ones it displays.
- Tests: pure JVM tests for the logic (`ComicNav`, `ZoomMath`, `PageReporter`) and Robolectric
  Compose tests for the reader (`ComicReaderTest`). `./gradlew :feature:comic:testDebugUnitTest`.
