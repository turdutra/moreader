package app.moreader.data.repo

import androidx.paging.Pager
import androidx.paging.PagingConfig
import androidx.paging.PagingData
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.CandidateDto
import app.moreader.data.api.FileDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.WorkDetailDto
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.model.Candidate
import app.moreader.data.model.CandidateSearch
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.model.WorkSummary
import app.moreader.data.sync.ProgressStore
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.map
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive
import java.io.IOException

/**
 * The library of the signed-in server: the API when it can be reached, otherwise what was cached.
 * Writes nothing to the server yet (ratings, progress and downloads arrive with phase 7).
 */
class LibraryRepository(
    private val session: ActiveSession,
    private val api: MoreaderApi,
    db: MoreaderDatabase,
    private val onUnauthorized: () -> Unit,
    /** Positions, read through Room when the server cannot be reached (phase 7). */
    private val progress: ProgressStore? = null,
    json: Json = ApiJson,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val dao = db.library()
    private val mappers = Mappers(session.serverId, api, json)
    private val _offline = MutableStateFlow(false)

    /** True while the last page of works came from the cache because the server was unreachable. */
    val offline: StateFlow<Boolean> = _offline

    fun works(
        query: String?,
        kind: ItemKind?,
        includeHidden: Boolean = false,
        /** Unticked libraries: their books are filtered out here too (offline, or before the server knows). */
        hiddenLibraries: Set<Long> = emptySet(),
    ): Flow<PagingData<WorkSummary>> =
        Pager(
            PagingConfig(pageSize = PAGE_SIZE, initialLoadSize = PAGE_SIZE, enablePlaceholders = false),
        ) {
            WorksPagingSource(
                api,
                dao,
                mappers,
                session.serverId,
                query,
                kind,
                onOffline = { _offline.value = it },
                onUnauthorized = onUnauthorized,
                clock = clock,
                includeHidden = includeHidden,
                hiddenLibraries = if (includeHidden) emptySet() else hiddenLibraries,
            )
        }.flow

    /**
     * Every book of [kind], for the views that count and filter by it (series, folders): from the server, else from
     * what is cached. Books only in unticked libraries are left out unless hidden ones are shown too.
     */
    suspend fun matchingWorks(
        kind: ItemKind,
        includeHidden: Boolean = false,
        hiddenLibraries: Set<Long> = emptySet(),
    ): MatchingWorks {
        val excluded = if (includeHidden) emptySet() else hiddenLibraries
        return try {
            val found = mutableListOf<Pair<Long, Long?>>()
            var offset = 0
            do {
                val page = api.listWorks(MATCH_PAGE, offset, null, kind, includeHidden)
                dao.upsertWorks(page.items.map { mappers.toEntity(it, clock()) })
                page.items
                    .filterNot { it.libraryIds.isNotEmpty() && excluded.containsAll(it.libraryIds) }
                    .forEach { found += it.id to it.series?.id }
                offset += page.items.size
            } while (page.items.isNotEmpty() && offset < page.total)
            MatchingWorks.of(found)
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            cachedMatching(kind, includeHidden)
        } catch (_: IOException) {
            cachedMatching(kind, includeHidden)
        } catch (_: BadResponseException) {
            cachedMatching(kind, includeHidden)
        }
    }

    private suspend fun cachedMatching(
        kind: ItemKind,
        includeHidden: Boolean,
    ) = MatchingWorks.of(
        dao.rawWorks(WorkQueries.page(session.serverId, null, kind, Int.MAX_VALUE, 0, includeHidden)).map { it.id to it.seriesId },
    )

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
        ) { work, detail, items -> work?.let { mappers.toModel(it, detail, items) } }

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
                )
            }
        }

    private suspend fun save(dto: WorkDetailDto) {
        val now = clock()
        dao.saveWorkDetail(
            mappers.toEntity(dto, now),
            mappers.detailEntity(dto, now),
            dto.items.map { mappers.itemEntity(dto.id, it) },
        )
    }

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
            dto.coverUrl?.let { mappers.coverUrls(it) }.orEmpty()
        }

    /** Says a book has no match, and reloads it. @throws java.io.IOException @throws ApiException */
    suspend fun markNoMatch(workId: Long) {
        guardedValue { api.markNoMatch(workId) }
        refreshWork(workId)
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
    suspend fun files(itemId: Long): List<FileDto> = guardedValue { api.itemFiles(itemId) }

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
