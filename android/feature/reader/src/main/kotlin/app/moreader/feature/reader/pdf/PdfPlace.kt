package app.moreader.feature.reader.pdf

/** A page that is on screen, with where its top and bottom are in the view, in pixels. */
internal data class ShownPage(
    val page: Int,
    val top: Float,
    val bottom: Float,
)

/** The page most of the view shows; of two that show the same, the first. */
internal fun currentPage(
    shown: List<ShownPage>,
    height: Int,
): Int? =
    shown
        .sortedBy { it.page }
        .maxByOrNull { minOf(it.bottom, height.toFloat()) - maxOf(it.top, 0f) }
        ?.page

/**
 * Which page the reader is on, from what the view says is visible. A page the reader was sent to stays the current one
 * while it is on screen (on a wide screen several are, and the last page of a book never reaches the top) until a finger
 * moves the page. While the book opens nothing is said until the page it opens at has arrived: the view begins at the
 * first page, which must not be saved as the place.
 */
internal class PlaceTracker(
    start: Int,
) {
    private var wanted: Int? = start
    private var arrived = false

    /** The page the reader was last sent to or found at. */
    var page: Int = start
        private set

    /** The reader is sent to [target] (a turn by a tap, the contents, the slider). */
    fun goTo(target: Int) {
        wanted = target
        page = target
        arrived = false
    }

    /** A finger moves the pages: from here on, what is visible says where the reader is. */
    fun moved() {
        if (arrived) wanted = null
    }

    /** What is on screen now; the page to report, or null while nothing is known. */
    fun saw(
        shown: List<ShownPage>,
        height: Int,
    ): Int? {
        val target = wanted
        if (target != null) {
            if (shown.none { it.page == target }) {
                if (!arrived) return null
                wanted = null
            } else {
                arrived = true
                page = target
                return target
            }
        }
        arrived = true
        return currentPage(shown, height)?.also { page = it }
    }
}

/** An entry of the contents with the page (0 for the first) it starts on. */
internal data class ChapterStart(
    val label: String,
    val page: Int,
)

/** The page of a contents link of Readium's PDF outline (`…#page=3`, 1 for the first); null for another link. */
internal fun pageOfLink(href: String): Int? =
    Regex("#page=(\\d{1,7})$")
        .find(href)
        ?.groupValues
        ?.get(1)
        ?.toInt()
        ?.let { maxOf(0, it - 1) }

/** The entry the reader is in: the last one that starts at or before [page]. */
internal fun chapterAt(
    chapters: List<ChapterStart>,
    page: Int,
): String? = chapters.lastOrNull { it.page <= page }?.label
