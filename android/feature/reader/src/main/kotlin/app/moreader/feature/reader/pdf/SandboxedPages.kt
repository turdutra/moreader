package app.moreader.feature.reader.pdf

import android.graphics.RectF
import androidx.core.util.size
import androidx.pdf.PdfDocument

/** [PdfPages] of a document of `androidx.pdf`: every call goes to the isolated process that parses the file. */
internal class SandboxedPages(
    private val document: PdfDocument,
) : PdfPages {
    override val pageCount: Int get() = document.pageCount

    override suspend fun text(page: Int): String =
        document
            .getPageContent(page)
            ?.textContents
            ?.joinToString("\n") { it.text }
            .orEmpty()

    override suspend fun find(
        pages: IntRange,
        query: String,
    ): Map<Int, List<PageMatch>> {
        val found = document.searchDocument(query, pages)
        return (0 until found.size).associate { i ->
            found.keyAt(i) to found.valueAt(i).map { match -> PageMatch(match.textStartIndex, match.bounds.map(::box)) }
        }
    }

    override suspend fun links(page: Int): List<PageLink> {
        val links = document.getPageLinks(page)
        return links.gotoLinks.map { PageLink(it.bounds.map(::box), page = it.destination.pageNumber) } +
            links.externalLinks.map { PageLink(it.bounds.map(::box), url = it.uri.toString()) }
    }

    private fun box(rect: RectF) = PageBox(rect.left, rect.top, rect.right, rect.bottom)
}
