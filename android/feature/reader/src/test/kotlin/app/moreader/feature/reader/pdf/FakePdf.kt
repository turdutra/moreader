package app.moreader.feature.reader.pdf

/**
 * Pages of text for tests: every character is 1 point wide and every line 10 points high, so a rectangle says where in
 * the text it was found. It finds like the real one: within a page, without regard to case.
 */
internal class FakePages(
    private val texts: List<String>,
) : PdfPages {
    val searched = mutableListOf<IntRange>()
    val read = mutableListOf<Int>()
    var links: Map<Int, List<PageLink>> = emptyMap()
    var fail: Exception? = null

    override val pageCount: Int get() = texts.size

    override suspend fun text(page: Int): String {
        fail?.let { throw it }
        read += page
        return texts[page]
    }

    override suspend fun find(
        pages: IntRange,
        query: String,
    ): Map<Int, List<PageMatch>> {
        fail?.let { throw it }
        searched += pages
        return pages
            .associateWith { page ->
                val text = texts[page]
                generateSequence(text.indexOf(query, ignoreCase = true).takeIf { it >= 0 }) { at ->
                    text.indexOf(query, at + 1, ignoreCase = true).takeIf { it >= 0 }
                }.map { at -> PageMatch(at, listOf(boxAt(text, at, query.length))) }.toList()
            }.filterValues { it.isNotEmpty() }
    }

    override suspend fun links(page: Int): List<PageLink> = links[page].orEmpty()

    companion object {
        fun boxAt(
            text: String,
            at: Int,
            length: Int,
        ): PageBox {
            val line = text.substring(0, at).count { it == '\n' }
            val column = at - (text.lastIndexOf('\n', at - 1) + 1)
            return PageBox(column.toFloat(), line * 10f, (column + length).toFloat(), line * 10f + 8f)
        }
    }
}

internal class FakeScreen : PdfScreen {
    val calls = mutableListOf<String>()
    var painted: List<Painted> = emptyList()
    var paints = 0

    override fun scrollToPage(page: Int) {
        calls += "page $page"
    }

    override fun scrollTo(
        page: Int,
        box: PageBox,
    ) {
        calls += "to $page ${box.left.toInt()},${box.top.toInt()}"
    }

    override fun paint(areas: List<Painted>) {
        painted = areas
        paints++
    }

    override fun clearSelection() {
        calls += "clear"
    }
}
