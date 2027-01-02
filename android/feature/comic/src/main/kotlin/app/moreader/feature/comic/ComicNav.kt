package app.moreader.feature.comic

import android.view.KeyEvent
import kotlin.math.max
import kotlin.math.min

// The reader's logic, kept free of Compose so it is unit-tested on the plain JVM. It is the
// Kotlin twin of web/src/lib/reader/comic.ts: the two readers must agree on spreads, directions,
// preloading and widths. Pages are 0-based here; the locator the app stores is 1-based.

internal enum class ReaderMode { SINGLE, DOUBLE, WEBTOON }

/** Landscape windows at least this wide (dp) show spreads when the layout is AUTO. */
internal const val DOUBLE_MIN_WIDTH_DP = 900f

internal fun effectiveMode(settings: ComicSettings, widthDp: Float, heightDp: Float): ReaderMode {
    if (settings.direction == ReadingDirection.WEBTOON) return ReaderMode.WEBTOON
    val double =
        when (settings.layout) {
            PageLayout.SINGLE -> false
            PageLayout.DOUBLE -> true
            PageLayout.AUTO -> widthDp >= DOUBLE_MIN_WIDTH_DP && widthDp > heightDp
        }
    return if (double) ReaderMode.DOUBLE else ReaderMode.SINGLE
}

// --- spreads -------------------------------------------------------------------------------------

/**
 * Groups the pages (0-based) into what is on screen at once, in reading order. With [double], the
 * first page stands alone when [coverAlone], and a landscape page ([isWide]) stands alone and the
 * pairing starts again after it.
 */
internal fun buildSpreads(
    count: Int,
    double: Boolean,
    coverAlone: Boolean = true,
    /** A page read in two halves is there twice, one after the other ([halfOf]). Only when one page is shown at a time. */
    split: (Int) -> Boolean = { false },
    isWide: (Int) -> Boolean = { false },
): List<List<Int>> {
    val spreads = ArrayList<List<Int>>()
    var i = 0
    while (i < count) {
        val alone = !double || (i == 0 && coverAlone) || isWide(i)
        if (!alone && i + 1 < count && !isWide(i + 1)) {
            spreads.add(listOf(i, i + 1))
            i += 2
        } else {
            spreads.add(listOf(i))
            if (!double && split(i)) spreads.add(listOf(i))
            i += 1
        }
    }
    return spreads
}

/** The spread that shows [page], clamped into range. */
internal fun spreadIndexOf(spreads: List<List<Int>>, page: Int): Int {
    if (spreads.isEmpty()) return 0
    val found = spreads.indexOfFirst { page in it }
    if (found >= 0) return found
    return if (page < 0) 0 else spreads.lastIndex
}

/** Which half of its page the spread at [index] shows: 0 the first in reading order, 1 the second, null the whole. */
internal fun halfOf(spreads: List<List<Int>>, index: Int): Int? {
    val here = spreads.getOrNull(index) ?: return null
    return when {
        here.size != 1 -> null
        spreads.getOrNull(index - 1) == here -> 1
        spreads.getOrNull(index + 1) == here -> 0
        else -> null
    }
}

/** Left-to-right order on screen: a right-to-left book puts the first page on the right. */
internal fun screenOrder(spread: List<Int>, rtl: Boolean): List<Int> = if (rtl) spread.reversed() else spread

internal data class Step(
    val index: Int,
    /** The move went past the first or last spread (the index did not change). */
    val edge: Edge?,
) {
    enum class Edge { START, END }
}

internal fun stepSpread(index: Int, total: Int, forward: Boolean): Step {
    if (total <= 0) return Step(0, null)
    val last = total - 1
    val here = min(last, max(0, index))
    return if (forward) {
        if (here >= last) Step(last, Step.Edge.END) else Step(here + 1, null)
    } else {
        if (here <= 0) Step(0, Step.Edge.START) else Step(here - 1, null)
    }
}

// --- taps and keys -------------------------------------------------------------------------------

internal enum class TapAction { PREVIOUS, NEXT, TOGGLE_CHROME }

/**
 * Where a tap landed: the left and right thirds turn pages (the left third goes forward in a
 * right-to-left book), the middle third shows or hides the bars.
 */
internal fun tapAction(x: Float, width: Float, rtl: Boolean): TapAction {
    if (width <= 0f) return TapAction.TOGGLE_CHROME
    val f = x / width
    return when {
        f < 1f / 3f -> if (rtl) TapAction.NEXT else TapAction.PREVIOUS
        f > 2f / 3f -> if (rtl) TapAction.PREVIOUS else TapAction.NEXT
        else -> TapAction.TOGGLE_CHROME
    }
}

internal enum class ReaderCommand { NEXT, PREVIOUS, FIRST, LAST }

/**
 * What a key does. The arrows follow the reading direction (right-to-left flips them), the page
 * keys and Space always mean forward and back, volume down / up turn the page only when the reader
 * was asked to take them. In a webtoon the list scrolls itself, so only Home and End are ours.
 */
internal fun keyCommand(
    keyCode: Int,
    shift: Boolean,
    rtl: Boolean,
    webtoon: Boolean,
    volumeKeys: Boolean,
): ReaderCommand? {
    when (keyCode) {
        KeyEvent.KEYCODE_MOVE_HOME -> return ReaderCommand.FIRST
        KeyEvent.KEYCODE_MOVE_END -> return ReaderCommand.LAST
        KeyEvent.KEYCODE_VOLUME_DOWN -> return if (volumeKeys) ReaderCommand.NEXT else null
        KeyEvent.KEYCODE_VOLUME_UP -> return if (volumeKeys) ReaderCommand.PREVIOUS else null
    }
    if (webtoon) return null
    return when (keyCode) {
        KeyEvent.KEYCODE_DPAD_RIGHT -> if (rtl) ReaderCommand.PREVIOUS else ReaderCommand.NEXT
        KeyEvent.KEYCODE_DPAD_LEFT -> if (rtl) ReaderCommand.NEXT else ReaderCommand.PREVIOUS
        KeyEvent.KEYCODE_PAGE_DOWN -> ReaderCommand.NEXT
        KeyEvent.KEYCODE_PAGE_UP -> ReaderCommand.PREVIOUS
        KeyEvent.KEYCODE_SPACE -> if (shift) ReaderCommand.PREVIOUS else ReaderCommand.NEXT
        else -> null
    }
}

// --- image widths and preloading -----------------------------------------------------------------

/** The widths (px) asked of the server: few steps, so its resize cache and ours are reused. */
internal val WIDTH_STEPS = intArrayOf(320, 480, 640, 800, 1024, 1280, 1600, 2048, 2560, 3200)

/** The smallest step that is at least [px]; 0 (the original image) beyond the last step. */
internal fun bucketWidth(px: Float): Int {
    if (!px.isFinite() || px <= 0f) return WIDTH_STEPS[0]
    return WIDTH_STEPS.firstOrNull { it >= px } ?: 0
}

/**
 * The `maxWidthPx` to ask the [PageSource] for: enough pixels for the page on this screen (density
 * aware, at most 3x), rounded up to a step. 0 means the original image: fit "original", or a screen
 * larger than every step.
 */
internal fun requestWidthPx(
    fit: PageFit,
    viewportWidthDp: Float,
    viewportHeightDp: Float,
    density: Float,
    across: Int = 1,
    aspect: Float? = null,
    maxWidthDp: Float? = null,
    /** 2 when a half of the page is shown at a time: the page is then asked for twice as wide. */
    halves: Int = 1,
): Int {
    if (fit == PageFit.ORIGINAL) return 0
    val dpr = if (density.isFinite()) density.coerceIn(1f, 3f) else 1f
    val share = viewportWidthDp / max(1, across)
    val ratio = aspect?.takeIf { it > 0f }?.let { it / halves } ?: DEFAULT_ASPECT
    var dp =
        when (fit) {
            PageFit.WIDTH -> share
            else -> min(share, viewportHeightDp * ratio)
        }
    if (maxWidthDp != null) dp = min(dp, maxWidthDp)
    return bucketWidth(dp * dpr * halves)
}

/** Width over height of a typical comic page, to turn a height into a width. */
internal const val DEFAULT_ASPECT = 0.7f

/**
 * The pages (0-based) to fetch ahead while the spread [current] is shown: the next [ahead] pages
 * after it in reading order first, then up to [behind] before it (turning back is rarer).
 */
internal fun preloadPages(
    spreads: List<List<Int>>,
    current: Int,
    ahead: Int = 3,
    behind: Int = 1,
): List<Int> {
    val here = spreads.getOrNull(current) ?: return emptyList()
    val pageCount = spreads.last().last() + 1
    val first = here.first()
    val last = here.last()
    val out = ArrayList<Int>()
    var p = last + 1
    while (p <= last + ahead && p < pageCount) out.add(p++)
    p = first - 1
    while (p >= first - behind && p >= 0) out.add(p--)
    return out
}

/** Remembers which (page, width) pairs were already queued so a page is not enqueued twice. */
internal class PreloadLedger(private val limit: Int = 64) {
    private val seen = LinkedHashSet<Long>()

    /** True the first time (and again once forgotten) for this page at this width. */
    fun markNew(page: Int, widthPx: Int): Boolean {
        val key = (page.toLong() shl 32) or (widthPx.toLong() and 0xffffffffL)
        if (!seen.add(key)) return false
        while (seen.size > limit) seen.remove(seen.first())
        return true
    }
}

// --- webtoon -------------------------------------------------------------------------------------

/** One laid-out item of the list: [offset] is its top edge relative to the top of the viewport. */
internal data class VisibleItem(val index: Int, val offset: Int, val size: Int)

/** The page under this fraction from the top of the viewport is the current one. */
internal const val WEBTOON_READ_LINE = 0.4f

/**
 * The page in view in a continuous scroll (null when no page is laid out). The page under the
 * reading line (40% down the viewport) is the current one; at the very top it is the first and
 * when the end of the last page is in view it is the last. Items past [count] (the end card) are
 * ignored.
 */
internal fun webtoonVisiblePage(items: List<VisibleItem>, viewportHeight: Int, count: Int): Int? {
    val pages = items.filter { it.index in 0 until count }
    val first = pages.firstOrNull() ?: return null
    val last = pages.last()
    if (first.index == 0 && first.offset >= 0) return 0
    if (last.index == count - 1 && last.offset + last.size <= viewportHeight + 1) return count - 1
    val line = viewportHeight * WEBTOON_READ_LINE
    return pages.lastOrNull { it.offset <= line }?.index ?: first.index
}

// --- motion --------------------------------------------------------------------------------------

/** The system animator duration scale at 0 means "remove animations": no page slides. */
internal fun isReducedMotion(animatorDurationScale: Float): Boolean = animatorDurationScale == 0f
