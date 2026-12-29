package app.moreader.data.repo

import androidx.paging.Pager
import androidx.paging.PagingConfig
import androidx.paging.PagingData
import androidx.paging.PagingSource
import app.moreader.comic.KnownComic
import app.moreader.comic.KnownComics
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.CandidateDto
import app.moreader.data.api.EmptiedTrashDto
import app.moreader.data.api.FileDto
import app.moreader.data.api.LibraryPageDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.RestoredEntryDto
import app.moreader.data.api.SeriesSummaryDto
import app.moreader.data.api.SourceInfoDto
import app.moreader.data.api.TrashListDto
import app.moreader.data.api.WorkDetailDto
import app.moreader.data.api.WorkPageDto
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.WorkEntity
import app.moreader.data.db.WorkKeys
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadState
import app.moreader.data.library.KeptAnswer
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibraryGroup
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.Membership
import app.moreader.data.library.READING_ORDER
import app.moreader.data.library.SavedRule
import app.moreader.data.library.SortKey
import app.moreader.data.library.SortValues
import app.moreader.data.library.groupEntries
import app.moreader.data.library.ofSeries
import app.moreader.data.library.seriesCondition
import app.moreader.data.library.seriesValues
import app.moreader.data.model.Candidate
import app.moreader.data.model.CandidateSearch
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.LibraryCard
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.SeriesDetail
import app.moreader.data.model.SeriesEntry
import app.moreader.data.model.SeriesVolume
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.model.WorkSummary
import app.moreader.data.net.Reachability
import app.moreader.data.phone.LocalBooks.Companion.matching
import app.moreader.data.sync.ProgressStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive
import java.io.File
import java.io.IOException
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap

/**
 * The library of the signed-in server, local first (ADR 0015): what is cached shows at once and the API refreshes it.
 */
class LibraryRepository(
    private val session: ActiveSession,
    private val api: MoreaderApi,
    private val db: MoreaderDatabase,
    private val onUnauthorized: () -> Unit,
    /** Positions, read through Room when the server cannot be reached (phase 7). */
    private val progress: ProgressStore? = null,
    json: Json = ApiJson,
    private val clock: () -> Long = System::currentTimeMillis,
    /** Whether the server answers; screens load again when it is back. */
    val reachability: Reachability? = null,
    private val downloads: DownloadManager? = null,
    /** Books kept from reading them online: they open without the server too. */
    private val booksDir: File? = null,
    private val recentFiles: RecentFiles? = null,
) : KnownComics {
    private val dao = db.library()
    private val personal = db.personal()
    private val mappers = Mappers(session.serverId, api, json)
    private val _offline = MutableStateFlow(false)
    private val loaded = ConcurrentHashMap<List<Any?>, Int>()

    /** True while the last page of works came from the cache because the server was unreachable. */
    val offline: StateFlow<Boolean> = _offline

    /**
     * The grid. What is stored shows at once, and the server's answer replaces it when it comes: the screen never
     * waits for the network unless nothing is stored.
     */
    fun works(
        query: String?,
        filter: LibraryFilter = LibraryFilter.NONE,
        /** Unticked libraries: their books are filtered out here too (offline, or before the server knows). */
        hiddenLibraries: Set<Long> = emptySet(),
        sort: LibrarySort = LibrarySort.DEFAULT,
        /** List what is stored and do not ask: the server has not heard of a change the filter looks at. */
        storedOnly: Boolean = false,
    ): Flow<PagingData<WorkSummary>> {
        // An older server is never asked for an order it does not have; by title is what it does unasked.
        val wire = sort.takeIf { it != LibrarySort.DEFAULT }?.wire
        val includeHidden = filter.showHidden
        return paged<WorkSummary, WorkPageDto>(
            list = listOf(query, filter, hiddenLibraries, sort),
            ask = { limit, offset -> api.listWorks(limit, offset, query, filter.serverFilter(), includeHidden, wire) },
            sizeOf = { it.items.size },
            totalOf = { it.total },
            join = { all, next -> all.copy(total = next.total, items = all.items + next.items) },
            storedList = { storedWorks(query, filter, sort) },
            storedOnly = storedOnly || filter.localOnly,
        ) { cacheOnly, first, known, onOffline, onLoaded ->
            WorksPagingSource(
                api,
                dao,
                mappers,
                session.serverId,
                query,
                filter,
                { known().keys.map { it as Long } },
                onOffline = onOffline,
                onUnauthorized = onUnauthorized,
                clock = clock,
                includeHidden = includeHidden,
                sort = wire,
                hiddenLibraries = if (includeHidden) emptySet() else hiddenLibraries,
                cacheOnly = cacheOnly,
                first = first,
                onLoaded = onLoaded,
                rows = { ids ->
                    val here = known()
                    dao.worksByIds(session.serverId, ids).map { it.withLocal(here.ratings, here.lastRead) }
                },
            )
        }
    }

    /**
     * The grid of a server that lists books and series together (ADR 0034): as [works], with a series card where two or
     * more books of a series match. The books of the series that come are fetched behind the list, so that the stored
     * library can put them together by itself.
     */
    fun entries(
        query: String?,
        filter: LibraryFilter = LibraryFilter.NONE,
        hiddenLibraries: Set<Long> = emptySet(),
        sort: LibrarySort = LibrarySort.DEFAULT,
        storedOnly: Boolean = false,
    ): Flow<PagingData<LibraryCard>> =
        channelFlow {
            val wire = sort.takeIf { it != LibrarySort.DEFAULT }?.wire
            val includeHidden = filter.showHidden
            val wanted = Channel<List<SeriesSummaryDto>>(Channel.UNLIMITED)
            launch(Dispatchers.Default) { for (series in wanted) keepSeriesBooks(series) }
            paged<LibraryCard, LibraryPageDto>(
                list = listOf(ENTRIES, query, filter, hiddenLibraries, sort),
                ask = { limit, offset -> api.listLibrary(limit, offset, query, filter.serverFilter(), includeHidden, wire) },
                sizeOf = { it.items.size },
                totalOf = { it.total },
                join = { all, next -> all.copy(total = next.total, items = all.items + next.items) },
                storedList = { storedEntries(query, filter, sort) },
                storedOnly = storedOnly || filter.localOnly,
            ) { cacheOnly, first, known, onOffline, onLoaded ->
                CardPagingSource(
                    fetch = { offset, limit ->
                        val page =
                            first().takeIf { offset == 0 }
                                ?: api.listLibrary(limit, offset, query, filter.serverFilter(), includeHidden, wire)
                        val series = page.items.mapNotNull { it.series }
                        if (series.isNotEmpty()) wanted.trySend(series)
                        ServerPage(
                            serverCards(page, if (includeHidden) emptySet() else hiddenLibraries, includeHidden, sort),
                            page.items.size,
                            page.total,
                        )
                    },
                    cached = { known().keys },
                    rows = { known().rows(it) },
                    hasStored = { dao.hasWorks(session.serverId) },
                    onOffline = onOffline,
                    onUnauthorized = onUnauthorized,
                    cacheOnly = cacheOnly,
                    onLoaded = onLoaded,
                )
            }.collect { send(it) }
        }

    /** The cards of the server's page; its books are stored on the way. */
    private suspend fun serverCards(
        page: LibraryPageDto,
        hiddenLibraries: Set<Long>,
        includeHidden: Boolean,
        sort: LibrarySort,
    ): List<LibraryCard> {
        val books = page.items.mapNotNull { it.work }
        val entities = books.map { mappers.toEntity(it, clock()) }
        dao.upsertWorks(entities)
        val byId = entities.associateBy { it.id }
        // Where a phone book goes is told by the name for these orders; the others need the series' books.
        val byName = sort.key == SortKey.Title || sort.key == SortKey.Series
        val stored =
            if (byName) emptyMap() else membersOf(page.items.mapNotNull { it.series?.id }, includeHidden)
        return page.items.mapNotNull { entry ->
            val work = entry.work
            if (work != null) {
                byId
                    .getValue(work.id)
                    .takeUnless { onlyIn(work.libraryIds, hiddenLibraries) }
                    ?.let(mappers::toModel)
            } else {
                entry.series?.let { dto ->
                    val values =
                        if (byName) {
                            SortValues(dto.id, dto.name, seriesId = dto.id, seriesName = dto.name)
                        } else {
                            stored[dto.id]?.let { members ->
                                val read = members.map { mappers.toModel(it).sorting }.sortedWith(READING_ORDER)
                                seriesValues(dto.id, read)
                            }
                        }
                    SeriesEntry(
                        id = dto.id,
                        name = dto.name,
                        workCount = dto.workCount.toInt(),
                        matchingCount = (dto.matchingCount ?: dto.workCount).toInt(),
                        finishedCount = dto.finishedCount.toInt(),
                        coverUrl = dto.coverUrl?.let(mappers::thumbUrl),
                        sorting = values,
                        kinds = dto.kinds.filter { it != ItemKind.Unknown },
                    )
                }
            }
        }
    }

    /** The series whose books were fetched since the app started. */
    private val keptSeries: MutableSet<Long> = ConcurrentHashMap.newKeySet()

    /**
     * Stores all books of [series]: a card stands for them, the server's page does not list them, and the stored library
     * needs them. Once a run of the app, and again when a series has more books than are stored. Silent when it fails.
     */
    private suspend fun keepSeriesBooks(series: List<SeriesSummaryDto>) {
        val stored =
            series
                .map { it.id }
                .chunked(QUERY_PART)
                .flatMap { dao.seriesSizes(session.serverId, it) }
                .associate { it.id to it.books }
        val want = series.filter { it.id !in keptSeries || (stored[it.id] ?: 0) < it.workCount }.map { it.id }
        try {
            for (part in want.chunked(SERIES_PART)) {
                val filter = buildJsonObject { put("any", buildJsonArray { part.forEach { add(seriesCondition(it)) } }) }
                var offset = 0
                do {
                    val page = api.listWorks(MATCH_PAGE, offset, null, filter, includeHidden = true)
                    dao.upsertWorks(page.items.map { mappers.toEntity(it, clock()) })
                    offset += page.items.size
                } while (page.items.isNotEmpty() && offset < page.total)
                keptSeries += part
            }
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
        } catch (_: IOException) {
            // the next page asks again
        } catch (_: BadResponseException) {
            // likewise
        }
    }

    /** What is stored of each series' books, hidden and unticked ones only if [includeHidden]. */
    private suspend fun membersOf(
        seriesIds: List<Long>,
        includeHidden: Boolean,
    ): Map<Long, List<WorkEntity>> =
        seriesIds
            .chunked(QUERY_PART)
            .flatMap { dao.rawWorks(WorkQueries.ofSeries(session.serverId, it, includeHidden)) }
            .groupBy { it.seriesId!! }

    /**
     * A list paged from the server, with the stored one in front of it while the server is asked. [source] makes the
     * paging source of one pager: stored only, the server's answer already at hand, the stored list, and who to tell
     * whether the server was away and how far it was read.
     */
    private fun <T : LibraryCard, P> paged(
        list: List<Any?>,
        ask: suspend (limit: Int, offset: Int) -> P,
        sizeOf: (P) -> Int,
        totalOf: (P) -> Long,
        join: (P, P) -> P,
        storedList: suspend () -> StoredList<T>,
        storedOnly: Boolean,
        source: (
            cacheOnly: Boolean,
            first: () -> P?,
            known: suspend () -> StoredList<T>,
            onOffline: (Boolean) -> Unit,
            onLoaded: (Int) -> Unit,
        ) -> PagingSource<Int, T>,
    ): Flow<PagingData<T>> {
        fun pager(
            cacheOnly: Boolean = false,
            first: P? = null,
            /** The stored list, for the first source of this pager; each later one puts it together again. */
            known: StoredList<T>? = null,
        ): Flow<PagingData<T>> {
            var seed = first
            var ready = known
            // How far each list was read: a new one loads at least as far, so what is on screen stays where it is.
            val initial = maxOf(PAGE_SIZE, if (cacheOnly) loaded[list] ?: 0 else 0)
            return Pager(
                PagingConfig(pageSize = PAGE_SIZE, initialLoadSize = initial, enablePlaceholders = false),
            ) {
                var stored = ready.also { ready = null }

                suspend fun known(): StoredList<T> = stored ?: storedList().also { stored = it }
                source(
                    cacheOnly,
                    { seed.also { seed = null } },
                    ::known,
                    {
                        // The server's page has changed what is stored.
                        if (!it) stored = null
                        _offline.value = it
                    },
                    { loaded[list] = maxOf(loaded[list] ?: 0, it) },
                )
            }.flow
        }

        /** The server's list as far as the screen has read, as one page. */
        suspend fun answerUpTo(): P {
            var all = ask(PAGE_SIZE, 0)
            while (sizeOf(all) < (loaded[list] ?: 0) && sizeOf(all) < totalOf(all)) {
                val next = ask(MATCH_PAGE, sizeOf(all))
                if (sizeOf(next) == 0) break
                all = join(all, next)
            }
            return all
        }
        return channelFlow {
            val stored = storedList()
            if (storedOnly) {
                pager(cacheOnly = true, known = stored).collect { send(it) }
                return@channelFlow
            }
            if (stored.keys.isEmpty()) {
                pager().collect { send(it) }
                return@channelFlow
            }
            val local = launch { pager(cacheOnly = true, known = stored).collect { send(it) } }
            val answer =
                try {
                    answerUpTo()
                } catch (e: ApiException) {
                    if (e.isUnauthorized) onUnauthorized()
                    if (e.status >= 500) _offline.value = true
                    null
                } catch (_: IOException) {
                    _offline.value = true
                    null
                } catch (_: BadResponseException) {
                    _offline.value = true
                    null
                }
            if (answer != null) {
                _offline.value = false
                local.cancel()
                pager(first = answer).collect { send(it) }
            }
        }
    }

    /** What is on this phone of the server's books. Emits again when a download is done or gone, or the cache changes. */
    fun copies(): Flow<PhoneCopies> =
        combine(
            (downloads?.observeAll() ?: flowOf(emptyList()))
                .map { rows -> rows.filter { it.state == DownloadState.COMPLETE }.mapTo(HashSet()) { it.workId } }
                .distinctUntilChanged(),
            BookCache.changes,
        ) { downloaded, _ ->
            val cached = withContext(Dispatchers.IO) { booksDir?.let(BookCache::items).orEmpty().toList() }
            val opened = if (cached.isEmpty()) emptyList() else dao.worksOfItems(session.serverId, cached)
            PhoneCopies(downloaded, opened.toSet() - downloaded)
        }.distinctUntilChanged()

    /** The books that can be opened without the server: downloaded ones, and ebooks still in the cache from reading them. */
    fun onThisPhone(): Flow<Set<Long>> = copies().map { it.downloaded + it.temporary }

    /**
     * A downloaded book whose details were never cached (a "download all" of books not opened) gets them from its
     * manifest, so its page works with no server.
     */
    suspend fun restoreFromDownload(workId: Long) {
        val manager = downloads ?: return
        if (dao.observeDetail(session.serverId, workId).first() != null) return
        val work =
            manager
                .observeAll()
                .first()
                .filter { it.workId == workId }
                .firstNotNullOfOrNull { manager.manifest(it.itemId)?.work }
        if (work != null) save(work)
    }

    /**
     * The series that [workIds] (books on this phone) are in: what can be read of a series without the server. A
     * download whose book was never cached says its series in its manifest.
     */
    suspend fun seriesOf(workIds: Set<Long>): Set<Long> {
        val served = workIds.filter { it > 0 }
        val rows = served.chunked(QUERY_PART).flatMap { dao.seriesOfWorks(session.serverId, it) }
        val unknown = served - rows.map { it.workId }.toSet()
        unknown.forEach { restoreFromDownload(it) }
        val restored = unknown.chunked(QUERY_PART).flatMap { dao.seriesOfWorks(session.serverId, it) }
        return (rows + restored).mapNotNullTo(HashSet()) { it.seriesId }
    }

    /** How many stored books say nothing of their genres (and language): kept before the app knew them. */
    fun observeUnchecked(): Flow<Int> = dao.observeUnchecked(session.serverId)

    /** Asks the server about every book again. True once it answered for all of them. */
    suspend fun checkStoredBooks(): Boolean =
        try {
            var offset = 0
            do {
                val page = api.listWorks(MATCH_PAGE, offset, null, null, true)
                dao.upsertWorks(page.items.map { mappers.toEntity(it, clock()) })
                offset += page.items.size
            } while (page.items.isNotEmpty() && offset < page.total)
            // What it did not mention is no longer in the user's library.
            dao.markChecked(session.serverId)
            true
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            false
        } catch (_: IOException) {
            false
        } catch (_: BadResponseException) {
            false
        }

    /** A stored list: which cards, in what order, how to read them, and what the phone knows better than the last answer. */
    private class StoredList<T : LibraryCard>(
        val keys: List<Any>,
        val ratings: Map<Long, Int?>,
        val lastRead: Map<Long, Long>,
        /** The cards of some [keys], in their order; one that left the store is missing. */
        val rows: suspend (List<Any>) -> List<T> = { emptyList() },
    )

    /**
     * The stored books the search and [filter] leave, in [sort]'s order: what shows without the server. Only their ids:
     * the rows are read as they are scrolled to.
     */
    private suspend fun storedWorks(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort,
    ): StoredList<WorkSummary> =
        withContext(Dispatchers.Default) {
            val ratings = ratingsOf(db.journal().reviewsWithRemoved(session.serverId))
            val lastRead = lastReadOf(db.journal().workProgress(session.serverId))
            val order = sort.comparator
            val ids =
                storedKeys(query, filter, authors = sort.key == SortKey.Author)
                    .map { it.sorting(ratings, lastRead, mappers::filedAs) }
                    .sortedWith(order)
                    .map { it.id }
            StoredList(ids, ratings, lastRead)
        }

    /** The stored cards, put together by the rule of the server's list (ADR 0034). */
    private suspend fun storedEntries(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort,
    ): StoredList<LibraryCard> =
        withContext(Dispatchers.Default) {
            val ratings = ratingsOf(db.journal().reviewsWithRemoved(session.serverId))
            val lastRead = lastReadOf(db.journal().workProgress(session.serverId))
            val groups = storedGroups(query, filter, sort, ratings, lastRead)
            val byKey = groups.associateBy { group -> group.seriesId?.let(SeriesEntry::seriesKey) ?: group.values.id }
            StoredList(byKey.keys.toList(), ratings, lastRead) { keys ->
                storedCards(keys.mapNotNull(byKey::get), filter.showHidden, ratings, lastRead)
            }
        }

    private suspend fun storedGroups(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort,
        ratings: Map<Long, Int?>,
        lastRead: Map<Long, Long>,
    ): List<LibraryGroup> {
        val books =
            storedKeys(query, filter, authors = sort.key == SortKey.Author, inSeriesNames = true)
                .map { it.sorting(ratings, lastRead, mappers::filedAs) }
        return groupEntries(books, sort)
    }

    /** The rows of a page: what a series card shows is read for the page only. */
    private suspend fun storedCards(
        groups: List<LibraryGroup>,
        includeHidden: Boolean,
        ratings: Map<Long, Int?>,
        lastRead: Map<Long, Long>,
    ): List<LibraryCard> {
        val books =
            groups
                .filter { it.seriesId == null }
                .map { it.values.id }
                .chunked(QUERY_PART)
                .flatMap { dao.worksByIds(session.serverId, it) }
                .associateBy { it.id }
        val members = membersOf(groups.mapNotNull { it.seriesId }, includeHidden)
        val statuses = if (members.isEmpty()) emptyMap() else statusesOf(personal.allReadsWithRemoved(session.serverId))
        return groups.mapNotNull { group ->
            val series = group.seriesId
            if (series == null) {
                books[group.values.id]?.let { mappers.toModel(it.withLocal(ratings, lastRead)) }
            } else {
                members[series]?.let { seriesCard(series, it, group, statuses) }
            }
        }
    }

    private fun seriesCard(
        id: Long,
        members: List<WorkEntity>,
        group: LibraryGroup,
        statuses: Map<Long, ReadStatus?>,
    ): SeriesEntry {
        val read = inReadingOrder(members)
        return SeriesEntry(
            id = id,
            name = group.values.title,
            workCount = members.size,
            matchingCount = group.bookIds.size,
            finishedCount = members.count { statusOf(it.id, it.readStatus, statuses) == ReadStatus.Finished },
            coverUrl = read.firstNotNullOfOrNull { it.coverPath }?.let(mappers::thumbUrl),
            sorting = group.values,
            kinds = kindsOf(members),
        )
    }

    private fun inReadingOrder(members: List<WorkEntity>): List<WorkEntity> {
        val byId = members.associateBy { it.id }
        return members.map { mappers.toModel(it).sorting }.sortedWith(READING_ORDER).map { byId.getValue(it.id) }
    }

    /** The formats of some books, without repeats, in the order of their names. */
    private fun kindsOf(members: List<WorkEntity>): List<ItemKind> {
        val found = members.flatMapTo(HashSet()) { it.kinds.split(',') }
        return ItemKind.entries.filter { it != ItemKind.Unknown && it.wire in found }.sortedBy { it.wire }
    }

    /**
     * A series as far as its books are stored, for the series page of one that was never opened while the server is
     * away; null when none of its books is stored.
     */
    suspend fun storedSeries(seriesId: Long): SeriesDetail? =
        withContext(Dispatchers.Default) {
            val members = membersOf(listOf(seriesId), includeHidden = false)[seriesId] ?: return@withContext null
            val read = inReadingOrder(members)
            val statuses = statusesOf(personal.allReadsWithRemoved(session.serverId))
            val items = read
                .map { it.id }
                .chunked(QUERY_PART)
                .flatMap { dao.itemsOfWorks(session.serverId, it) }
                .groupBy { it.workId }
            val volumes =
                read.map { work ->
                    val here = items[work.id].orEmpty()
                    val present = here.filterNot { it.missing }
                    SeriesVolume(
                        workId = work.id,
                        itemId = (
                            present.firstOrNull {
                                it.kind == ItemKind.Comic.wire
                            } ?: present.firstOrNull() ?: here.firstOrNull()
                        )?.id,
                        title = work.title,
                        subtitle = work.subtitle,
                        volumeNumber = work.volumeNumber,
                        chapterNumber = work.chapterNumber,
                        kinds = kindsOf(listOf(work)),
                        missing = work.missing,
                        readStatus = statusOf(work.id, work.readStatus, statuses),
                        progressPercent = null,
                        coverUrl = work.coverPath?.let(mappers::thumbUrl),
                    )
                }
            SeriesDetail(
                id = seriesId,
                name = read.firstNotNullOfOrNull { it.seriesName }.orEmpty(),
                workCount = volumes.size,
                finishedCount = volumes.count { it.readStatus == ReadStatus.Finished },
                authors =
                    read
                        .flatMap { mappers.toModel(it).credited(ContributorRole.Author) }
                        .map { it.name }
                        .distinct(),
                genres = emptyList(),
                tags = emptyList(),
                ageRating = null,
                readingDirection = null,
                coverUrl = volumes.firstNotNullOfOrNull { it.coverUrl },
                volumes = volumes,
            )
        }

    /** The ids of the books [entries] would list from storage, in the order of its cards. */
    suspend fun cachedEntryIds(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort = LibrarySort.DEFAULT,
    ): List<Long> = cachedGroups(query, filter, sort).flatMap { it.bookIds }

    /** The stored books of a series that the search and [filter] leave, in reading order. */
    suspend fun cachedSeriesBooks(
        query: String?,
        filter: LibraryFilter,
        seriesId: Long,
    ): List<Long> =
        withContext(Dispatchers.Default) {
            storedKeys(query, filter, inSeriesNames = true)
                .filter { it.seriesId == seriesId }
                .map { it.sorting(emptyMap(), emptyMap(), mappers::filedAs) }
                .sortedWith(READING_ORDER)
                .map { it.id }
        }

    /**
     * The books of a series that [filter] leaves, for the series page opened from the Library: what is stored at once,
     * then the server's answer. Null: nothing is left out.
     */
    fun matchingOfSeries(
        seriesId: Long,
        filter: LibraryFilter,
    ): Flow<Set<Long>?> =
        flow {
            if (!filter.narrows) {
                emit(null)
                return@flow
            }
            val stored = cachedSeriesBooks(null, filter, seriesId)
            if (filter.localOnly) {
                emit(stored.toSet())
                return@flow
            }
            // With nothing stored of it, everything shows until the server says.
            emit(stored.takeIf { it.isNotEmpty() }?.toSet())
            try {
                emit(api.libraryIds(null, filter.ofSeries(seriesId), filter.showHidden, null).ids.toSet())
            } catch (e: ApiException) {
                if (e.isUnauthorized) onUnauthorized()
            } catch (_: IOException) {
                // the stored ones will do
            } catch (_: BadResponseException) {
                // likewise
            }
        }

    /**
     * The cards of "On this phone" (ADR 0034): [books], those that match, put together by the rule of the server's
     * list. A series card says how many books of the series are stored, on the phone or not.
     */
    suspend fun phoneCards(
        books: List<WorkSummary>,
        sort: LibrarySort,
        includeHidden: Boolean,
    ): List<LibraryCard> =
        withContext(Dispatchers.Default) {
            val byId = books.associateBy { it.id }
            val groups = groupEntries(books.map { it.sorting }, sort)
            val members = membersOf(groups.mapNotNull { it.seriesId }, includeHidden)
            val statuses = if (members.isEmpty()) emptyMap() else statusesOf(personal.allReadsWithRemoved(session.serverId))
            groups.mapNotNull { group ->
                val series = group.seriesId
                if (series == null) {
                    byId[group.values.id]
                } else {
                    val stored = members[series]
                    if (stored != null) {
                        seriesCard(series, stored, group, statuses)
                    } else {
                        val here = group.bookIds.mapNotNull(byId::get)
                        SeriesEntry(
                            id = series,
                            name = group.values.title,
                            workCount = here.size,
                            matchingCount = here.size,
                            finishedCount = here.count { it.readStatus == ReadStatus.Finished },
                            coverUrl = here.firstNotNullOfOrNull { it.coverUrl },
                            sorting = group.values,
                            kinds = here.flatMap { it.kinds }.distinct().sortedBy { it.wire },
                        )
                    }
                }
            }
        }

    private suspend fun cachedGroups(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort,
    ): List<LibraryGroup> =
        withContext(Dispatchers.Default) {
            val ratings = ratingsOf(db.journal().reviewsWithRemoved(session.serverId))
            val lastRead = lastReadOf(db.journal().workProgress(session.serverId))
            storedGroups(query, filter, sort, ratings, lastRead)
        }

    private suspend fun storedKeys(
        query: String?,
        filter: LibraryFilter,
        authors: Boolean = false,
        /** A word of the search may also be in the name of the book's series, as in the server's list of cards. */
        inSeriesNames: Boolean = false,
    ): List<WorkKeys> {
        val named =
            if (inSeriesNames && !query.isNullOrBlank()) {
                dao.seriesNames(session.serverId).map { it.id to it.name.orEmpty().lowercase(Locale.ROOT) }
            } else {
                emptyList()
            }
        val sql =
            WorkQueries.keys(session.serverId, query, filter.showHidden, authors) { word ->
                named.filter { word in it.second }.map { it.first }
            }
        val rows = dao.rawWorkKeys(sql)
        if (!filter.asksServer) return rows
        val statuses = statusesOf(personal.allReadsWithRemoved(session.serverId))
        val member = Membership.load(db, session.serverId, filter)
        // "On this phone" is not a question for the cache: those books are listed from their downloads.
        val here = filter.copy(onPhone = false, showHidden = true)
        return rows.filter { here.matches(member.add(it.facts(statuses), it.id)) }
    }

    /** The ids of the stored books the search and [filter] leave, in [sort]'s order. */
    suspend fun cachedIds(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort = LibrarySort.DEFAULT,
    ): List<Long> = storedWorks(query, filter, sort).keys.map { it as Long }

    /** The stored books [filter] leaves, by title. */
    suspend fun cachedWorks(filter: LibraryFilter): List<WorkKeys> =
        withContext(Dispatchers.Default) { storedKeys(null, filter).sortedWith(compareBy({ Mappers.sortKey(it.title) }, { it.id })) }

    /**
     * Every book [filter] leaves, for the views that count and filter by it (series, folders): from the server, else from
     * what is cached. Books only in unticked libraries are left out unless hidden ones are shown too.
     */
    fun matchingWorksLocalFirst(
        filter: LibraryFilter,
        hiddenLibraries: Set<Long> = emptySet(),
    ): Flow<MatchingWorks> =
        flow {
            val stored = cachedMatching(filter)
            if (stored.ids.isNotEmpty()) emit(stored)
            emit(matchingWorks(filter, hiddenLibraries))
        }

    suspend fun matchingWorks(
        filter: LibraryFilter,
        hiddenLibraries: Set<Long> = emptySet(),
    ): MatchingWorks {
        if (filter.localOnly) return cachedMatching(filter)
        val excluded = if (filter.showHidden) emptySet() else hiddenLibraries
        return try {
            val found = mutableListOf<Pair<Long, Long?>>()
            var offset = 0
            do {
                val page = api.listWorks(MATCH_PAGE, offset, null, filter.serverFilter(), filter.showHidden)
                dao.upsertWorks(page.items.map { mappers.toEntity(it, clock()) })
                page.items
                    .filterNot { it.libraryIds.isNotEmpty() && excluded.containsAll(it.libraryIds) }
                    .forEach { found += it.id to it.series?.id }
                offset += page.items.size
            } while (page.items.isNotEmpty() && offset < page.total)
            MatchingWorks.of(found)
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            cachedMatching(filter)
        } catch (_: IOException) {
            cachedMatching(filter)
        } catch (_: BadResponseException) {
            cachedMatching(filter)
        }
    }

    private suspend fun cachedMatching(filter: LibraryFilter) =
        withContext(Dispatchers.Default) { MatchingWorks.of(storedKeys(null, filter).map { it.id to it.seriesId }) }

    /** The search and [filter] for [books] on this phone, with what their rows do not say (ADR 0036). */
    suspend fun matchingOnPhone(
        books: List<WorkSummary>,
        query: String,
        filter: LibraryFilter,
        inSeriesName: Boolean = false,
    ): List<WorkSummary> {
        if (!Membership.needed(filter)) return books.matching(query, filter, inSeriesName)
        val member = membership(filter)
        return books
            .map { book -> book.facts?.let { book.copy(facts = member.add(it, book.id)) } ?: book }
            .matching(query, filter, inSeriesName)
    }

    /** What [filter] asks that a book's row does not say, as far as the phone knows it (ADR 0036). */
    suspend fun membership(filter: LibraryFilter): Membership =
        withContext(Dispatchers.Default) { Membership.load(db, session.serverId, filter) }

    /**
     * Asks which books have each of [tags] and are in [rule], and keeps the answers, so that the filter says the same
     * without the server. True when one of them was not known or has changed. Silent when the server cannot be asked.
     */
    suspend fun keepAnswers(
        tags: Set<String>,
        rule: SavedRule? = null,
    ): Boolean {
        var changed = false

        suspend fun keep(
            key: String,
            filter: JsonObject,
        ) {
            val ids = api.libraryIds(null, filter, includeHidden = true, sort = null).ids
            if (KeptAnswer.read(db, session.serverId, key)?.ids?.toSet() != ids.toSet()) changed = true
            // Written each time: how old it is says which pages of books are newer.
            db.journal().upsertCache(KeptAnswer(clock(), ids).row(session.serverId, key))
        }
        try {
            for (tag in tags.take(MAX_KEPT_TAGS)) keep(KeptAnswer.tagKey(tag), LibraryFilter(tags = setOf(tag)).serverFilter()!!)
            if (rule != null) {
                val filter = runCatching { ApiJson.parseToJsonElement(rule.json) as JsonObject }.getOrNull()
                if (filter != null) keep(KeptAnswer.ruleKey(rule.id), filter)
            }
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
        } catch (_: IOException) {
            // offline: what was kept will do
        } catch (_: BadResponseException) {
            // likewise
        }
        return changed
    }

    /**
     * The books [filter] and [query] leave, in the order of its one shelf (`sort=shelf`), from the server; null when it
     * cannot say.
     */
    suspend fun shelfOrderIds(
        query: String?,
        filter: LibraryFilter,
    ): List<Long>? =
        if (filter.localOnly) {
            null
        } else {
            try {
                api.libraryIds(query, filter.serverFilter(), filter.showHidden, LibrarySort(SortKey.Shelf).wire).ids
            } catch (e: ApiException) {
                if (e.isUnauthorized) onUnauthorized()
                null
            } catch (_: IOException) {
                null
            } catch (_: BadResponseException) {
                null
            }
        }

    /** Corrects the genres and tags of a book, or hands them back ([asFound]). Online only. */
    suspend fun correctAbout(
        workId: Long,
        genres: List<String>?,
        tags: List<String>?,
        asFound: Boolean,
    ) = guardedValue {
        val fields =
            buildJsonObject {
                genres?.let { put("genres", buildJsonArray { it.forEach { g -> add(g) } }) }
                tags?.let { put("tags", buildJsonArray { it.forEach { t -> add(t) } }) }
                if (asFound) {
                    put(
                        "unlock",
                        buildJsonArray {
                            add("genres")
                            add("tags")
                        },
                    )
                }
            }
        save(api.updateWorkAbout(workId, fields))
    }

    fun continueReading(): Flow<List<ContinueItem>> = dao.observeContinue(session.serverId).map { list -> list.map(mappers::toModel) }

    /** Reloads the Continue row from the server. @throws java.io.IOException @throws ApiException */
    suspend fun refreshContinue(includeHidden: Boolean = false) =
        guarded {
            val entries = api.continueReading(CONTINUE_LIMIT, includeHidden)
            dao.replaceContinue(session.serverId, entries.mapIndexed { i, e -> mappers.continueEntity(e, i) })
            _offline.value = false
            cacheUnknownWorks(entries.map { it.workId })
        }

    /**
     * Which libraries a book is in is only in the works list and detail, and the Continue row is filtered by it
     * offline: fetches the few books of the row whose libraries are not cached yet, once each.
     */
    private suspend fun cacheUnknownWorks(workIds: List<Long>) {
        val known = dao.worksWithLibraries(session.serverId, workIds).toSet()
        for (id in workIds.distinct().filterNot { it in known }) {
            try {
                refreshWork(id)
            } catch (_: IOException) {
                return
            } catch (_: ApiException) {
                // the row itself arrived; this book is tried again next time
            } catch (_: BadResponseException) {
                // likewise
            }
        }
    }

    fun observeWork(id: Long): Flow<WorkDetail?> =
        combine(
            dao.observeWork(session.serverId, id),
            dao.observeDetail(session.serverId, id),
            dao.observeItems(session.serverId, id),
            db.journal().observeCache(session.serverId, sourceKey(id)),
        ) { work, detail, items, kept ->
            val source =
                kept?.let { runCatching { ApiJson.decodeFromString(SourceInfoDto.serializer(), it.json) }.getOrNull() }
            work?.let { mappers.toModel(it, detail, items).copy(source = source?.toSource()) }
        }

    /** The credit of a work's description has no column: it is kept beside the Journal's answers (ADR 0029). */
    private fun sourceKey(workId: Long) = "source:work:$workId"

    /** Fetches the detail and caches it; returns its items. @throws java.io.IOException @throws ApiException */
    suspend fun refreshWork(id: Long): List<WorkItem> =
        guardedValue {
            val dto = api.work(id)
            save(dto)
            dto.items.map {
                WorkItem(
                    it.id,
                    it.libraryId,
                    it.kind,
                    it.filesCount.toInt(),
                    it.missing,
                    it.addedAt,
                    it.durationS,
                    it.pages?.toInt(),
                    it.deletable,
                )
            }
        }

    private suspend fun save(dto: WorkDetailDto) {
        val now = clock()
        val source = dto.source
        if (source == null) {
            db.journal().deleteCache(session.serverId, sourceKey(dto.id))
        } else {
            val json = ApiJson.encodeToString(SourceInfoDto.serializer(), source)
            db.journal().upsertCache(JournalCacheEntity(session.serverId, sourceKey(dto.id), json, now))
        }
        dao.saveWorkDetail(
            mappers.toEntity(dto, now),
            mappers.detailEntity(dto, now),
            dto.items.map { mappers.itemEntity(dto.id, it) },
        )
    }

    // ---- comics that open from what is stored (ADR 0035) ----

    override suspend fun find(itemId: Long): KnownComic? {
        val item = dao.item(session.serverId, itemId)?.takeIf { it.kind == ItemKind.Comic.wire && !it.missing } ?: return null
        val work = dao.work(session.serverId, item.workId) ?: return null
        val detail = dao.detail(session.serverId, item.workId) ?: return null
        return KnownComic(
            workId = work.id,
            title = work.title,
            seriesId = work.seriesId,
            readingDirection = ReadingDirection.entries.firstOrNull { it.wire == detail.readingDirection },
            pages = item.pages?.takeIf { it > 0 },
        )
    }

    override suspend fun workOf(itemId: Long): Long? =
        dao.item(session.serverId, itemId)?.workId ?: dao.continueWork(session.serverId, itemId)

    override suspend fun keep(work: WorkDetailDto) = save(work)

    // ---- deleting and the trash (ADR 0030): online only, nothing is queued ----

    /** Moves the files of these items to the trash. @throws java.io.IOException @throws ApiException */
    suspend fun deleteItems(itemIds: List<Long>) {
        guardedValue { api.deleteItems(itemIds) }
        db.journal().deleteSimilar(session.serverId, session.user.id)
    }

    /** A book that was deleted as a whole leaves what is stored. */
    suspend fun forgetWork(workId: Long) = dao.forgetWork(session.serverId, workId)

    /** @throws java.io.IOException @throws ApiException */
    suspend fun trash(): TrashListDto = guardedValue { api.trash() }

    suspend fun restore(entryId: Long): RestoredEntryDto = guardedValue { api.restoreTrashEntry(entryId) }

    suspend fun deleteForever(entryId: Long) = guardedValue { api.deleteTrashEntry(entryId) }

    suspend fun emptyTrash(): EmptiedTrashDto = guardedValue { api.emptyTrash() }

    // ---- identify (ADR 0022): online only, nothing is queued ----

    /** The candidates the server stored for a book. @throws java.io.IOException @throws ApiException */
    suspend fun storedCandidates(workId: Long): List<Candidate> = guardedValue { api.workMatch(workId).candidates.map(::candidate) }

    /** Searches the providers for a book. @throws java.io.IOException @throws ApiException */
    suspend fun searchCandidates(
        workId: Long,
        title: String,
        author: String,
        isbn: String,
    ): CandidateSearch =
        guardedValue {
            val found = api.searchCandidates(workId, title, author, isbn)
            CandidateSearch(found.candidates.map(::candidate), found.errors)
        }

    /**
     * Applies a candidate and caches the book as it is now, so every screen shows it. Returns the addresses of its
     * cover, whose old images must be dropped: the image cache would keep showing them.
     * @throws java.io.IOException @throws ApiException
     */
    suspend fun applyCandidate(
        workId: Long,
        candidate: Candidate,
    ): List<String> =
        guardedValue {
            val dto = api.applyCandidate(workId, candidate.provider, candidate.externalId)
            save(dto)
            db.journal().deleteSimilar(session.serverId, session.user.id)
            dto.coverUrl?.let { mappers.coverUrls(it) }.orEmpty()
        }

    /** Says a book has no match, and reloads it. @throws java.io.IOException @throws ApiException */
    suspend fun markNoMatch(workId: Long) {
        guardedValue { api.markNoMatch(workId) }
        db.journal().deleteSimilar(session.serverId, session.user.id)
        refreshWork(workId)
    }

    /**
     * A comic is identified as its series (ADR 0029): fetches the other volumes kept here again, so that they do not
     * show the old match offline. What cannot be fetched now comes when the book is opened.
     */
    suspend fun refreshVolumesBeside(workId: Long) {
        for (id in dao.keptVolumesBeside(session.serverId, workId)) {
            try {
                refreshWork(id)
            } catch (_: IOException) {
                return
            } catch (_: ApiException) {
                // this book is gone or hidden from the user; the others follow
            } catch (_: BadResponseException) {
                // likewise
            }
        }
    }

    private fun candidate(dto: CandidateDto) =
        Candidate(
            provider = dto.provider,
            externalId = dto.externalId,
            title = dto.title,
            subtitle = dto.subtitle,
            authors = dto.authors,
            year = dto.publishedYear?.toInt(),
            coverUrl = dto.coverUrl?.let { api.candidateCoverUrl(it)?.toString() },
        )

    /** Where the user is in an item (audio position or comic page), or null. @throws java.io.IOException @throws ApiException */
    suspend fun progress(itemId: Long): ItemProgress? =
        guardedValue {
            (if (progress != null) progress.get(itemId) else api.progress(itemId))?.let {
                ItemProgress(
                    percent = it.percent,
                    positionSeconds = it.positionS,
                    page = it.locator["page"]?.let { p -> runCatching { p.jsonPrimitive.int }.getOrNull() },
                    updatedAt = it.updatedAt,
                )
            }
        }

    /** The files of an item (names and sizes), from the server. @throws java.io.IOException @throws ApiException */
    suspend fun files(itemId: Long): List<FileDto> = guardedValue { api.itemFiles(itemId).also { recentFiles?.put(itemId, it) } }

    private suspend fun <T> guardedValue(block: suspend () -> T): T =
        try {
            block()
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            throw e
        }

    private suspend fun guarded(block: suspend () -> Unit) {
        try {
            block()
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            throw e
        }
    }

    companion object {
        const val PAGE_SIZE = 50

        /** Sets the stored list of cards apart from the one of books. */
        private const val ENTRIES = "entries"

        /** How many tags are asked about at once. */
        const val MAX_KEPT_TAGS = 10

        /** Series in one question for their books: the server's filter takes 50 in a group. */
        private const val SERIES_PART = 40
        const val CONTINUE_LIMIT = 12

        /** SQLite takes at most 999 values in one query. */
        private const val QUERY_PART = 500

        private const val MATCH_PAGE = 200
    }
}

/** The books the chips leave, and how many of each series. */
data class MatchingWorks(
    val ids: Set<Long>,
    val perSeries: Map<Long, Int>,
) {
    companion object {
        /** From (work id, series id) pairs. */
        fun of(works: List<Pair<Long, Long?>>) =
            MatchingWorks(
                works.mapTo(HashSet()) { it.first },
                works.mapNotNull { it.second }.groupingBy { it }.eachCount(),
            )
    }
}

/** The works of the server that are on this phone; one is in one of the sets only. */
data class PhoneCopies(
    /** With a complete download: here until removed. */
    val downloaded: Set<Long> = emptySet(),
    /** Only here since they were opened: gone when newer ones take their place. */
    val temporary: Set<Long> = emptySet(),
)
