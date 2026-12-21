package app.moreader.data.repo

import app.moreader.data.api.ApiException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.SeriesDetailDto
import app.moreader.data.api.SeriesSummaryDto
import app.moreader.data.api.SeriesWorkDto
import app.moreader.data.model.SeriesDetail
import app.moreader.data.model.SeriesPage
import app.moreader.data.model.SeriesSummary
import app.moreader.data.model.SeriesVolume

/** Series from the server. No offline cache yet: the answer comes from the network or fails. */
class SeriesRepository(
    private val api: MoreaderApi,
    private val onUnauthorized: () -> Unit,
) {
    /** @throws java.io.IOException @throws ApiException */
    suspend fun page(
        offset: Int,
        query: String?,
        limit: Int = PAGE_SIZE,
        includeHidden: Boolean = false,
    ): SeriesPage =
        guarded {
            val dto = api.series(limit, offset, query, includeHidden)
            SeriesPage(dto.total, dto.offset.toInt(), dto.items.map(::summary))
        }

    suspend fun detail(id: Long): SeriesDetail = guarded { detail(api.seriesDetail(id)) }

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
