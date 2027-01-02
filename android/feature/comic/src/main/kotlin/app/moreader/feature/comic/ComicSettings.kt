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
    /** Borders of one even colour are not shown (paged modes). */
    val cutMargins: Boolean = false,
    /** A wide page is read as two, one half after the other, when one page is shown at a time. */
    val splitWide: Boolean = false,
    /** In percent, 100 as the page is; [BRIGHTNESS_MIN] to [BRIGHTNESS_MAX]. */
    val brightness: Int = 100,
    /** Less blue, for the evening: 0 to 100. */
    val warmth: Int = 0,
    val grey: Boolean = false,
    /** The pages that were hidden are shown again, marked (ADR 0039 slice 13). */
    val showHidden: Boolean = false,
)

const val BRIGHTNESS_MIN = 25
const val BRIGHTNESS_MAX = 150
