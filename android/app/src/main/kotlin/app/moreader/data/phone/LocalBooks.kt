package app.moreader.data.phone

import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.db.WorkEntity
import app.moreader.data.download.DownloadState
import app.moreader.data.library.FilterFacts
import app.moreader.data.library.FilterStatus
import app.moreader.data.library.LibraryFilter
import app.moreader.data.library.SortValues
import app.moreader.data.library.authorSort
import app.moreader.data.model.Contributor
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.WorkSummary
import app.moreader.data.repo.Mappers
import app.moreader.data.repo.facts
import app.moreader.data.repo.lastReadOf
import app.moreader.data.repo.ratingsOf
import app.moreader.data.repo.statusesOf
import app.moreader.data.repo.withLocal
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import java.util.Locale

/**
 * What is on this phone, as the Library lists it (ADR 0024): the books added from the phone and the server's books that
 * have a complete download. **Only Room is read here**, never the server, so the list is there with the server away or
 * hanging, which is what the "On this phone" chip is for.
 *
 * @param toModel how the Library shows a cached work
 * @param coverOf the downloaded cover of a server item (a `file:` URI), if there is one
 * @param phoneCoverOf the cover of a phone book (a `file:` URI), if it has one
 */
class LocalBooks(
    db: MoreaderDatabase,
    private val serverId: Long,
    private val userId: Long,
    private val toModel: (WorkEntity) -> WorkSummary,
    private val coverOf: (itemId: Long) -> String?,
    private val phoneCoverOf: (itemId: Long) -> String?,
) {
    private val phone = db.phone()

    /** The phone books with a saved position: started, so "Reading" until marked finished. */
    private val positioned = db.personal().observePositionedItems(PhoneIds.SERVER_ID)
    private val downloads = db.downloads()
    private val hiddenWorks = db.personal().observeHiddenIds(serverId)
    private val excludedWorks = db.visibility().observeExcludedWorks(serverId)
    private val reads = db.personal().observeReadsWithRemoved(serverId).map(::statusesOf)
    private val ratings = db.journal().observeReviewsWithRemoved(serverId).map(::ratingsOf)
    private val lastRead = db.journal().observeWorkProgress(serverId).map(::lastReadOf)

    private fun complete(rows: List<DownloadEntity>) = rows.filter { it.state == DownloadState.COMPLETE }

    private data class Mine(
        val rows: List<DownloadEntity>,
        val statuses: Map<Long, ReadStatus?>,
        val ratings: Map<Long, Int?>,
        val lastRead: Map<Long, Long>,
    )

    /**
     * The phone books that are not also a server book, for the normal Books view: one whose link has already made the
     * download of its server item is left out (the server's book shows), until that download is gone.
     */
    fun phoneBooks(): Flow<List<WorkSummary>> =
        combine(phone.observeAll(), downloads.observeAll(serverId, userId), positioned) { books, rows, read ->
            val have = complete(rows).map { it.itemId }.toSet()
            books
                .filterNot { it.linkedServerId == serverId && it.linkedItemId in have }
                .map { it.toSummary(reading = PhoneIds.itemId(it.id) in read) }
        }.map { books -> books.sortedForLibrary() }
            .distinctUntilChanged()

    /**
     * "On this phone": the server's books with a complete download, and the phone books. Like the Library's own grid it
     * leaves out the books the user hid and those only in libraries they unticked, unless [includeHidden] ("Show
     * hidden"); both are in Room.
     */
    fun onThisPhone(includeHidden: Boolean = false): Flow<List<WorkSummary>> =
        combine(
            phoneBooks(),
            combine(downloads.observeAll(serverId, userId), reads, ratings, lastRead) { rows, statuses, ratings, lastRead ->
                Mine(rows, statuses, ratings, lastRead)
            },
            phone.observeDownloadedWorks(serverId, userId),
            hiddenWorks,
            excludedWorks,
        ) { phoneBooks, (rows, statuses, ratings, lastRead), works, hidden, excluded ->
            val left = if (includeHidden) emptySet() else hidden.toSet() + excluded.toSet()
            val cached = works.associate { it.id to it.withLocal(ratings, lastRead) }
            val served =
                complete(rows).groupBy { it.workId }.filterKeys { it !in left }.map { (workId, group) ->
                    val kinds = group.map { ItemKind.entries.firstOrNull { k -> k.wire == it.kind } ?: ItemKind.Unknown }.distinct()
                    val first = group.first()
                    val cover = group.firstNotNullOfOrNull { coverOf(it.itemId) }
                    val base =
                        cached[workId]?.let(toModel)
                            ?: WorkSummary(workId, first.title, first.subtitle, emptyList(), null, kinds, false, null, null, null)
                    // What is on the phone is what the filter and the card say.
                    val facts =
                        cached[workId]?.facts(statuses, hidden = workId in hidden, onPhone = true)?.copy(kinds = kinds)
                            ?: FilterFacts(kinds, status = FilterStatus.of(statuses[workId]), hidden = workId in hidden, onPhone = true)
                    base.copy(kinds = kinds, coverUrl = cover ?: base.coverUrl, facts = facts)
                }
            (served + phoneBooks).sortedForLibrary()
        }.distinctUntilChanged()

    private fun PhoneBookEntity.toSummary(reading: Boolean): WorkSummary {
        val itemId = PhoneIds.itemId(id)
        val status =
            when {
                finished -> ReadStatus.Finished
                reading -> ReadStatus.Reading
                else -> null
            }
        return WorkSummary(
            id = itemId,
            title = title,
            subtitle = null,
            contributors = if (author.isEmpty()) emptyList() else listOf(Contributor(0, author, ContributorRole.Author)),
            coverUrl = phoneCoverOf(itemId),
            kinds = listOf(ItemKind.entries.firstOrNull { it.wire == kind } ?: ItemKind.Unknown),
            missing = false,
            ratingHalfStars = null,
            readStatus = status,
            series = null,
            // A phone book is "added" when it came to the phone, and "read" when it was last opened.
            sortValues =
                SortValues(
                    id = itemId,
                    title = title,
                    author = author.ifEmpty { null }?.let(::authorSort),
                    addedAt = addedAt / 1000,
                    lastReadAt = (openedAt / 1000).takeIf { it > 0 },
                ),
            facts =
                FilterFacts(
                    kinds = listOf(ItemKind.entries.firstOrNull { it.wire == kind } ?: ItemKind.Unknown),
                    status = FilterStatus.of(status),
                    onPhone = true,
                ),
        )
    }

    companion object {
        /** The Library's order: by title, as the server and its cache do. */
        fun List<WorkSummary>.sortedForLibrary(): List<WorkSummary> = sortedWith(compareBy({ Mappers.sortKey(it.title) }, { it.id }))

        /** The Library's search and filter: every word must be in the title, subtitle or a name. */
        fun WorkSummary.matches(
            query: String,
            filter: LibraryFilter,
        ): Boolean {
            // Hidden books are left out before this (see [onThisPhone]); a phone book cannot be hidden.
            if (facts != null && !filter.copy(showHidden = true).matches(facts)) return false
            val words = query.lowercase(Locale.ROOT).split(Regex("\\s+")).filter { it.isNotEmpty() }
            if (words.isEmpty()) return true
            val text = Mappers.searchText(title, subtitle, contributors.map { it.name })
            return words.all { it in text }
        }

        fun List<WorkSummary>.matching(
            query: String,
            filter: LibraryFilter = LibraryFilter.NONE,
        ) = filter { it.matches(query, filter) }
    }
}
