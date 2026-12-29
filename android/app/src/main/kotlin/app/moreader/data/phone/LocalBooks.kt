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
import app.moreader.data.repo.BookCache
import app.moreader.data.repo.Mappers
import app.moreader.data.repo.facts
import app.moreader.data.repo.lastReadOf
import app.moreader.data.repo.ratingsOf
import app.moreader.data.repo.statusesOf
import app.moreader.data.repo.withLocal
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import java.io.File
import java.util.Locale

/**
 * What is on this phone, as the Library lists it (ADR 0024): the books added from the phone and the server's books that
 * have a complete download or a copy left from opening them. **Only Room (and the names in the cache folder) is read here**, never the server, so the list is there with the server away or
 * hanging, which is what the "On this phone" chip is for.
 *
 * @param toModel how the Library shows a cached work
 * @param coverOf the downloaded cover of a server item (a `file:` URI), if there is one
 * @param booksDir where the books that were only opened are kept ([BookCache]); null: none are listed
 * @param phoneCoverOf the cover of a phone book (a `file:` URI), if it has one
 */
class LocalBooks(
    db: MoreaderDatabase,
    private val serverId: Long,
    private val userId: Long,
    private val toModel: (WorkEntity) -> WorkSummary,
    private val coverOf: (itemId: Long) -> String?,
    private val phoneCoverOf: (itemId: Long) -> String?,
    private val booksDir: File? = null,
) {
    private val phone = db.phone()
    private val library = db.library()

    /** The phone books with a saved position: started, so "Reading" until marked finished. */
    private val positioned = db.personal().observePositionedItems(PhoneIds.SERVER_ID)
    private val downloads = db.downloads()
    private val hiddenWorks = db.personal().observeHiddenIds(serverId)
    private val excludedWorks = db.visibility().observeExcludedWorks(serverId)
    private val reads = db.personal().observeReadsWithRemoved(serverId).map(::statusesOf)
    private val ratings = db.journal().observeReviewsWithRemoved(serverId).map(::ratingsOf)
    private val lastRead = db.journal().observeWorkProgress(serverId).map(::lastReadOf)

    /** The complete downloads. The table changes twice a second while another one is on its way; these do not. */
    private val completed =
        downloads.observeAll(serverId, userId).map { rows -> rows.filter { it.state == DownloadState.COMPLETE } }.distinctUntilChanged()

    private data class Mine(
        val rows: List<DownloadEntity>,
        val statuses: Map<Long, ReadStatus?>,
        val ratings: Map<Long, Int?>,
        val lastRead: Map<Long, Long>,
    )

    private data class Stored(
        /** The works of the downloads, and of the books that were only opened. */
        val works: List<WorkEntity>,
        /** What was only opened: the kinds of each work. */
        val opened: Map<Long, List<ItemKind>>,
    )

    @OptIn(ExperimentalCoroutinesApi::class)
    private fun opened(): Flow<Stored> =
        BookCache.changes
            .map { withContext(Dispatchers.IO) { booksDir?.let(BookCache::items).orEmpty() } }
            .distinctUntilChanged()
            .flatMapLatest { ids ->
                if (ids.isEmpty()) return@flatMapLatest flowOf(Stored(emptyList(), emptyMap()))
                val items = ids.toList()
                combine(library.observeWorksOfItems(serverId, items), library.observeItemsById(serverId, items)) { works, rows ->
                    Stored(works, rows.groupBy({ it.workId }, { kindOf(it.kind) }).mapValues { it.value.distinct() })
                }
            }

    private fun kindOf(wire: String) = ItemKind.entries.firstOrNull { it.wire == wire } ?: ItemKind.Unknown

    /**
     * The phone books that are not also a server book, for the normal Books view: one whose link has already made the
     * download of its server item is left out (the server's book shows), until that download is gone.
     */
    fun phoneBooks(): Flow<List<WorkSummary>> =
        combine(phone.observeAll(), completed, positioned) { books, rows, read ->
            val have = rows.map { it.itemId }.toSet()
            books
                .filterNot { it.linkedServerId == serverId && it.linkedItemId in have }
                .map { it.toSummary(reading = PhoneIds.itemId(it.id) in read) }
        }.map { books -> books.sortedForLibrary() }
            .distinctUntilChanged()
            // Looks for the covers on the disk: not on the main thread, which collects this.
            .flowOn(Dispatchers.IO)

    /**
     * "On this phone": the server's books with a complete download, those still here from
     * being opened ([WorkSummary.temporary]), and the phone books. Like the Library's own grid it
     * leaves out the books the user hid and those only in libraries they unticked, unless [includeHidden] ("Show
     * hidden"); both are in Room.
     */
    fun onThisPhone(includeHidden: Boolean = false): Flow<List<WorkSummary>> =
        combine(
            phoneBooks(),
            combine(completed, reads, ratings, lastRead) { rows, statuses, ratings, lastRead ->
                Mine(rows, statuses, ratings, lastRead)
            },
            combine(phone.observeDownloadedWorks(serverId, userId), opened()) { downloaded, opened ->
                opened.copy(works = downloaded + opened.works)
            },
            hiddenWorks,
            excludedWorks,
        ) { phoneBooks, (rows, statuses, ratings, lastRead), stored, hidden, excluded ->
            val left = if (includeHidden) emptySet() else hidden.toSet() + excluded.toSet()
            val cached = stored.works.associate { it.id to it.withLocal(ratings, lastRead) }
            val served =
                rows.groupBy { it.workId }.filterKeys { it !in left }.map { (workId, group) ->
                    val kinds = group.map { kindOf(it.kind) }.distinct()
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
            // A downloaded book is here to stay, whatever else of it was opened.
            val here = served.map { it.id }.toSet()
            val temporary =
                stored.opened.filterKeys { it !in left && it !in here }.mapNotNull { (workId, kinds) ->
                    val work = cached[workId] ?: return@mapNotNull null
                    val facts = work.facts(statuses, hidden = workId in hidden, onPhone = true)
                    toModel(work).copy(kinds = kinds, facts = facts.copy(kinds = kinds), temporary = true)
                }
            (served + temporary + phoneBooks).sortedForLibrary()
        }.distinctUntilChanged().flowOn(Dispatchers.IO)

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
            inSeriesName: Boolean = false,
        ): Boolean {
            // Hidden books are left out before this (see [onThisPhone]); a phone book cannot be hidden.
            if (facts != null && !filter.copy(showHidden = true).matches(facts)) return false
            val words = query.lowercase(Locale.ROOT).split(Regex("\\s+")).filter { it.isNotEmpty() }
            if (words.isEmpty()) return true
            val names = contributors.map { it.name } + listOfNotNull(series?.name.takeIf { inSeriesName })
            val text = Mappers.searchText(title, subtitle, names)
            return words.all { it in text }
        }

        fun List<WorkSummary>.matching(
            query: String,
            filter: LibraryFilter = LibraryFilter.NONE,
            /** A word may also be in the name of the book's series, as in the Library of cards (ADR 0034). */
            inSeriesName: Boolean = false,
        ) = filter { it.matches(query, filter, inSeriesName) }
    }
}
