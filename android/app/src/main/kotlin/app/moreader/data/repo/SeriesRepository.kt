package app.moreader.data.repo

import android.database.sqlite.SQLiteException
import android.util.Log
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.SeriesDetailDto
import app.moreader.data.api.SeriesPageDto
import app.moreader.data.api.SeriesSummaryDto
import app.moreader.data.api.SeriesWorkDto
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.JournalDao
import app.moreader.data.library.SeriesSort
import app.moreader.data.library.SeriesSortKey
import app.moreader.data.library.foldForSort
import app.moreader.data.model.SeriesCompleteness
import app.moreader.data.model.SeriesDetail
import app.moreader.data.model.SeriesPage
import app.moreader.data.model.SeriesSummary
import app.moreader.data.model.SeriesVolume
import app.moreader.data.net.Reachability
import kotlinx.serialization.KSerializer

/** The cached JSON the series screens keep (the table the Journal uses for what only the server knows). */
class SeriesCache(
    private val dao: JournalDao,
    private val serverId: Long,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    suspend fun <T> read(
        key: String,
        serializer: KSerializer<T>,
    ): T? {
        val row =
            try {
                dao.cache(serverId, key)
            } catch (e: SQLiteException) {
                // Longer than Android gives back in one row (an earlier version kept any length): it can only go.
                Log.w("SeriesCache", "$key cannot be read back", e)
                dao.deleteCache(serverId, key)
                null
            }
        return row?.let { runCatching { ApiJson.decodeFromString(serializer, it.json) }.getOrNull() }
    }

    /** Many at once, by key; what is not stored (or unreadable) is left out. */
    suspend fun <T> readAll(
        keys: List<String>,
        serializer: KSerializer<T>,
    ): Map<String, T> =
        keys
            .chunked(QUERY_PART)
            .flatMap { dao.caches(serverId, it) }
            .mapNotNull { row ->
                runCatching { ApiJson.decodeFromString(serializer, row.json) }.getOrNull()?.let { row.key to it }
            }.toMap()

    /** Keeps [value]; one too long to be read back is not kept (Android gives back at most 2 MB in one row). */
    suspend fun <T> write(
        key: String,
        serializer: KSerializer<T>,
        value: T,
    ) {
        val json = ApiJson.encodeToString(serializer, value)
        if (json.length > MAX_CHARS) dao.deleteCache(serverId, key) else dao.putCache(JournalCacheEntity(serverId, key, json, clock()))
    }

    private companion object {
        const val QUERY_PART = 900

        /** Safe also when every third character takes three bytes. */
        const val MAX_CHARS = 1_000_000
    }
}

/**
 * Series from the server, kept for the next time (ADR 0015): [cachedPage] and [cachedDetail] show at once, [page]
 * and [detail] ask the server and store what it says.
 */
class SeriesRepository(
    private val api: MoreaderApi,
    private val cache: SeriesCache? = null,
    /** Whether the server answers; lists load again when it is back. */
    val reachability: Reachability? = null,
    /** When a book of each series was last added and read, from what is cached: (added, last read). */
    private val dates: suspend () -> Map<Long, Pair<Long?, Long?>> = { emptyMap() },
    /** A series as far as its books are stored, for one whose page was never opened (ADR 0034). */
    private val fromBooks: suspend (Long) -> SeriesDetail? = { null },
    private val onUnauthorized: () -> Unit,
) {
    /** Every series stored from earlier visits, filtered by [query] like the server does (by name); null when none. */
    suspend fun cachedPage(
        query: String?,
        includeHidden: Boolean = false,
        sort: SeriesSort = SeriesSort(),
    ): SeriesPage? {
        // The server's own list in this order, or else the one by name, put in order here.
        val asked = cache?.read(listKey(includeHidden, sort), SeriesPageDto.serializer())
        val stored = asked ?: cache?.read(listKey(includeHidden, SeriesSort()), SeriesPageDto.serializer()) ?: return null
        val named = stored.items.distinctBy { it.id }.filter { query == null || it.name.contains(query, ignoreCase = true) }
        val found = if (asked != null) named else sorted(named, sort)
        return SeriesPage(found.size.toLong(), 0, found.map(::summary)).takeIf { found.isNotEmpty() }
    }

    /** The volumes of the series stored here (those not hidden when they were read), in reading order. */
    suspend fun cachedVolumes(ids: List<Long>): Map<Long, List<Long>> {
        val stored = cache?.readAll(ids.map(::detailKey), SeriesDetailDto.serializer()).orEmpty()
        return stored.values.associate { series -> series.id to series.works.map { it.id } }
    }

    suspend fun cachedDetail(id: Long): SeriesDetail? =
        cache?.read(detailKey(id), SeriesDetailDto.serializer())?.let(::detail) ?: fromBooks(id)

    private suspend fun sorted(
        list: List<SeriesSummaryDto>,
        sort: SeriesSort,
    ): List<SeriesSummaryDto> {
        val byName = compareBy<SeriesSummaryDto> { foldForSort(it.name) }.thenBy { it.id }
        if (sort.key == SeriesSortKey.Name) return list.sortedWith(if (sort.descending) byName.reversed() else byName)
        val dates = dates()
        val value = { series: SeriesSummaryDto ->
            dates[series.id]?.let { if (sort.key == SeriesSortKey.Added) it.first else it.second }
        }
        val (with, without) = list.partition { value(it) != null }
        val order = compareBy<SeriesSummaryDto> { value(it) }
        return with.sortedWith((if (sort.descending) order.reversed() else order).then(byName)) + without.sortedWith(byName)
    }

    /** Keeps the unfiltered list, page after page. */
    private suspend fun store(
        dto: SeriesPageDto,
        includeHidden: Boolean,
        sort: SeriesSort,
    ) {
        val store = cache ?: return
        val offset = dto.offset.toInt()
        val old = store.read(listKey(includeHidden, sort), SeriesPageDto.serializer())
        val same =
            offset == 0 && old != null && old.total == dto.total && old.items.take(dto.items.size).map { it.id } == dto.items.map { it.id }
        val items = if (same) dto.items + old.items.drop(dto.items.size) else old?.items.orEmpty().take(offset) + dto.items
        store.write(listKey(includeHidden, sort), SeriesPageDto.serializer(), dto.copy(offset = 0, items = items))
    }

    private fun listKey(
        includeHidden: Boolean,
        sort: SeriesSort,
    ) = "series:list:$includeHidden" + if (sort == SeriesSort()) "" else ":${sort.wire}"

    private fun detailKey(id: Long) = "series:$id"

    /** @throws java.io.IOException @throws ApiException */
    suspend fun page(
        offset: Int,
        query: String?,
        limit: Int = PAGE_SIZE,
        includeHidden: Boolean = false,
        sort: SeriesSort = SeriesSort(),
    ): SeriesPage =
        guarded {
            val dto = api.series(limit, offset, query, includeHidden, sort.takeIf { it != SeriesSort() }?.wire)
            if (query == null) store(dto, includeHidden, sort)
            SeriesPage(dto.total, dto.offset.toInt(), dto.items.map(::summary))
        }

    suspend fun detail(id: Long): SeriesDetail =
        guarded {
            val dto = api.seriesDetail(id)
            cache?.write(detailKey(id), SeriesDetailDto.serializer(), dto)
            detail(dto)
        }

    private suspend fun <T> guarded(block: suspend () -> T): T =
        try {
            block()
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            throw e
        }

    private fun thumb(path: String?) = path?.let { api.resolve(it, mapOf("size" to "thumb")).toString() }

    private fun summary(dto: SeriesSummaryDto) =
        SeriesSummary(dto.id, dto.name, dto.workCount.toInt(), dto.finishedCount.toInt(), thumb(dto.coverUrl))

    private fun detail(dto: SeriesDetailDto) =
        SeriesDetail(
            id = dto.id,
            name = dto.name,
            workCount = dto.workCount.toInt(),
            finishedCount = dto.finishedCount.toInt(),
            authors = dto.authors.map { it.name },
            genres = dto.genres,
            tags = dto.tags,
            ageRating = dto.ageRating,
            readingDirection = dto.readingDirection,
            coverUrl = thumb(dto.coverUrl),
            volumes = dto.works.map(::volume),
            description = dto.description?.takeIf { it.isNotBlank() },
            publishedYear = dto.publishedYear?.toInt(),
            source = dto.source?.toSource(),
            completeness =
                dto.completeness?.let {
                    SeriesCompleteness(
                        missing = it.missing,
                        status = it.status,
                        totalVolumes = it.totalVolumes?.toInt(),
                        totalChapters = it.totalChapters?.toInt(),
                        unit = it.unit,
                        have = it.have?.toInt(),
                    )
                },
        )

    private fun volume(dto: SeriesWorkDto) =
        SeriesVolume(
            workId = dto.id,
            itemId = dto.itemId,
            title = dto.title,
            subtitle = dto.subtitle,
            volumeNumber = dto.volumeNumber,
            chapterNumber = dto.chapterNumber,
            kinds = dto.kinds,
            missing = dto.missing,
            readStatus = dto.myReadStatus,
            progressPercent = dto.progressPercent,
            coverUrl = thumb(dto.coverUrl),
            volumeEnd = dto.volumeEnd,
            chapterEnd = dto.chapterEnd,
        )

    companion object {
        const val PAGE_SIZE = 50
    }
}

/** Reading order helpers over a series' volumes, which the server already sorts (volume, chapter, title; specials last). */
object SeriesOrder {
    /** What "Continue" opens: the first volume, in series order, that is not finished and can be opened. */
    fun firstUnfinished(volumes: List<SeriesVolume>): SeriesVolume? = volumes.firstOrNull { it.readable && !it.finished }

    /** The first volume in order that can be opened (where "Start reading" begins). */
    fun first(volumes: List<SeriesVolume>): SeriesVolume? = volumes.firstOrNull { it.readable }

    /** The volume after [workId] in series order that can be opened, for the "Next" card at the end of a volume. */
    fun nextAfter(
        volumes: List<SeriesVolume>,
        workId: Long,
    ): SeriesVolume? {
        val index = volumes.indexOfFirst { it.workId == workId }
        if (index < 0) return null
        return volumes.drop(index + 1).firstOrNull { it.readable }
    }

    /** True when something in the series was started: the button then says Continue, not Start. */
    fun started(volumes: List<SeriesVolume>): Boolean = volumes.any { it.finished || (it.progressPercent ?: 0.0) > 0.0 }
}
