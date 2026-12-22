package app.moreader.data.repo

import androidx.paging.PagingSource
import androidx.paging.PagingState
import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.WorkPageDto
import app.moreader.data.db.LibraryDao
import app.moreader.data.db.WorkEntity
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.WorkSummary
import java.io.IOException

/**
 * Pages of `GET /works` by offset. Every page that arrives is written to the cache; when the
 * server cannot be reached the same page is served from the cache instead and [onOffline] is told,
 * so the library stays browsable (and searchable) with what was loaded before.
 */
internal class WorksPagingSource(
    private val api: MoreaderApi,
    private val dao: LibraryDao,
    private val mappers: Mappers,
    private val serverId: Long,
    private val query: String?,
    private val filter: LibraryFilter,
    /** Everything cached that the search and [filter] leave, by title. */
    private val cached: suspend () -> List<WorkEntity>,
    private val onOffline: (Boolean) -> Unit,
    private val onUnauthorized: () -> Unit,
    private val clock: () -> Long,
    private val includeHidden: Boolean = false,
    /** The server's `sort`; null: by title. */
    private val sort: String? = null,
    /** The libraries the user unticked: their books are left out here too, before the server knows. */
    private val hiddenLibraries: Set<Long> = emptySet(),
    /** Only what is stored on the device: what shows while the server is being asked. */
    private val cacheOnly: Boolean = false,
    /** The first page, when it was already fetched; taken once. */
    private val first: () -> WorkPageDto? = { null },
    /** How far into the list this source has loaded. */
    private val onLoaded: (Int) -> Unit = {},
) : PagingSource<Int, WorkSummary>() {
    /**
     * The ids already given out by this source. The order can change between two pages (recently read, rating, another
     * device reading meanwhile) and the grid is keyed by id: none is given twice.
     */
    private val emitted = LinkedHashSet<Long>()

    // Always restart from the top: pages are keyed by offset and nothing is loaded in front of a key.
    override fun getRefreshKey(state: PagingState<Int, WorkSummary>): Int? = null

    override suspend fun load(params: LoadParams<Int>): LoadResult<Int, WorkSummary> {
        var offset = params.key ?: 0
        // The stored list can give as much as was on screen; the server has a limit per request.
        if (cacheOnly) return cachedPage(offset, params.loadSize.coerceAtLeast(1))
        val limit = params.loadSize.coerceIn(1, MAX_PAGE)
        return try {
            // A page that is filtered away entirely would leave nothing to scroll to: take the next one.
            var shown: List<WorkEntity>
            var next: Int?
            do {
                val page = first().takeIf { offset == 0 } ?: api.listWorks(limit, offset, query, filter.serverFilter(), includeHidden, sort)
                val entities = page.items.map { mappers.toEntity(it, clock()) }
                dao.upsertWorks(entities)
                offset += page.items.size
                shown =
                    entities
                        .filterIndexed { i, _ -> !onlyIn(page.items[i].libraryIds, hiddenLibraries) }
                        .filterNot { it.id in emitted }
                        .distinctBy { it.id }
                next = offset.takeUnless { page.items.isEmpty() || it >= page.total }
            } while (shown.isEmpty() && next != null)
            onOffline(false)
            onLoaded(offset)
            shown.forEach { emitted += it.id }
            LoadResult.Page(data = shown.map(mappers::toModel), prevKey = null, nextKey = next)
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
    ): LoadResult<Int, WorkSummary> {
        val rows = cachedAfter(offset, limit)
        if (rows.isEmpty() && offset == 0 && dao.rawWorks(WorkQueries.all(serverId, null)).isEmpty()) {
            // Nothing was ever loaded: an error with a retry button beats an empty library.
            return LoadResult.Error(cause)
        }
        onOffline(true)
        return page(rows, offset, limit)
    }

    private suspend fun cachedPage(
        offset: Int,
        limit: Int,
    ) = page(cachedAfter(offset, limit), offset, limit)

    /**
     * The next stored books: those after the last one given out, wherever it stands now, else from [offset]. Never one
     * that was given out already.
     */
    private suspend fun cachedAfter(
        offset: Int,
        limit: Int,
    ): List<WorkEntity> {
        val all = cached()
        val last = emitted.lastOrNull()
        val at = if (last == null) -1 else all.indexOfFirst { it.id == last }
        return all
            .drop(if (at >= 0) at + 1 else offset)
            .filterNot { it.id in emitted }
            .take(limit)
    }

    private fun page(
        cached: List<WorkEntity>,
        offset: Int,
        limit: Int,
    ): LoadResult<Int, WorkSummary> {
        onLoaded(offset + cached.size)
        cached.forEach { emitted += it.id }
        return LoadResult.Page(
            data = cached.map(mappers::toModel),
            prevKey = null,
            nextKey = if (cached.size < limit) null else offset + cached.size,
        )
    }

    private fun onlyIn(
        libraries: List<Long>,
        hidden: Set<Long>,
    ) = libraries.isNotEmpty() && hidden.containsAll(libraries)

    private companion object {
        const val MAX_PAGE = 200
    }
}
