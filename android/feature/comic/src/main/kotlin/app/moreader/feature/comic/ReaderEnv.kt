package app.moreader.feature.comic

import android.content.Context
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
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

/**
 * What may be loaded when. On a slow line every image takes from the others, and the server scales two at a time: the page
 * that is looked at comes first, then the ones around it, then the strip of thumbnails.
 */
@Stable
internal class LoadOrder {
    private val arrived = mutableStateMapOf<Int, Boolean>()

    /** The page after the one that was opened is there, or there is none: nothing the reader waits for is on its way. */
    var settled by mutableStateOf(false)

    /** The image of [page] is on screen, or cannot be had. */
    fun arrived(page: Int) {
        arrived[page] = true
    }

    /** Whether all of [pages] have arrived. */
    fun here(pages: List<Int>): Boolean = pages.all { it in arrived }
}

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
    val order: LoadOrder = LoadOrder(),
    /** An image of a page (not of the strip) is on screen. */
    val onPageShown: () -> Unit = {},
    /** Borders are not shown. */
    val cut: Boolean = false,
    /** Wide pages are read in halves. */
    val split: Boolean = false,
    val rtl: Boolean = false,
    /** Brightness, warmth and grey ([toneMatrix]); null: the page as it is. */
    val tone: FloatArray? = null,
    /** What a tall page may take when decoded in strips; 0: scaled like any other. */
    val tallLimit: Long = 0,
    /** What was seen on small copies of pages ([PageLooks]). */
    val looks: SnapshotStateMap<Int, PageLook> = mutableStateMapOf(),
) {
    fun model(page: Int, widthPx: Int): Any = source.imageRequest(pages[page].index, widthPx)

    /** The width asked for a page shown with [across] pages side by side. */
    fun widthFor(page: Int, across: Int): Int =
        requestWidthPx(
            fit,
            viewportWidthDp,
            viewportHeightDp,
            density,
            across,
            pages[page].aspectRatio,
            // Only by what the server measured: a width that changed once the page is here would load it twice.
            halves = if (split && isWide(pages[page].aspectRatio)) 2 else 1,
        )

    fun webtoonWidth(): Int =
        requestWidthPx(PageFit.WIDTH, viewportWidthDp, viewportHeightDp, density, 1, null, WEBTOON_MAX_WIDTH_DP)

    /** Width over height of a page: what the server said, else what was decoded, else unknown. */
    fun aspectOf(page: Int): Float? =
        pages[page].aspectRatio ?: natural[page]?.let { shapeOf(it.width, it.height) } ?: looks[page]?.aspect

    /** Whether [page] is read in two halves. */
    fun splits(page: Int): Boolean = split && isWide(aspectOf(page))

    /** The part of [page] that is shown: its content without borders, and of that the [half] (0 first, 1 second). */
    fun viewOf(page: Int, half: Int?): PageBox {
        val content = if (cut) looks[page]?.content ?: PageBox.WHOLE else PageBox.WHOLE
        return if (half == null) content else halfBox(content, second = half == 1, rtl = rtl)
    }

    /** Looks at a small copy of [page], when something depends on it: its borders, or a shape nobody has told. */
    suspend fun look(context: Context, page: Int, widthPx: Int) {
        val needed = cut || (split && pages[page].aspectRatio == null)
        if (!needed || page in looks) return
        val key = source.imageRequest(pages[page].index, 0).toString()
        PageLooks.look(context, imageLoader, model(page, widthPx), key)?.let { looks[page] = it }
    }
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
