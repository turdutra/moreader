package app.moreader.comic

import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.feature.comic.PageInfo
import app.moreader.feature.comic.PageSource
import app.moreader.marks.timed
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.IOException

/**
 * The comic reader's pages from the server (ADR 0012). The page model is the URL as a string: the same
 * arguments give an equal string, so the reader's preloaded pages hit Coil's caches, and the
 * app's authenticated image loader adds the bearer token.
 *
 * When it is known how many pages there are ([expect]), [pages] does not wait for the list: to make it the server has to
 * open the archive, which can take seconds, and it says little more than that number. The list is asked for all the same,
 * and [confirmed] brings it.
 */
class ApiPageSource(
    private val api: MoreaderApi,
    private val itemId: Long,
) : PageSource {
    private val asking = Mutex()

    @Volatile
    private var known: List<PageInfo>? = null

    @Volatile
    private var count: Int? = null

    /** The server counted [pages] when it scanned the file. Of no use when [startPage] (1-based) is beyond them. */
    fun expect(
        pages: Int?,
        startPage: Int,
    ) {
        count = pages?.takeIf { it > 0 && it >= startPage }
    }

    /** The reader goes to [page]: with fewer pages counted, the list is waited for. */
    fun reach(page: Int) = expect(count, page)

    /** The server's list. Asked for once: whoever opens the comic asks while the rest loads, and the reader gets the same answer. */
    suspend fun list(): List<PageInfo> =
        asking.withLock {
            known ?: timed({ "comic.list item=$itemId" }) { api.pages(itemId) }
                .pages
                .map { PageInfo(index = it.index, name = it.name, width = it.width, height = it.height) }
                .also { known = it }
        }

    override suspend fun pages(): List<PageInfo> =
        known ?: count?.let { n -> List(n) { PageInfo(index = it, name = "") } } ?: list()

    override suspend fun confirmed(): List<PageInfo>? =
        try {
            list()
        } catch (_: IOException) {
            null
        } catch (_: ApiException) {
            null // Whoever opened the comic asks too, and closes it when it is not the user's any more.
        } catch (_: BadResponseException) {
            null
        }

    override fun imageRequest(
        index: Int,
        maxWidthPx: Int,
    ): Any = api.pageUrl(itemId, index, maxWidthPx).toString()
}
