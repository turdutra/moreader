package app.moreader.data.repo

import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.WorkPageDto
import app.moreader.data.db.LibraryDao
import app.moreader.data.db.WorkEntity
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.WorkSummary

/**
 * Pages of `GET /works` by offset ([CardPagingSource]). Every page that arrives is written to the cache, which is what is
 * served when the server cannot be reached.
 */
internal class WorksPagingSource(
    api: MoreaderApi,
    dao: LibraryDao,
    mappers: Mappers,
    serverId: Long,
    query: String?,
    filter: LibraryFilter,
    /** The ids of everything cached that the search and [filter] leave, in the order of the list. */
    cached: suspend () -> List<Long>,
    onOffline: (Boolean) -> Unit,
    onUnauthorized: () -> Unit,
    clock: () -> Long,
    includeHidden: Boolean = false,
    /** The server's `sort`; null: by title. */
    sort: String? = null,
    /** The libraries the user unticked: their books are left out here too, before the server knows. */
    hiddenLibraries: Set<Long> = emptySet(),
    /** Only what is stored on the device: what shows while the server is being asked. */
    cacheOnly: Boolean = false,
    /** The first page, when it was already fetched; taken once. */
    first: () -> WorkPageDto? = { null },
    /** How far into the list this source has loaded. */
    onLoaded: (Int) -> Unit = {},
    /** The stored rows of some ids, in any order. */
    rows: suspend (List<Long>) -> List<WorkEntity> = { dao.worksByIds(serverId, it) },
) : CardPagingSource<WorkSummary>(
        fetch = { offset, limit ->
            val page = first().takeIf { offset == 0 } ?: api.listWorks(limit, offset, query, filter.serverFilter(), includeHidden, sort)
            val entities = page.items.map { mappers.toEntity(it, clock()) }
            dao.upsertWorks(entities)
            val shown = entities.filterIndexed { i, _ -> !onlyIn(page.items[i].libraryIds, hiddenLibraries) }
            ServerPage(shown.map(mappers::toModel), page.items.size, page.total)
        },
        cached = cached,
        rows = { keys ->
            val ids = keys.map { it as Long }
            val byId = ids.chunked(LibraryDao.QUERY_PART).flatMap { rows(it) }.associateBy { it.id }
            ids.mapNotNull(byId::get).map(mappers::toModel)
        },
        hasStored = { dao.hasWorks(serverId) },
        onOffline = onOffline,
        onUnauthorized = onUnauthorized,
        cacheOnly = cacheOnly,
        onLoaded = onLoaded,
    )

/** Whether a book is only in libraries the user unticked. */
internal fun onlyIn(
    libraries: List<Long>,
    hidden: Set<Long>,
) = libraries.isNotEmpty() && hidden.containsAll(libraries)
