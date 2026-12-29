package app.moreader.data.repo

import androidx.paging.PagingSource
import androidx.paging.PagingState
import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.model.LibraryCard
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.IOException

/** One page of the server's list, as cards. */
internal class ServerPage<T : LibraryCard>(
    /** Without those the phone leaves out. */
    val cards: List<T>,
    /** How many the server sent, which is what the offset moves by. */
    val received: Int,
    val total: Long,
)

/**
 * Pages of a list of the Library by offset. When the server cannot be reached the same page is served from what is
 * stored instead and [onOffline] is told, so the library stays browsable (and searchable) with what was loaded before.
 * A card is told apart by its [LibraryCard.cardKey].
 */
internal open class CardPagingSource<T : LibraryCard>(
    /** Asks the server, and stores what it says. */
    private val fetch: suspend (offset: Int, limit: Int) -> ServerPage<T>,
    /** The keys of everything stored that the search and filter leave, in the order of the list. */
    private val cached: suspend () -> List<Any>,
    /** The stored cards of some keys, in their order; one that left the store is missing. */
    private val rows: suspend (List<Any>) -> List<T>,
    /** Whether anything was ever stored. */
    private val hasStored: suspend () -> Boolean,
    private val onOffline: (Boolean) -> Unit,
    private val onUnauthorized: () -> Unit,
    /** Only what is stored on the device: what shows while the server is being asked. */
    private val cacheOnly: Boolean = false,
    /** How far into the list this source has loaded. */
    private val onLoaded: (Int) -> Unit = {},
) : PagingSource<Int, T>() {
    /**
     * The cards already given out by this source. The order can change between two pages (recently read, rating, another
     * device reading meanwhile) and the grid is keyed by card: none is given twice.
     */
    private val emitted = HashSet<Any>()

    /** The one given out last. */
    private var last: Any? = null

    // Always restart from the top: pages are keyed by offset and nothing is loaded in front of a key.
    override fun getRefreshKey(state: PagingState<Int, T>): Int? = null

    // Paging asks on the main thread, where neither the mapping of a page nor the order of the stored list belongs.
    override suspend fun load(params: LoadParams<Int>): LoadResult<Int, T> = withContext(Dispatchers.Default) { read(params) }

    private suspend fun read(params: LoadParams<Int>): LoadResult<Int, T> {
        var offset = params.key ?: 0
        // The stored list can give as much as was on screen; the server has a limit per request.
        if (cacheOnly) return cachedPage(offset, params.loadSize.coerceAtLeast(1))
        val limit = params.loadSize.coerceIn(1, MAX_PAGE)
        return try {
            // A page that is filtered away entirely would leave nothing to scroll to: take the next one.
            var shown: List<T>
            var next: Int?
            do {
                val page = fetch(offset, limit)
                offset += page.received
                shown = page.cards.filterNot { it.cardKey in emitted }.distinctBy { it.cardKey }
                next = offset.takeUnless { page.received == 0 || it >= page.total }
            } while (shown.isEmpty() && next != null)
            onOffline(false)
            onLoaded(offset)
            given(shown)
            LoadResult.Page(data = shown, prevKey = null, nextKey = next)
        } catch (e: IOException) {
            fromCache(offset, limit, e)
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            if (e.status >= 500) fromCache(offset, limit, e) else LoadResult.Error(e)
        } catch (e: BadResponseException) {
            fromCache(offset, limit, e)
        }
    }

    private suspend fun fromCache(
        offset: Int,
        limit: Int,
        cause: Exception,
    ): LoadResult<Int, T> {
        val keys = cachedAfter(offset, limit)
        if (keys.isEmpty() && offset == 0 && !hasStored()) {
            // Nothing was ever loaded: an error with a retry button beats an empty library.
            return LoadResult.Error(cause)
        }
        onOffline(true)
        return page(keys, offset, limit)
    }

    private suspend fun cachedPage(
        offset: Int,
        limit: Int,
    ) = page(cachedAfter(offset, limit), offset, limit)

    /**
     * The next stored cards: those after the last one given out, wherever it stands now, else from [offset]. Never one
     * that was given out already.
     */
    private suspend fun cachedAfter(
        offset: Int,
        limit: Int,
    ): List<Any> {
        val all = cached()
        val at = last?.let(all::indexOf) ?: -1
        val page = ArrayList<Any>(limit)
        var next = if (at >= 0) at + 1 else offset
        while (next < all.size && page.size < limit) all[next++].let { if (it !in emitted) page += it }
        return page
    }

    private suspend fun page(
        keys: List<Any>,
        offset: Int,
        limit: Int,
    ): LoadResult<Int, T> {
        // One that left the store since the order was made is passed over.
        val found = rows(keys)
        onLoaded(offset + keys.size)
        given(found)
        keys.lastOrNull()?.let { last = it }
        return LoadResult.Page(
            data = found,
            prevKey = null,
            nextKey = if (keys.size < limit) null else offset + keys.size,
        )
    }

    private fun given(cards: List<T>) {
        cards.forEach { emitted += it.cardKey }
        cards.lastOrNull()?.let { last = it.cardKey }
    }

    private companion object {
        const val MAX_PAGE = 200
    }
}
