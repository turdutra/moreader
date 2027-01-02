package app.moreader.data.repo

import app.moreader.data.api.ContinueEntryDto
import app.moreader.data.api.ContributorDto
import app.moreader.data.api.ItemInfoDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.WorkDetailDto
import app.moreader.data.api.WorkSummaryDto
import app.moreader.data.db.ContinueEntity
import app.moreader.data.db.ItemEntity
import app.moreader.data.db.WorkDetailEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.library.SortValues
import app.moreader.data.library.authorSort
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ContinueOther
import app.moreader.data.model.Contributor
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.ReadingDirection
import app.moreader.data.model.SeriesRef
import app.moreader.data.model.WorkDetail
import app.moreader.data.model.WorkItem
import app.moreader.data.model.WorkSummary
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json
import java.util.Locale

/** DTO to cache, and cache to model. Covers are stored as server paths and resolved on the way out. */
class Mappers(
    private val serverId: Long,
    private val api: MoreaderApi,
    private val json: Json,
) {
    private val contributorsSerializer = ListSerializer(ContributorDto.serializer())
    private val stringsSerializer = ListSerializer(String.serializer())

    fun toEntity(
        dto: WorkSummaryDto,
        now: Long,
    ) = WorkEntity(
        serverId = serverId,
        id = dto.id,
        title = dto.title,
        subtitle = dto.subtitle,
        contributorsJson = json.encodeToString(contributorsSerializer, dto.authors),
        coverPath = dto.coverUrl,
        kinds = dto.kinds.filter { it != ItemKind.Unknown }.joinToString(",", prefix = ",", postfix = ",") { it.wire },
        missing = dto.missing,
        ratingHalfStars = dto.myRatingHalfStars?.toInt(),
        readStatus = dto.myReadStatus?.wire,
        seriesId = dto.series?.id,
        seriesName = dto.series?.name,
        seriesIndex = dto.series?.index,
        sortTitle = sortKey(dto.title),
        searchText = searchText(dto.title, dto.subtitle, dto.authors.map { it.name }),
        cachedAt = now,
        volumeNumber = dto.volumeNumber,
        chapterNumber = dto.chapterNumber,
        libraryIds = libraryColumn(dto.libraryIds),
        genres = dto.genres?.let(::genreColumn),
        language = dto.language,
        needsReview = dto.needsReview,
        addedAt = dto.addedAt,
        lastReadAt = dto.lastReadAt,
        publishedYear = dto.publishedYear?.toInt(),
        authorSort = dto.authorSort,
    )

    fun toEntity(
        dto: WorkDetailDto,
        now: Long,
    ) = WorkEntity(
        serverId = serverId,
        id = dto.id,
        title = dto.title,
        subtitle = dto.subtitle,
        contributorsJson = json.encodeToString(contributorsSerializer, dto.authors),
        coverPath = dto.coverUrl,
        // The detail does not list kinds; the items do.
        kinds =
            dto.items
                .map { it.kind }
                .filter { it != ItemKind.Unknown }
                .distinct()
                .joinToString(",", prefix = ",", postfix = ",") { it.wire },
        missing = dto.items.isNotEmpty() && dto.items.all { it.missing },
        ratingHalfStars = dto.myRatingHalfStars?.toInt(),
        readStatus = dto.myReadStatus?.wire,
        seriesId = dto.series?.id,
        seriesName = dto.series?.name,
        seriesIndex = dto.series?.index,
        sortTitle = sortKey(dto.title),
        searchText = searchText(dto.title, dto.subtitle, dto.authors.map { it.name }),
        cachedAt = now,
        volumeNumber = dto.volumeNumber,
        chapterNumber = dto.chapterNumber,
        libraryIds = libraryColumn(dto.libraryIds),
        genres = genreColumn(dto.genres),
        language = dto.language,
        needsReview = dto.matchState == "needs_review",
        publishedYear = dto.publishedYear?.toInt(),
    )

    fun detailEntity(
        dto: WorkDetailDto,
        now: Long,
    ) = WorkDetailEntity(
        serverId = serverId,
        workId = dto.id,
        description = dto.description,
        isbn = dto.isbn,
        asin = dto.asin,
        language = dto.language,
        publishedYear = dto.publishedYear?.toInt(),
        cachedAt = now,
        readingDirection = dto.readingDirection?.wire,
        ageRating = dto.ageRating,
        genresJson = json.encodeToString(stringsSerializer, dto.genres),
        tagsJson = json.encodeToString(stringsSerializer, dto.tags),
        matchState = dto.matchState,
        canIdentify = dto.canIdentify,
        identifiedBy = dto.identifiedBy,
        identifiedAt = dto.identifiedAt,
    )

    fun itemEntity(
        workId: Long,
        dto: ItemInfoDto,
    ) = ItemEntity(
        serverId = serverId,
        id = dto.id,
        workId = workId,
        libraryId = dto.libraryId,
        kind = dto.kind.wire,
        filesCount = dto.filesCount.toInt(),
        missing = dto.missing,
        addedAt = dto.addedAt,
        durationSeconds = dto.durationS,
        pages = dto.pages?.toInt(),
    )

    fun continueEntity(
        dto: ContinueEntryDto,
        ord: Int,
    ) = ContinueEntity(
        serverId = serverId,
        itemId = dto.itemId,
        workId = dto.workId,
        kind = dto.kind.wire,
        title = dto.title,
        subtitle = dto.subtitle,
        contributorsJson = json.encodeToString(contributorsSerializer, dto.authors),
        coverPath = dto.coverUrl,
        percent = dto.percent,
        positionSeconds = dto.positionS,
        durationSeconds = dto.durationS,
        updatedAt = dto.updatedAt,
        ord = ord,
        isNext = dto.next,
        otherItemId = dto.other?.itemId,
        otherKind = dto.other?.kind?.wire,
    )

    fun toModel(e: WorkEntity): WorkSummary {
        val people = contributors(e.contributorsJson)
        return WorkSummary(
            id = e.id,
            title = e.title,
            subtitle = e.subtitle,
            contributors = people,
            coverUrl = coverUrl(e.coverPath, THUMB),
            kinds =
                e.kinds
                    .split(',')
                    .filter { it.isNotEmpty() }
                    .map { kindOf(it) },
            missing = e.missing,
            ratingHalfStars = e.ratingHalfStars,
            readStatus = e.readStatus?.let { raw -> ReadStatus.entries.firstOrNull { it.wire == raw } ?: ReadStatus.Unknown },
            series = e.seriesId?.let { SeriesRef(it, e.seriesName.orEmpty(), e.seriesIndex) },
            volumeNumber = e.volumeNumber,
            chapterNumber = e.chapterNumber,
            sortValues =
                SortValues(
                    id = e.id,
                    title = e.title,
                    author = e.authorSort ?: filedAs(people),
                    addedAt = e.addedAt,
                    lastReadAt = e.lastReadAt,
                    publishedYear = e.publishedYear,
                    rating = e.ratingHalfStars,
                    seriesId = e.seriesId,
                    seriesName = e.seriesName,
                    volume = e.volumeNumber,
                    chapter = e.chapterNumber,
                    seriesIndex = e.seriesIndex,
                ),
        )
    }

    /** The filing name of the first author of a stored `contributorsJson`, for a book whose server says none. */
    fun filedAs(contributorsJson: String): String? = filedAs(contributors(contributorsJson))

    private fun filedAs(people: List<Contributor>): String? =
        people.firstOrNull { it.role == ContributorRole.Author }?.let { authorSort(it.name) }

    fun toModel(
        work: WorkEntity,
        detail: WorkDetailEntity?,
        items: List<ItemEntity>,
    ) = WorkDetail(
        summary = toModel(work),
        coverFullUrl = coverUrl(work.coverPath, FULL),
        description = detail?.description?.let(::plainText)?.takeIf { it.isNotEmpty() },
        isbn = detail?.isbn,
        asin = detail?.asin,
        language = detail?.language,
        publishedYear = detail?.publishedYear,
        items =
            items.map {
                WorkItem(it.id, it.libraryId, kindOf(it.kind), it.filesCount, it.missing, it.addedAt, it.durationSeconds, it.pages)
            },
        hasDetail = detail != null,
        readingDirection = detail?.readingDirection?.let { raw -> ReadingDirection.entries.firstOrNull { it.wire == raw } },
        ageRating = detail?.ageRating,
        genres = detail?.let { strings(it.genresJson) }.orEmpty(),
        tags = detail?.let { strings(it.tagsJson) }.orEmpty(),
        needsReview = detail?.matchState == "needs_review",
        canIdentify = detail?.canIdentify == true,
        identifiedBy = detail?.identifiedBy,
        identifiedAt = detail?.identifiedAt,
    )

    fun toModel(e: ContinueEntity) =
        ContinueItem(
            itemId = e.itemId,
            workId = e.workId,
            kind = kindOf(e.kind),
            title = e.title,
            subtitle = e.subtitle,
            contributors = contributors(e.contributorsJson),
            coverUrl = coverUrl(e.coverPath, THUMB),
            percent = e.percent,
            positionSeconds = e.positionSeconds,
            durationSeconds = e.durationSeconds,
            updatedAt = e.updatedAt,
            next = e.isNext,
            other = e.otherItemId?.let { ContinueOther(it, kindOf(e.otherKind.orEmpty())) },
        )

    private fun contributors(raw: String): List<Contributor> =
        runCatching { json.decodeFromString(contributorsSerializer, raw) }
            .getOrDefault(emptyList())
            .map { Contributor(it.id, it.name, it.role) }

    private fun strings(raw: String): List<String> = runCatching { json.decodeFromString(stringsSerializer, raw) }.getOrDefault(emptyList())

    private fun coverUrl(
        path: String?,
        size: String,
    ): String? = path?.let { api.resolve(it, mapOf("size" to size)).toString() }

    /** A server's cover path as the grid loads it. */
    fun thumbUrl(path: String): String = api.resolve(path, mapOf("size" to THUMB)).toString()

    /** Every address the app shows a cover at: the keys of its cached images. */
    fun coverUrls(path: String): List<String> = listOfNotNull(coverUrl(path, THUMB), coverUrl(path, FULL))

    private fun kindOf(raw: String) = ItemKind.entries.firstOrNull { it.wire == raw } ?: ItemKind.Unknown

    companion object {
        const val THUMB = "thumb"
        const val FULL = "full"

        /** How [WorkEntity.genres] is written. */
        fun genreColumn(genres: List<String>) = if (genres.isEmpty()) "" else genres.joinToString(",", prefix = ",", postfix = ",")

        /** How [WorkEntity.libraryIds] is written. */
        fun libraryColumn(ids: List<Long>) = if (ids.isEmpty()) "" else ids.joinToString(",", prefix = ",", postfix = ",")

        fun sortKey(title: String) = title.lowercase(Locale.ROOT)

        fun searchText(
            title: String,
            subtitle: String?,
            names: List<String>,
        ) = (listOf(title, subtitle.orEmpty()) + names).joinToString(" ").lowercase(Locale.ROOT)
    }
}
