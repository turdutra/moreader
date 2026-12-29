package app.moreader.data.repo

import androidx.paging.Pager
import androidx.paging.PagingConfig
import androidx.paging.PagingData
import app.moreader.comic.KnownComic
import app.moreader.comic.KnownComics
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.CandidateDto
import app.moreader.data.api.EmptiedTrashDto
import app.moreader.data.api.FileDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.RestoredEntryDto
import app.moreader.data.api.SourceInfoDto
import app.moreader.data.api.TrashListDto
import app.moreader.data.api.WorkDetailDto
import app.moreader.data.api.WorkPageDto
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.WorkKeys
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadState
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SortKey
import app.moreader.data.model.Candidate
import app.moreader.data.model.CandidateSearch
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.model.WorkSummary
import app.moreader.data.net.Reachability
import app.moreader.data.sync.ProgressStore
import kotlinx.coroutines.Dispatchers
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
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive
import java.io.File
import java.io.IOException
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
    ): Flow<PagingData<WorkSummary>> {
        // An older server is never asked for an order it does not have; by title is what it does unasked.
        val wire = sort.takeIf { it != LibrarySort.DEFAULT }?.wire
        // How far each list was read: a new one loads at least as far, so what is on screen stays where it is.
        val includeHidden = filter.showHidden
        val list = listOf(query, filter, hiddenLibraries, sort)

        fun pager(
            cacheOnly: Boolean = false,
            first: WorkPageDto? = null,
            /** The stored list, for the first source of this pager; each later one puts it together again. */
            known: StoredList? = null,
        ): Flow<PagingData<WorkSummary>> {
            var seed = first
            var ready = known
            val initial = maxOf(PAGE_SIZE, if (cacheOnly) loaded[list] ?: 0 else 0)
            return Pager(
                PagingConfig(pageSize = PAGE_SIZE, initialLoadSize = initial, enablePlaceholders = false),
            ) {
                var stored = ready.also { ready = null }

                suspend fun known(): StoredList = stored ?: storedList(query, filter, sort).also { stored = it }
                WorksPagingSource(
                    api,
                    dao,
                    mappers,
                    session.serverId,
                    query,
                    filter,
                    { known().ids },
                    onOffline = {
                        // The server's page has changed what is stored.
                        if (!it) stored = null
                        _offline.value = it
                    },
                    onUnauthorized = onUnauthorized,
                    clock = clock,
                    includeHidden = includeHidden,
                    sort = wire,
                    hiddenLibraries = if (includeHidden) emptySet() else hiddenLibraries,
                    cacheOnly = cacheOnly,
                    first = { seed.also { seed = null } },
                    onLoaded = { loaded[list] = maxOf(loaded[list] ?: 0, it) },
                    rows = { ids ->
                        val here = known()
                        dao.worksByIds(session.serverId, ids).map { it.withLocal(here.ratings, here.lastRead) }
                    },
                )
            }.flow
        }

        /** The server's list as far as the screen has read, as one page. */
        suspend fun answerUpTo(): WorkPageDto {
            var all = api.listWorks(PAGE_SIZE, 0, query, filter.serverFilter(), includeHidden, wire)
            while (all.items.size < (loaded[list] ?: 0) && all.items.size < all.total) {
                val next = api.listWorks(MATCH_PAGE, all.items.size, query, filter.serverFilter(), includeHidden, wire)
                if (next.items.isEmpty()) break
                all = all.copy(total = next.total, items = all.items + next.items)
            }
            return all
        }
        return channelFlow {
            val stored = storedList(query, filter, sort)
            if (stored.ids.isEmpty()) {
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

    /** A list of stored books: which, in what order, and what the phone knows better than the last answer. */
    private class StoredList(
        val ids: List<Long>,
        val ratings: Map<Long, Int?>,
        val lastRead: Map<Long, Long>,
    )

    /**
     * The stored books the search and [filter] leave, in [sort]'s order: what shows without the server. Only their ids:
     * the rows are read as they are scrolled to.
     */
    private suspend fun storedList(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort,
    ): StoredList =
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

    private suspend fun storedKeys(
        query: String?,
        filter: LibraryFilter,
        authors: Boolean = false,
    ): List<WorkKeys> {
        val rows = dao.rawWorkKeys(WorkQueries.keys(session.serverId, query, filter.showHidden, authors))
        if (!filter.asksServer) return rows
        val statuses = statusesOf(personal.allReadsWithRemoved(session.serverId))
        // "On this phone" is not a question for the cache: those books are listed from their downloads.
        val here = filter.copy(onPhone = false, showHidden = true)
        return rows.filter { here.matches(it.facts(statuses)) }
    }

    /** The ids of the stored books the search and [filter] leave, in [sort]'s order. */
    suspend fun cachedIds(
        query: String?,
        filter: LibraryFilter,
        sort: LibrarySort = LibrarySort.DEFAULT,
    ): List<Long> = storedList(query, filter, sort).ids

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
