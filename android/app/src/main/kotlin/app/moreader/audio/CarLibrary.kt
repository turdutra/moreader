package app.moreader.audio

import androidx.sqlite.db.SimpleSQLiteQuery
import app.moreader.data.api.ApiJson
import app.moreader.data.api.ContributorDto
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.WorkEntity
import app.moreader.data.download.DownloadState
import app.moreader.data.download.LocalDownloads
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.phone.PhoneIds
import kotlinx.coroutines.flow.first
import kotlinx.serialization.builtins.ListSerializer
import java.util.Locale

/** A book of the car's lists. */
data class CarBook(
    val book: CarIds.Book,
    val title: String,
    val author: String,
    val coverKey: String,
    /** It has chapters to list. */
    val hasChapters: Boolean,
)

data class CarSeries(
    val id: Long,
    val name: String,
    val coverKey: String,
)

/**
 * The audiobooks the car can browse (ADR 0039, slice 1). Everything is read from Room, so it is there without the server;
 * then only what is on this phone is listed. Room holds what the signed-in account may see; what the user hid, and the
 * libraries they unticked, are left out as in the app.
 *
 * @param online whether the server answers
 * @param refresh asks the server for audiobooks (a search, or the newest) and stores them; a failure is nothing
 * @param lookUp the audio item of a work the phone knows no item of, asked from the server
 * @param chaptersOf the chapters of a book that is not on the phone, from the server
 */
class CarLibrary(
    private val db: MoreaderDatabase,
    private val serverId: Long,
    private val userId: Long,
    private val downloads: LocalDownloads,
    private val online: () -> Boolean,
    private val refresh: suspend (query: String?) -> Unit = {},
    private val lookUp: suspend (workId: Long) -> Long? = { null },
    private val chaptersOf: suspend (itemId: Long) -> List<Chapter> = { emptyList() },
) {
    private class Known(
        /** Complete audio downloads: work to item. */
        val downloaded: Map<Long, Long>,
        val hidden: Set<Long>,
    )

    private suspend fun known(): Known {
        val downloaded =
            db
                .downloads()
                .observeAll(serverId, userId)
                .first()
                .filter { it.state == DownloadState.COMPLETE && it.kind == ItemKind.Audio.wire }
                .associate { it.workId to it.itemId }
        val hidden = db.personal().observeHiddenIds(serverId).first() + db.visibility().observeExcludedWorks(serverId).first()
        return Known(downloaded, hidden.toSet())
    }

    private suspend fun audioWorks(
        where: String = "",
        args: List<Any> = emptyList(),
        order: String = "sortTitle, id",
        limit: Int = LIMIT,
    ): List<WorkEntity> =
        db.library().rawWorks(
            SimpleSQLiteQuery(
                "SELECT * FROM works WHERE serverId = ? AND kinds LIKE '%,audio,%' AND missing = 0 $where ORDER BY $order LIMIT $limit",
                (listOf<Any>(serverId) + args).toTypedArray(),
            ),
        )

    /** What may be shown now: not hidden, and without the server only what is on the phone. */
    private fun shown(
        works: List<WorkEntity>,
        known: Known,
    ): List<WorkEntity> = works.filter { it.id !in known.hidden && (online() || it.id in known.downloaded) }

    private suspend fun ofWorks(
        works: List<WorkEntity>,
        known: Known,
    ): List<CarBook> {
        if (works.isEmpty()) return emptyList()
        val items =
            works
                .map { it.id }
                .chunked(PART)
                .flatMap { db.library().itemsOfWorks(serverId, it) }
                .filter { it.kind == ItemKind.Audio.wire }
                .groupBy { it.workId }
        return works.map { work ->
            val local = known.downloaded[work.id]
            val chapters =
                if (local != null) {
                    (downloads.manifest(local)?.chapters?.size ?: 0) > 1
                } else {
                    (items[work.id]?.maxOfOrNull { it.filesCount } ?: 0) > 1
                }
            CarBook(
                // The downloaded copy is the one to play.
                book = local?.let { CarIds.Book(itemId = it) } ?: CarIds.Book(workId = work.id),
                title = work.title,
                author = authorsOf(work.contributorsJson),
                coverKey = "w${work.id}",
                hasChapters = chapters,
            )
        }
    }

    private suspend fun phoneBooks(): List<CarBook> =
        db
            .phone()
            .all()
            .filter { it.kind == ItemKind.Audio.wire }
            .sortedBy { it.title.lowercase(Locale.ROOT) }
            .map { book ->
                val id = PhoneIds.itemId(book.id)
                val chapters = (downloads.manifest(id)?.chapters?.size ?: 0) > 1
                CarBook(CarIds.Book(itemId = id), book.title, book.author, "i$id", chapters)
            }

    /** Started and not finished, the latest first. */
    suspend fun reading(): List<CarBook> {
        val known = known()
        val times = mutableMapOf<Long, Long>()
        for (row in db.player().started(serverId)) {
            val workId =
                db
                    .library()
                    .item(serverId, row.itemId)
                    ?.takeIf { it.kind == ItemKind.Audio.wire }
                    ?.workId
                    ?: known.downloaded.entries
                        .firstOrNull { it.value == row.itemId }
                        ?.key
                    ?: continue
            times.merge(workId, row.updatedAt, ::maxOf)
        }
        for (entry in db.library().observeContinue(serverId).first()) {
            if (entry.kind == ItemKind.Audio.wire) times.merge(entry.workId, entry.updatedAt, ::maxOf)
        }
        val stored = db.library().worksByIds(serverId, times.keys.take(PART).toList())
        val server = shown(stored.filter { !it.missing }, known).sortedByDescending { times[it.id] }
        val phone = phoneBooks().associateBy { it.book.itemId }
        val mine = db.player().started(PhoneIds.SERVER_ID).mapNotNull { row -> phone[row.itemId]?.let { it to row.updatedAt } }
        val books = ofWorks(server, known).zip(server).map { (book, work) -> book to (times[work.id] ?: 0) }
        return (books + mine).sortedByDescending { it.second }.map { it.first }.take(LIMIT)
    }

    suspend fun recent(): List<CarBook> {
        if (online()) refresh(null)
        val known = known()
        val works = audioWorks(order = "addedAt IS NULL, addedAt DESC, id DESC", limit = RECENT)
        return ofWorks(shown(works, known), known)
    }

    suspend fun series(): List<CarSeries> {
        val known = known()
        return shown(audioWorks("AND seriesId IS NOT NULL", limit = SERIES_WORKS), known)
            .groupBy { it.seriesId!! }
            .map { (id, works) ->
                val first = works.minWith(ORDER_IN_SERIES)
                CarSeries(id, first.seriesName.orEmpty(), "w${first.id}")
            }.sortedBy { it.name.lowercase(Locale.ROOT) }
    }

    suspend fun seriesBooks(seriesId: Long): List<CarBook> {
        val known = known()
        val works = shown(audioWorks("AND seriesId = ?", listOf(seriesId)), known).sortedWith(ORDER_IN_SERIES)
        return ofWorks(works, known)
    }

    /** What is on this phone: complete downloads and the books added from it. */
    suspend fun onPhone(): List<CarBook> {
        val known = known()
        val works = db.library().worksByIds(
            serverId,
            known.downloaded.keys
                .take(PART)
                .toList(),
        )
        val server = works.filter { it.id !in known.hidden }.sortedBy { it.sortTitle }
        return ofWorks(server, known) + phoneBooks()
    }

    /** Books whose title, subtitle, names or series have every word of [query]. */
    suspend fun search(query: String): List<CarBook> {
        val words = query
            .lowercase(Locale.ROOT)
            .split(Regex("\\s+"))
            .filter { it.isNotEmpty() }
            .distinct()
            .take(SEARCH_WORDS)
        if (words.isEmpty()) return emptyList()
        if (online()) refresh(query)
        val known = known()
        val where = words.joinToString(" ") { "AND (searchText LIKE ? ESCAPE '\\' OR seriesName LIKE ? ESCAPE '\\')" }
        val args =
            words.flatMap { word ->
                val like = "%" + word.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_") + "%"
                listOf(like, like)
            }
        val server = ofWorks(shown(audioWorks(where, args), known), known)
        val phone = phoneBooks().filter { book -> words.all { it in "${book.title} ${book.author}".lowercase(Locale.ROOT) } }
        return server + phone
    }

    /** The item to play for [book], or null when there is none that can be played now. */
    suspend fun itemOf(book: CarIds.Book): Long? {
        book.itemId?.let { return it }
        val workId = book.workId ?: return null
        val known = known()
        known.downloaded[workId]?.let { return it }
        val items = db.library().itemsOfWorks(serverId, listOf(workId)).filter { it.kind == ItemKind.Audio.wire && !it.missing }
        // The one listened to last, when a book has several.
        val last = db.player().started(serverId).firstOrNull { row -> items.any { it.id == row.itemId } }
        return last?.itemId ?: items.firstOrNull()?.id ?: if (online()) lookUp(workId) else null
    }

    suspend fun chapters(itemId: Long): List<Chapter> =
        downloads.manifest(itemId)?.let { manifest ->
            manifest.chapters.mapNotNull { c -> c.startS?.let { Chapter(c.title, it) } }.sortedBy { it.startS }
        } ?: if (online() && !PhoneIds.isPhone(itemId)) chaptersOf(itemId) else emptyList()

    /** Title, author and cover of [itemId], for the system's offer to resume it. */
    suspend fun describe(itemId: Long): CarBook? {
        if (PhoneIds.isPhone(itemId)) return phoneBooks().firstOrNull { it.book.itemId == itemId }
        val known = known()
        val workId =
            db.library().item(serverId, itemId)?.workId
                ?: known.downloaded.entries
                    .firstOrNull { it.value == itemId }
                    ?.key
                ?: return null
        val work = db.library().work(serverId, workId) ?: return null
        return ofWorks(listOf(work), known).single().copy(book = CarIds.Book(itemId = itemId))
    }

    private fun authorsOf(json: String): String =
        runCatching { ApiJson.decodeFromString(ListSerializer(ContributorDto.serializer()), json) }
            .getOrDefault(emptyList())
            .filter { it.role == ContributorRole.Author }
            .joinToString(", ") { it.name }

    private companion object {
        const val LIMIT = 200
        const val RECENT = 50
        const val SERIES_WORKS = 2_000
        const val PART = 500

        /** As many as the server looks for (ADR 0033); SQLite refuses a condition of a thousand parts. */
        const val SEARCH_WORDS = 16

        val ORDER_IN_SERIES: Comparator<WorkEntity> =
            compareBy<WorkEntity, Double?>(nullsLast()) { it.seriesIndex }
                .thenBy(nullsLast()) { it.volumeNumber }
                .thenBy(nullsLast()) { it.chapterNumber }
                .thenBy { it.sortTitle }
    }
}
