package app.moreader.data.repo

import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.READING_ORDER
import app.moreader.data.library.SeriesSort
import app.moreader.data.library.SortKey
import app.moreader.data.library.groupEntries
import app.moreader.data.library.ofSeries
import app.moreader.data.phone.LocalBooks
import app.moreader.data.phone.LocalBooks.Companion.matching
import app.moreader.data.phone.PhoneIds
import app.moreader.data.sync.HiddenRepository
import app.moreader.data.sync.LibraryVisibilityRepository
import app.moreader.data.sync.OutboxKinds
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import java.io.IOException

/**
 * What "everything that matches" and "all volumes of these series" are (ADR 0028): asked of the server, else taken from
 * what is stored on the device.
 */
class SelectionRepository(
    private val api: MoreaderApi,
    private val library: LibraryRepository,
    private val series: SeriesRepository,
    private val hidden: HiddenRepository,
    private val visibility: LibraryVisibilityRepository? = null,
    private val local: LocalBooks? = null,
    private val onUnauthorized: () -> Unit = {},
) {
    /** The books of the Books view under this search and filter, in its order, phone books at the end. */
    suspend fun bookIds(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort,
    ): List<Long> {
        val words = query.orEmpty()
        val source = local
        if (filter.onPhone && source != null) {
            return withContext(Dispatchers.Default) {
                val order = sort.comparator
                source
                    .onThisPhone(filter.showHidden)
                    .first()
                    .matching(words, filter)
                    .sortedWith { a, b -> order.compare(a.sorting, b.sorting) }
                    .map { it.id }
            }
        }
        val server =
            orNull(filter) {
                // A shelf's own order is not one `/works/ids` has, and the order of the ids does not matter here.
                val wire = sort.takeIf { it != LibrarySort.DEFAULT && it.key != SortKey.Shelf }?.wire
                api.workIds(query, filter.serverFilter(), filter.showHidden, wire).ids
            } ?: library.cachedIds(query, filter, sort)
        return withContext(Dispatchers.Default) {
            val out = leftOut(filter)
            val phone =
                source
                    ?.phoneBooks()
                    ?.first()
                    ?.matching(words, filter)
                    ?.map { it.id }
                    .orEmpty()
            server.filterNot { it in out } + phone
        }
    }

    /**
     * The books of the Library of cards (ADR 0034) under this search and filter, a series' together, phone books at the
     * end.
     */
    suspend fun entryBookIds(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort,
    ): List<Long> {
        val words = query.orEmpty()
        val source = local
        if (filter.onPhone && source != null) {
            return withContext(Dispatchers.Default) {
                val here =
                    source
                        .onThisPhone(filter.showHidden)
                        .first()
                        .matching(words, filter, inSeriesName = true)
                groupEntries(here.map { it.sorting }, sort).flatMap { it.bookIds }
            }
        }
        val server =
            orNull(filter) {
                // A shelf's own order is not one `/works/ids` has, and the order of the ids does not matter here.
                val wire = sort.takeIf { it != LibrarySort.DEFAULT && it.key != SortKey.Shelf }?.wire
                api.libraryIds(query, filter.serverFilter(), filter.showHidden, wire).ids
            } ?: library.cachedEntryIds(query, filter, sort)
        return withContext(Dispatchers.Default) {
            val out = leftOut(filter)
            val phone =
                source
                    ?.phoneBooks()
                    ?.first()
                    ?.matching(words, filter)
                    ?.map { it.id }
                    .orEmpty()
            server.filterNot { it in out } + phone
        }
    }

    /** The books a series card stands for under this search and filter. */
    suspend fun seriesBooks(
        query: String?,
        filter: LibraryFilter,
        seriesId: Long,
    ): List<Long> {
        val source = local
        if (filter.onPhone && source != null) {
            return withContext(Dispatchers.Default) {
                source
                    .onThisPhone(filter.showHidden)
                    .first()
                    .matching(query.orEmpty(), filter, inSeriesName = true)
                    .map { it.sorting }
                    .filter { it.seriesId == seriesId }
                    .sortedWith(READING_ORDER)
                    .map { it.id }
            }
        }
        val server =
            orNull(filter) { api.libraryIds(query, filter.ofSeries(seriesId), filter.showHidden, null).ids }
                ?: library.cachedSeriesBooks(query, filter, seriesId)
        val out = leftOut(filter)
        return server.filterNot { it in out }
    }

    /** What was hidden or unticked here may not have reached the server yet. */
    private suspend fun leftOut(filter: LibraryFilter): Set<Long> =
        if (filter.showHidden) emptySet() else hidden.hiddenIds() + visibility?.observeExcludedWorkIds()?.first().orEmpty()

    /** The series of the Series view; with a filter, those with a book it leaves. */
    suspend fun seriesIds(
        query: String?,
        filter: LibraryFilter,
        sort: SeriesSort,
    ): List<Long> {
        if (!filter.onPhone) {
            val wire = sort.takeIf { it != SeriesSort() }?.wire
            orNull(filter) { api.seriesIds(query, filter.serverFilter(), filter.showHidden, wire).ids }?.let { return it }
        }
        val all = storedSeriesIds(query, filter, sort)
        if (!filter.narrows) return all
        val matching = matchingSeries(filter)
        return all.filter { it in matching }
    }

    private suspend fun matchingSeries(filter: LibraryFilter): Set<Long> {
        val source = local
        return if (filter.onPhone && source != null) {
            withContext(Dispatchers.Default) {
                source
                    .onThisPhone(filter.showHidden)
                    .first()
                    .matching("", filter)
                    .mapNotNullTo(HashSet()) { it.series?.id }
            }
        } else {
            library.matchingWorks(filter).perSeries.keys
        }
    }

    private suspend fun storedSeriesIds(
        query: String?,
        filter: LibraryFilter,
        sort: SeriesSort,
    ): List<Long> {
        series.cachedPage(query, filter.showHidden, sort)?.let { page -> return page.items.map { it.id } }
        // The list was never opened: the series of the stored books, by name.
        return library
            .cachedWorks(LibraryFilter(showHidden = filter.showHidden))
            .filter { it.seriesId != null && (query == null || it.seriesName.orEmpty().contains(query, ignoreCase = true)) }
            .sortedBy { it.seriesName.orEmpty().lowercase() }
            .mapNotNull { it.seriesId }
            .distinct()
    }

    /**
     * All volumes of the series, series by series in reading order. Null: the server cannot be asked and the volumes of
     * at least one of them are not all stored here.
     */
    suspend fun volumes(
        seriesIds: List<Long>,
        includeHidden: Boolean,
    ): List<Long>? {
        val asked =
            orNull {
                seriesIds.chunked(OutboxKinds.BATCH_SIZE).flatMap { api.seriesWorks(it, includeHidden).ids }
            }
        val found = asked ?: storedVolumes(seriesIds, includeHidden) ?: return null
        if (includeHidden) return found
        val out = hidden.hiddenIds()
        return found.filterNot { it in out }
    }

    private suspend fun storedVolumes(
        seriesIds: List<Long>,
        includeHidden: Boolean,
    ): List<Long>? =
        withContext(Dispatchers.Default) {
            val details = series.cachedVolumes(seriesIds)
            val counts =
                series
                    .cachedPage(null, includeHidden)
                    ?.items
                    ?.associate { it.id to it.workCount }
                    .orEmpty()
            val wanted = seriesIds.toHashSet()
            // The stored count leaves hidden volumes out unless asked for them: count the same of the stored books.
            val counted =
                if (includeHidden) {
                    null
                } else {
                    library.cachedIds(null, LibraryFilter(showHidden = false)).toHashSet()
                }
            val cached =
                library
                    .cachedWorks(LibraryFilter(showHidden = true))
                    .filter { it.seriesId in wanted }
                    .groupBy { it.seriesId!! }
            val all = mutableListOf<Long>()
            for (id in seriesIds) {
                val here =
                    cached[id].orEmpty().sortedWith(
                        compareBy<app.moreader.data.db.WorkKeys> { it.seriesIndex ?: Double.MAX_VALUE }.thenBy {
                            Mappers.sortKey(
                                it.title,
                            )
                        },
                    )
                val listed = details[id]
                if (listed != null) {
                    // A stored page leaves hidden volumes out; the stored books still know them.
                    all += listed
                    if (includeHidden) all += here.map { it.id }.filterNot { it in listed }
                } else {
                    val expected = counts[id] ?: return@withContext null
                    if (here.count { counted == null || it.id in counted } < expected) return@withContext null
                    all += here.map { it.id }
                }
            }
            all.distinct()
        }

    /** [ids] (the books of a shelf) without what the Library leaves out: hidden and unticked, unless shown. */
    suspend fun shownOf(
        ids: List<Long>,
        filter: LibraryFilter,
    ): List<Long> {
        val out = leftOut(filter)
        return ids.filterNot { it in out }
    }

    /** What the stored library lists: what shows while a change of a shelf waits to be sent. */
    suspend fun storedBooks(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort,
    ): List<Long> = shownOf(library.cachedEntryIds(query, filter, sort), filter)

    /** Phone books cannot be hidden or put in a folder. */
    fun serverBooks(ids: Collection<Long>): List<Long> = ids.filterNot(PhoneIds::isPhone)

    /**
     * Null when the server cannot answer this: away, failing, older than these routes, or asked about a [filter] with a
     * shelf it does not know yet.
     */
    private suspend fun <T> orNull(
        filter: LibraryFilter? = null,
        block: suspend () -> T,
    ): T? =
        if (filter?.localOnly == true) {
            null
        } else {
            answered(block)
        }

    private suspend fun <T> answered(block: suspend () -> T): T? =
        try {
            block()
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            // An older server takes "ids" for a book's id (400) or has no such method (405).
            if (e.status !in NO_ROUTE && e.status < 500) throw e
            null
        } catch (_: IOException) {
            null
        } catch (_: BadResponseException) {
            null
        }

    private companion object {
        val NO_ROUTE = setOf(400, 404, 405)
    }
}
