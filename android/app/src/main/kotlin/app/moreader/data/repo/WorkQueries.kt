package app.moreader.data.repo

import androidx.sqlite.db.SimpleSQLiteQuery
import app.moreader.data.db.EXCLUDED_WORKS_SQL
import app.moreader.data.db.ReadEntity
import app.moreader.data.db.ReviewEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.db.WorkProgressRow
import app.moreader.data.library.FilterFacts
import app.moreader.data.library.FilterStatus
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
    ): SimpleSQLiteQuery {
        val args = mutableListOf<Any>(serverId)
        val sql = StringBuilder("SELECT * FROM works WHERE serverId = ?")
        // Every word must appear. instr() instead of LIKE: no wildcard characters to escape.
        query.orEmpty().lowercase(Locale.ROOT).split(Regex("\\s+")).filter { it.isNotEmpty() }.forEach {
            sql.append(" AND instr(searchText, ?) > 0")
            args += it
        }
        if (!includeHidden) {
            sql.append(" AND id NOT IN (SELECT workId FROM hidden_works WHERE serverId = ? AND deleted = 0)")
            args += serverId
            sql.append(" AND id NOT IN (").append(EXCLUDED_WORKS_SQL.replace(":serverId", "?")).append(')')
            repeat(EXCLUDED_WORKS_SQL.split(":serverId").size - 1) { args += serverId }
        }
        sql.append(" ORDER BY sortTitle, id")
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
): FilterFacts {
    val cached = readStatus?.let { raw -> ReadStatus.entries.firstOrNull { it.wire == raw } }
    return FilterFacts(
        kinds = kinds.split(',').filter { it.isNotEmpty() }.map { wire ->
            ItemKind.entries.firstOrNull { it.wire == wire }
                ?: ItemKind.Unknown
        },
        genres = genres.orEmpty().split(',').filter { it.isNotEmpty() },
        status = FilterStatus.of(if (id in statuses) statuses[id] else cached),
        libraries = libraryIds.split(',').mapNotNull { it.toLongOrNull() },
        language = language,
        needsReview = needsReview,
        hidden = hidden,
        onPhone = onPhone,
    )
}

/**
 * A cached work with what the phone knows better than the last answer: a rating given here, and a position saved here
 * after the server was last asked.
 */
internal fun WorkEntity.withLocal(
    ratings: Map<Long, Int?>,
    lastRead: Map<Long, Long>,
): WorkEntity {
    val here = lastRead[id]
    return copy(
        ratingHalfStars = if (id in ratings) ratings[id] else ratingHalfStars,
        lastReadAt = if (here != null && here > (lastReadAt ?: 0)) here else lastReadAt,
    )
}

internal fun ratingsOf(reviews: List<ReviewEntity>): Map<Long, Int?> =
    reviews.associate { it.workId to it.ratingHalfStars.takeUnless { _ -> it.deleted } }

internal fun lastReadOf(positions: List<WorkProgressRow>): Map<Long, Long> =
    positions.groupBy { it.workId }.mapValues { (_, rows) -> rows.maxOf { it.updatedAt } }
