package app.moreader.feature.reader.pdf

/** A rectangle on a page, in the page's own points, from its top left corner. */
internal data class PageBox(
    val left: Float,
    val top: Float,
    val right: Float,
    val bottom: Float,
) {
    fun contains(
        x: Float,
        y: Float,
    ): Boolean = x >= left && x <= right && y >= top && y <= bottom
}

/** One place a search found: where it starts in the page's text, and its rectangles (one per line). */
internal data class PageMatch(
    val index: Int,
    val boxes: List<PageBox>,
)

/** A link of a page: to another page ([page], 0 for the first) or to a web address ([url]). */
internal data class PageLink(
    val boxes: List<PageBox>,
    val page: Int? = null,
    val url: String? = null,
)

/**
 * What the reader needs of an open PDF beside drawing it. Pages count from 0. The real one is [SandboxedPages]; the
 * tests have their own, so that everything above it runs without Android's PDF renderer.
 */
internal interface PdfPages {
    val pageCount: Int

    /** The words of a page, lines parted by line breaks; empty for a scanned page. */
    suspend fun text(page: Int): String

    /** The places of [query] on the pages [pages], without regard to case. A page with none may be missing. */
    suspend fun find(
        pages: IntRange,
        query: String,
    ): Map<Int, List<PageMatch>>

    suspend fun links(page: Int): List<PageLink>
}

/** [pages], with the words of the page that was asked for last at hand. */
internal class LastText(
    private val pages: PdfPages,
) : PdfPages by pages {
    private var last: Pair<Int, String>? = null

    override suspend fun text(page: Int): String =
        last?.takeIf { it.first == page }?.second ?: pages.text(page).also { last = page to it }
}
