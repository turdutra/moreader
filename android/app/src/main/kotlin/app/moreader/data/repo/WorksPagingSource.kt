package app.moreader.data.repo

import androidx.paging.PagingSource
import androidx.paging.PagingState
import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.LibraryDao
import app.moreader.data.db.WorkEntity
import app.moreader.data.model.ItemKind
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
    private val kind: ItemKind?,
    private val onOffline: (Boolean) -> Unit,
    private val onUnauthorized: () -> Unit,
    private val clock: () -> Long,
    private val includeHidden: Boolean = false,
    /** The libraries the user unticked: their books are left out here too, before the server knows. */
    private val hiddenLibraries: Set<Long> = emptySet(),
) : PagingSource<Int, WorkSummary>() {
    // Always restart from the top: pages are keyed by offset and nothing is loaded in front of a key.
    override fun getRefreshKey(state: PagingState<Int, WorkSummary>): Int? = null

    override suspend fun load(params: LoadParams<Int>): LoadResult<Int, WorkSummary> {
        var offset = params.key ?: 0
        val limit = params.loadSize.coerceIn(1, MAX_PAGE)
        return try {
            // A page that is filtered away entirely would leave nothing to scroll to: take the next one.
            var shown: List<WorkEntity>
            var next: Int?
            do {
                val page = api.listWorks(limit, offset, query, kind, includeHidden)
                val entities = page.items.map { mappers.toEntity(it, clock()) }
                dao.upsertWorks(entities)
                offset += page.items.size
                shown = entities.filterIndexed { i, _ -> !onlyIn(page.items[i].libraryIds, hiddenLibraries) }
                next = offset.takeUnless { page.items.isEmpty() || it >= page.total }
            } while (shown.isEmpty() && next != null)
            onOffline(false)
            LoadResult.Page(data = shown.map(mappers::toModel), prevKey = null, nextKey = next)
        } catch (e: IOException) {
            fromCache(offset, limit, e)
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            LoadResult.Error(e)
        } catch (e: BadResponseException) {
            LoadResult.Error(e)
        }
    }

    private suspend fun fromCache(
        offset: Int,
        limit: Int,
        cause: IOException,
    ): LoadResult<Int, WorkSummary> {
        val cached = dao.rawWorks(WorkQueries.page(serverId, query, kind, limit, offset, includeHidden))
        if (cached.isEmpty() && offset == 0 && dao.rawWorks(WorkQueries.page(serverId, null, null, 1, 0)).isEmpty()) {
            // Nothing was ever loaded: an error with a retry button beats an empty library.
            return LoadResult.Error(cause)
        }
        onOffline(true)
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
