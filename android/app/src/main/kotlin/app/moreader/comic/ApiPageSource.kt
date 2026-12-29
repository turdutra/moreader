package app.moreader.comic

import app.moreader.data.api.MoreaderApi
import app.moreader.feature.comic.PageInfo
import app.moreader.feature.comic.PageSource
import app.moreader.marks.timed
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * The comic reader's pages from the server (ADR 0012). The page model is the URL as a string: the same
 * arguments give an equal string, so the reader's preloaded pages hit Coil's caches, and the
 * app's authenticated image loader adds the bearer token.
 */
class ApiPageSource(
    private val api: MoreaderApi,
    private val itemId: Long,
) : PageSource {
    private val asking = Mutex()
    private var known: List<PageInfo>? = null

    /** Asked for once: whoever opens the comic asks while the rest loads, and the reader gets the same answer. */
    override suspend fun pages(): List<PageInfo> =
        asking.withLock {
            known ?: timed({ "comic.list item=$itemId" }) { api.pages(itemId) }
                .pages
                .map { PageInfo(index = it.index, name = it.name, width = it.width, height = it.height) }
                .also { known = it }
        }

    override fun imageRequest(
        index: Int,
        maxWidthPx: Int,
    ): Any = api.pageUrl(itemId, index, maxWidthPx).toString()
}
