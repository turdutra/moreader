package app.moreader.feature.comic

import androidx.compose.runtime.Stable
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.ui.unit.IntSize
import coil3.ImageLoader

internal const val TAG_READER = "comic-reader"
internal const val TAG_BODY = "comic-reader-body"
internal const val TAG_PAGER = "comic-pager"
internal const val TAG_WEBTOON = "comic-webtoon"
internal const val TAG_PAGE = "comic-page"
internal const val TAG_END_CARD = "comic-end-card"
internal const val TAG_TOP_BAR = "comic-top-bar"
internal const val TAG_BOTTOM_BAR = "comic-bottom-bar"
internal const val TAG_SETTINGS = "comic-settings-panel"
internal const val TAG_BOOKMARK_TOGGLE = "comic-bookmark-toggle"
internal const val TAG_BOOKMARK_LIST = "comic-bookmark-list"

/** The widest a webtoon strip is drawn (dp): on a tablet it stays a column, as on the web. */
internal const val WEBTOON_MAX_WIDTH_DP = 840f

/** Everything the page views need to know about the book and the window. */
@Stable
internal class ReaderEnv(
    val pages: List<PageInfo>,
    val source: PageSource,
    val imageLoader: ImageLoader,
    val palette: ComicPalette,
    val fit: PageFit,
    val density: Float,
    val viewportWidthDp: Float,
    val viewportHeightDp: Float,
    /** Sizes learned from decoded images, for pages the server did not measure. */
    val natural: SnapshotStateMap<Int, IntSize>,
    /** A region to draw on its page (the clipping the reader was opened from). */
    val outline: PageOutline? = null,
) {
    fun model(page: Int, widthPx: Int): Any = source.imageRequest(pages[page].index, widthPx)

    /** The width asked for a page shown with [across] pages side by side. */
    fun widthFor(page: Int, across: Int): Int =
        requestWidthPx(fit, viewportWidthDp, viewportHeightDp, density, across, pages[page].aspectRatio)

    fun webtoonWidth(): Int =
        requestWidthPx(PageFit.WIDTH, viewportWidthDp, viewportHeightDp, density, 1, null, WEBTOON_MAX_WIDTH_DP)

    /** Width over height of a page: what the server said, else what was decoded, else unknown. */
    fun aspectOf(page: Int): Float? =
        pages[page].aspectRatio ?: natural[page]?.let { if (it.height > 0) it.width.toFloat() / it.height else null }
}

/** What the reader shows after the last page, when there is a next volume or chapter. */
internal class EndCardData(val label: String, val onNext: () -> Unit)

/** The reader's moves, registered by whichever of the paged or webtoon view is on screen. */
@Stable
internal class PageNav {
    var next: () -> Unit = {}
    var previous: () -> Unit = {}

    /** Jump to a page (0-based). */
    var goTo: (Int) -> Unit = {}
}
