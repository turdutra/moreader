package app.moreader.data.repo

import androidx.sqlite.db.SimpleSQLiteQuery
import app.moreader.data.db.EXCLUDED_WORKS_SQL
import app.moreader.data.db.ReadEntity
import app.moreader.data.db.ReviewEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.db.WorkKeys
import app.moreader.data.db.WorkProgressRow
import app.moreader.data.library.FilterFacts
import app.moreader.data.library.FilterStatus
import app.moreader.data.library.SortValues
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import java.util.Locale

/**
 * The offline version of `GET /works`: the same order (title) and search, applied to the cache. The filter is applied to
 * the rows with [LibraryFilter.matches][app.moreader.data.library.LibraryFilter.matches], the one rule for what the
 * phone lists.
 */
internal object WorkQueries {
    fun all(
        serverId: Long,
        query: String?,
        includeHidden: Boolean = true,
    ): SimpleSQLiteQuery = select("*", serverId, query, includeHidden, order = " ORDER BY sortTitle, id")

    /** Only what the list is filtered and sorted by ([WorkKeys]), in no order. [authors]: it is sorted by author. */
    fun keys(
        serverId: Long,
        query: String?,
        includeHidden: Boolean,
        authors: Boolean,
        /** A word of the search may also be in the name of the book's series: the series each word names. */
        seriesOf: (String) -> List<Long> = { emptyList() },
    ): SimpleSQLiteQuery {
        val names = if (authors) "CASE WHEN authorSort IS NULL THEN contributorsJson END" else "NULL"
        return select("$KEYS, $names AS contributorsJson", serverId, query, includeHidden, order = "", seriesOf = seriesOf)
    }

    /** The books of these series, hidden and unticked ones only if [includeHidden]. */
    fun ofSeries(
        serverId: Long,
        seriesIds: Collection<Long>,
        includeHidden: Boolean,
    ): SimpleSQLiteQuery =
        select("*", serverId, null, includeHidden, order = "", more = " AND seriesId IN (${seriesIds.joinToString(",")})")

    private const val KEYS =
        "id, title, kinds, ratingHalfStars, readStatus, seriesId, seriesName, seriesIndex, volumeNumber, chapterNumber, " +
            "libraryIds, genres, language, needsReview, addedAt, lastReadAt, publishedYear, authorSort"

    private fun select(
        columns: String,
        serverId: Long,
        query: String?,
        includeHidden: Boolean,
        order: String,
        seriesOf: (String) -> List<Long> = { emptyList() },
        more: String = "",
    ): SimpleSQLiteQuery {
        val args = mutableListOf<Any>(serverId)
        val sql = StringBuilder("SELECT ").append(columns).append(" FROM works WHERE serverId = ?")
        // Every word must appear. instr() instead of LIKE: no wildcard characters to escape.
        query.orEmpty().lowercase(Locale.ROOT).split(Regex("\\s+")).filter { it.isNotEmpty() }.forEach {
            val series = seriesOf(it)
            if (series.isEmpty()) {
                sql.append(" AND instr(searchText, ?) > 0")
            } else {
                sql.append(" AND (instr(searchText, ?) > 0 OR seriesId IN (").append(series.joinToString(",")).append("))")
            }
            args += it
        }
        if (!includeHidden) {
            sql.append(" AND id NOT IN (SELECT workId FROM hidden_works WHERE serverId = ? AND deleted = 0)")
            args += serverId
            sql.append(" AND id NOT IN (").append(EXCLUDED_WORKS_SQL.replace(":serverId", "?")).append(')')
            repeat(EXCLUDED_WORKS_SQL.split(":serverId").size - 1) { args += serverId }
        }
        sql.append(more).append(order)
        return SimpleSQLiteQuery(sql.toString(), args.toTypedArray())
    }
}

/**
 * The status of each book the device has reads of, removed ones included (they say "none any more"): that of the latest
 * read by its date, as the server picks it.
 */
internal fun statusesOf(reads: List<ReadEntity>): Map<Long, ReadStatus?> =
    reads.groupBy { it.workId }.mapValues { (_, all) ->
        all
            .filterNot { it.deleted }
            .maxWithOrNull(
                compareBy<ReadEntity> {
                    if (it.datePrecision == "unknown") {
                        ""
                    } else {
                        it.finishedOn ?: it.startedOn ?: java.time.LocalDate
                            .ofEpochDay(it.createdAt.floorDiv(86_400))
                            .toString()
                    }
                }.thenBy { if (it.id < 0) Long.MAX_VALUE / 2 - it.id else it.id },
            )?.let { read -> ReadStatus.entries.firstOrNull { it.wire == read.status } }
    }

/** What the filter knows of a cached work; [statuses] from [statusesOf]. */
internal fun WorkEntity.facts(
    statuses: Map<Long, ReadStatus?>,
    hidden: Boolean = false,
    onPhone: Boolean = false,
): FilterFacts =
    factsOf(kinds, genres, statusOf(id, readStatus, statuses), libraryIds, language, needsReview).copy(hidden = hidden, onPhone = onPhone)

internal fun WorkKeys.facts(statuses: Map<Long, ReadStatus?>): FilterFacts =
    factsOf(kinds, genres, statusOf(id, readStatus, statuses), libraryIds, language, needsReview)

internal fun statusOf(
    id: Long,
    cached: String?,
    statuses: Map<Long, ReadStatus?>,
): ReadStatus? = if (id in statuses) statuses[id] else cached?.let { raw -> ReadStatus.entries.firstOrNull { it.wire == raw } }

private fun factsOf(
    kinds: String,
    genres: String?,
    status: ReadStatus?,
    libraryIds: String,
    language: String?,
    needsReview: Boolean,
) = FilterFacts(
    kinds = kinds.split(',').filter { it.isNotEmpty() }.map { wire ->
        ItemKind.entries.firstOrNull { it.wire == wire }
            ?: ItemKind.Unknown
    },
    genres = genres.orEmpty().split(',').filter { it.isNotEmpty() },
    status = FilterStatus.of(status),
    libraries = libraryIds.split(',').mapNotNull { it.toLongOrNull() },
    language = language,
    needsReview = needsReview,
)

/**
 * A cached work with what the phone knows better than the last answer: a rating given here, and a position saved here
 * after the server was last asked.
 */
internal fun WorkEntity.withLocal(
    ratings: Map<Long, Int?>,
    lastRead: Map<Long, Long>,
): WorkEntity =
    copy(
        ratingHalfStars = if (id in ratings) ratings[id] else ratingHalfStars,
        lastReadAt = later(lastReadAt, lastRead[id]),
    )

/** What a stored list sorts [this] by, with the same local knowledge as [withLocal]. */
internal fun WorkKeys.sorting(
    ratings: Map<Long, Int?>,
    lastRead: Map<Long, Long>,
    firstAuthor: (contributorsJson: String) -> String?,
) = SortValues(
    id = id,
    title = title,
    author = authorSort ?: contributorsJson?.let(firstAuthor),
    addedAt = addedAt,
    lastReadAt = later(lastReadAt, lastRead[id]),
    publishedYear = publishedYear,
    rating = if (id in ratings) ratings[id] else ratingHalfStars,
    seriesId = seriesId,
    seriesName = seriesName,
    volume = volumeNumber,
    chapter = chapterNumber,
    seriesIndex = seriesIndex,
)

private fun later(
    stored: Long?,
    here: Long?,
): Long? = if (here != null && here > (stored ?: 0)) here else stored

internal fun ratingsOf(reviews: List<ReviewEntity>): Map<Long, Int?> =
    reviews.associate { it.workId to it.ratingHalfStars.takeUnless { _ -> it.deleted } }

internal fun lastReadOf(positions: List<WorkProgressRow>): Map<Long, Long> =
    positions.groupBy { it.workId }.mapValues { (_, rows) -> rows.maxOf { it.updatedAt } }
