package app.moreader.comic

import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.PageInfoDto
import app.moreader.feature.comic.PageInfo
import app.moreader.feature.comic.PageSource
import app.moreader.marks.timed
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** The server's page as the reader knows it. */
fun PageInfoDto.toPageInfo() = PageInfo(index = index, name = name, width = width, height = height, hidden = hidden)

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

    private val known = MutableStateFlow<List<PageInfo>?>(null)

    @Volatile
    private var count: Int? = null

    /** The server counted [pages] when it scanned the file. Of no use when [startPage] (1-based) is beyond them. */
    fun expect(
        pages: Int?,
        startPage: Int,
    ) {
        count = pages?.takeIf { it > 0 && it >= startPage }
    }

    /** The list was got before the comic was opened: it is not asked for again. */
    fun have(pages: List<PageInfo>) {
        known.value = pages
    }

    /** The reader goes to [page]: with fewer pages counted, the list is waited for. */
    fun reach(page: Int) = expect(count, page)

    /** The server's list. Asked for once: whoever opens the comic asks while the rest loads, and the reader gets the same answer. */
    suspend fun list(): List<PageInfo> =
        asking.withLock {
            known.value ?: timed({ "comic.list item=$itemId" }) { api.pages(itemId) }
                .pages
                .map { it.toPageInfo() }
                .also { known.value = it }
        }

    override suspend fun pages(): List<PageInfo> =
        known.value ?: count?.let { n -> List(n) { PageInfo(index = it, name = "") } } ?: list()

    /** Waits for the list and does not ask for it: whoever opened the comic does, after its page (ADR 0035). */
    override suspend fun confirmed(): List<PageInfo> = known.filterNotNull().first()

    override fun imageRequest(
        index: Int,
        maxWidthPx: Int,
    ): Any = api.pageUrl(itemId, index, maxWidthPx).toString()
}
