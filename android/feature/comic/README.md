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

- `onPageChanged` is not called on open, only when the reader moves; the page is 1-based, and in a
  double-page spread it is the last of the two in reading order. Wrap the saving in
  `rememberPageReporter { page, pages -> ... }`: it debounces (2 s) and flushes on `onPause` and when
  the screen leaves.
- The reader draws on the reader theme (paper, sepia, night) of `ComicSettings.theme`, not the app
  theme. It hides the system bars while its own bars are hidden and restores them on exit.
- The module's `ImageLoader` requests carry an explicit width-only size, so the pages it preloads
  (next 3, previous 1) hit the same memory-cache key as the ones it displays.
- Tests: pure JVM tests for the logic (`ComicNav`, `ZoomMath`, `PageReporter`) and Robolectric
  Compose tests for the reader (`ComicReaderTest`). `./gradlew :feature:comic:testDebugUnitTest`.
