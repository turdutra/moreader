package app.moreader.feature.comic

/** How pages follow each other. [WEBTOON] is one continuous vertical scroll. */
enum class ReadingDirection { LTR, RTL, WEBTOON }

/** Pages shown at once in paged mode. [AUTO] picks two on a wide landscape window. */
enum class PageLayout { SINGLE, DOUBLE, AUTO }

/**
 * How a page is fitted to the window. [WIDTH] fills the width and scrolls vertically, [HEIGHT]
 * fills the height and scrolls sideways, [SCREEN] shows the whole page, [ORIGINAL] is 1 image
 * pixel per screen pixel.
 */
enum class PageFit { WIDTH, HEIGHT, SCREEN, ORIGINAL }

/** The reader's own themes (BRAND.md), independent of the app theme. */
enum class ReaderTheme { PAPER, SEPIA, NIGHT }

/** What the reader remembers per series; the app stores and restores it. */
data class ComicSettings(
    val direction: ReadingDirection = ReadingDirection.LTR,
    val layout: PageLayout = PageLayout.AUTO,
    val fit: PageFit = PageFit.SCREEN,
    val theme: ReaderTheme = ReaderTheme.NIGHT,
    val keepScreenOn: Boolean = true,
    /** Volume up / down turn the page (off by default: the volume keys are not ours to take). */
    val volumeKeys: Boolean = false,
    /** In double-page mode, page 1 stands alone as the cover. */
    val coverAlone: Boolean = true,
)
