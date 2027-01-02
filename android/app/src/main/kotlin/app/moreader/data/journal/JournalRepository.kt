package app.moreader.data.journal

import app.moreader.data.api.ActivityInfoDto
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.JournalSummaryDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ReadWorkDto
import app.moreader.data.api.StatsInfoDto
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.JournalWorkEntity
import app.moreader.data.db.LibraryDao
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.ReadEntity
import app.moreader.data.export.AnnotationExporter
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.phone.PhoneIds
import app.moreader.data.repo.Mappers
import app.moreader.data.sync.MyReview
import app.moreader.data.sync.OutboxKinds
import app.moreader.data.sync.ReadingGoalOp
import app.moreader.data.sync.SyncWriter
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import java.io.File
import java.io.IOException
import java.util.TimeZone

/** The journal and what the views next to it need. */
data class JournalData(
    val journal: Journal,
    val clippings: List<Clipping>,
    /** Every book the journal or a clipping names. */
    val books: Map<Long, JournalBook>,
) {
    fun book(workId: Long): JournalBook = books[workId] ?: JournalBook(workId, "")
}

/** When a book was read, as the editor has it. */
enum class WhenRead { Month, Unknown, Keep }

@Serializable
data class ReviewDraft(
    val halfStars: Int?,
    val body: String,
    val whenRead: WhenRead,
    val month: Int,
    val year: Int,
)

@Serializable
private data class CachedProgress(
    val itemId: Long,
    val percent: Double,
    val updatedAt: Long,
)

/**
 * The Journal of one login (ADR 0023). The timeline is built from what Room holds (reads, reviews, clippings,
 * positions: all of them synced), so it reads offline and shows a change at once. The server is asked for what Room
 * cannot know: the titles and covers of books never browsed on this phone, and the statistics, which are kept for the
 * next time there is no network.
 */
class JournalRepository(
    private val db: MoreaderDatabase,
    private val serverId: Long,
    private val api: MoreaderApi,
    private val mappers: Mappers,
    private val writer: SyncWriter,
    private val cacheDir: File,
    /** Sends the outbox, so that an export has what was written offline. */
    private val flush: suspend () -> Unit = {},
    private val onUnauthorized: () -> Unit = {},
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private val journal = db.journal()
    private val progressSerializer = MapSerializer(Long.serializer(), CachedProgress.serializer())

    fun observe(): Flow<JournalData> {
        val books =
            combine(journal.observeCachedJournalWorks(serverId), journal.observeJournalWorks(serverId)) { cached, named ->
                val map = HashMap<Long, JournalBook>()
                // Whose series the server told (or was copied from the cache): the others only have the cache's.
                val known = HashMap<Long, JournalWorkEntity>()
                named.forEach {
                    map[it.workId] =
                        JournalBook(it.workId, it.title, JournalNames.read(it.authorsJson), cover(it.coverPath), it.gone)
                    if (it.comic != null) {
                        known[it.workId] = it
                        map[it.workId] =
                            map.getValue(it.workId).copy(
                                seriesId = it.seriesId,
                                seriesName = it.seriesName,
                                seriesIndex = it.seriesIndex,
                                volume = it.volumeNumber,
                                chapter = it.chapterNumber,
                                comic = it.comic,
                            )
                    }
                }
                // The library cache is refreshed more often than the journal's own names.
                cached.forEach {
                    val told = known[it.id]
                    map[it.id] =
                        JournalBook(
                            it.id,
                            it.title,
                            JournalNames.read(JournalNames.fromContributors(it.contributorsJson)),
                            cover(it.coverPath),
                            // The library cache may still remember a book the server has no files for.
                            map[it.id]?.gone == true,
                            seriesId = if (told == null) it.seriesId else told.seriesId,
                            seriesName = if (told == null) it.seriesName else told.seriesName,
                            seriesIndex = if (told == null) it.seriesIndex else told.seriesIndex,
                            volume = told?.volumeNumber ?: it.volumeNumber,
                            chapter = told?.chapterNumber ?: it.chapterNumber,
                            comic = told?.comic ?: (",comic," in it.kinds),
                        )
                }
                map
            }
        val progress =
            combine(journal.observeWorkProgress(serverId), journal.observeCache(serverId, READING_KEY)) { local, remote ->
                val map = HashMap<Long, BookProgress>()
                remote
                    ?.let { runCatching { ApiJson.decodeFromString(progressSerializer, it.json) }.getOrNull() }
                    ?.forEach { (work, p) -> map[work] = BookProgress(p.itemId, p.percent, p.updatedAt) }
                for (row in local) {
                    val known = map[row.workId]
                    if (known == null || row.updatedAt >= known.updatedAt) {
                        map[row.workId] = BookProgress(row.itemId, row.percent, row.updatedAt)
                    }
                }
                map
            }
        // Clippings of books from the phone (ADR 0024) are the phone's, whoever is signed in; they are named by their book.
        val phoneNames =
            db.phone().observeAll().map { rows ->
                rows.associate {
                    val id = PhoneIds.itemId(it.id)
                    id to JournalBook(id, it.title, it.author)
                }
            }
        return combine(
            db.personal().observeAllReads(serverId),
            journal.observeReviews(serverId),
            combine(journal.observeClippings(serverId), journal.observeClippings(PhoneIds.SERVER_ID)) { mine, phone ->
                (mine + phone).sortedByDescending { it.createdAt }
            },
            combine(books, phoneNames) { names, phone -> names + phone },
            progress,
        ) { reads, reviews, clippings, names, positions ->
            val marks = clippings.map { it.toClipping() }
            val built =
                buildJournal(
                    reads = reads.map(::read),
                    reviews = reviews.associate { it.workId to MyReview(it.ratingHalfStars, it.body) },
                    books = { id -> names[id] ?: JournalBook(id, "") },
                    clippings = marks.map { ClippedText(it.workId, it.quote, it.note, it.id, it.createdAt) },
                    progress = positions,
                )
            JournalData(built, marks, names)
        }.flowOn(Dispatchers.Default)
    }

    private fun cover(path: String?): String? = path?.let { mappers.coverUrls(it).firstOrNull() }

    private fun read(row: ReadEntity) =
        JournalRead(
            id = row.id,
            workId = row.workId,
            status = ReadStatus.entries.firstOrNull { it.wire == row.status } ?: ReadStatus.Unknown,
            startedOn = row.startedOn,
            finishedOn = row.finishedOn,
            precision =
                when (row.datePrecision) {
                    "month" -> DatePrecision.Month
                    "unknown" -> DatePrecision.Unknown
                    else -> DatePrecision.Day
                },
            createdAt = row.createdAt,
        )

    // ---- what only the server knows ----

    /** The names and covers of every book in the journal. @return false when the server could not be asked. */
    suspend fun refreshBooks(): Boolean =
        quietly {
            val works = LinkedHashMap<Long, ReadWorkDto>()
            val reading = HashMap<Long, CachedProgress>()
            var offset = 0
            do {
                val page = api.journal(PAGE, offset)
                page.items.forEach { works[it.work.id] = it.work }
                page.readingNow.forEach { entry ->
                    works[entry.work.id] = entry.work
                    entry.progress?.let { reading[entry.work.id] = CachedProgress(it.itemId, it.percent, it.updatedAt) }
                }
                page.reviewsWithoutRead.forEach { works[it.work.id] = it.work }
                offset += page.items.size
            } while (page.items.isNotEmpty() && offset < page.total)
            var clipped = 0
            do {
                val page = api.myClippings(PAGE, clipped)
                page.items.forEach { works[it.work.id] = it.work }
                clipped += page.items.size
            } while (page.items.isNotEmpty() && clipped < page.total)
            // The server does not say the volume and chapter here: what the library said of them is kept.
            val kept = journal.observeJournalWorks(serverId).first().associateBy { it.workId }
            val stored =
                works.keys
                    .chunked(LibraryDao.QUERY_PART)
                    .flatMap { db.library().worksByIds(serverId, it) }
                    .associateBy { it.id }
            val rows =
                works.values.map {
                    val listed = stored[it.id]
                    JournalWorkEntity(
                        serverId,
                        it.id,
                        it.title,
                        JournalNames.toJson(JournalNames.credited(it.authors)),
                        it.coverUrl,
                        it.gone,
                        seriesId = it.series?.id,
                        seriesName = it.series?.name,
                        seriesIndex = it.series?.index,
                        volumeNumber = listed?.volumeNumber ?: kept[it.id]?.volumeNumber,
                        chapterNumber = listed?.chapterNumber ?: kept[it.id]?.chapterNumber,
                        comic = it.kinds?.contains(ItemKind.Comic),
                    )
                }
            // Mostly nothing changed since the last visit: then nothing is written and the timeline is not built again.
            val changed = rows.filter { kept[it.workId] != it }
            if (changed.isNotEmpty()) journal.upsertJournalWorks(changed)
            store(READING_KEY, ApiJson.encodeToString(progressSerializer, reading))
        }

    fun observeSummary(year: Int): Flow<JournalSummaryDto?> =
        journal.observeCache(serverId, summaryKey(year)).map { row ->
            row?.let { runCatching { ApiJson.decodeFromString(JournalSummaryDto.serializer(), it.json) }.getOrNull() }
        }

    fun observeStats(year: Int): Flow<StatsInfoDto?> =
        journal.observeCache(serverId, statsKey(year)).map { row ->
            row?.let { runCatching { ApiJson.decodeFromString(StatsInfoDto.serializer(), it.json) }.getOrNull() }
        }

    /** The last answer about the days of [year], kept for when there is no network. */
    fun observeActivity(year: Int): Flow<ActivityInfoDto?> =
        journal.observeCache(serverId, activityKey(year)).map { row ->
            row?.let { runCatching { ApiJson.decodeFromString(ActivityInfoDto.serializer(), it.json) }.getOrNull() }
        }

    /** An older server answers 404: nothing is kept, and no calendar shows. */
    suspend fun refreshActivity(year: Int): Boolean =
        quietly {
            store(activityKey(year), ApiJson.encodeToString(ActivityInfoDto.serializer(), api.activity(year, tzOffsetMinutes())))
        }

    suspend fun refreshSummary(year: Int): Boolean =
        quietly {
            val summary = api.journalSummary(year, tzOffsetMinutes())
            writer.together(wake = false) {
                // A goal set here and not sent yet stays, also one set while the answer was on its way.
                val waiting = writer.waitingKind(setOf(OutboxKinds.READING_GOAL_PUT))
                val goal = if (waiting) cachedSummary(year)?.goal else summary.goal
                store(summaryKey(year), ApiJson.encodeToString(JournalSummaryDto.serializer(), summary.copy(goal = goal)))
            }
        }

    suspend fun refreshStats(year: Int): Boolean =
        quietly {
            store(statsKey(year), ApiJson.encodeToString(StatsInfoDto.serializer(), api.stats(year, tzOffsetMinutes())))
        }

    /** How many books the user wants to read in [year]; null removes the goal. */
    suspend fun setGoal(
        year: Int,
        books: Int?,
    ): Unit = writer.together {
        val summary = cachedSummary(year) ?: JournalSummaryDto(year.toLong(), 0, 0, 0, 0.0, 0)
        store(summaryKey(year), ApiJson.encodeToString(JournalSummaryDto.serializer(), summary.copy(goal = books?.toLong())))
        writer.queue(OutboxKinds.READING_GOAL_PUT, ReadingGoalOp.serializer(), ReadingGoalOp(year, books?.toLong()), "goal:$year")
    }

    /**
     * The server's Markdown of the journal, in the folder the share sheet may read.
     * @throws java.io.IOException @throws ApiException
     */
    suspend fun export(year: Int?): File {
        flush()
        return withContext(Dispatchers.IO) {
            AnnotationExporter.clear(cacheDir)
            val dir = AnnotationExporter.dir(cacheDir).also { it.mkdirs() }
            val file = File(dir, if (year == null) "Journal.md" else "Journal $year.md")
            api.exportJournal(year, file)
            file
        }
    }

    // ---- what is being typed ----

    /**
     * A review or note that is being written, kept in Room so that it survives a rotation, the process dying and a
     * save that fails. Only signing out removes it unsaved.
     */
    suspend fun reviewDraft(workId: Long): ReviewDraft? =
        journal.cache(serverId, reviewKey(workId))?.let {
            runCatching { ApiJson.decodeFromString(ReviewDraft.serializer(), it.json) }.getOrNull()
        }

    suspend fun keepReviewDraft(
        workId: Long,
        draft: ReviewDraft,
    ) = store(reviewKey(workId), ApiJson.encodeToString(ReviewDraft.serializer(), draft))

    suspend fun dropReviewDraft(workId: Long) = journal.deleteCache(serverId, reviewKey(workId))

    suspend fun noteDraft(clippingId: String): String? = journal.cache(serverId, noteKey(clippingId))?.json

    suspend fun keepNoteDraft(
        clippingId: String,
        text: String,
    ) = store(noteKey(clippingId), text)

    suspend fun dropNoteDraft(clippingId: String) = journal.deleteCache(serverId, noteKey(clippingId))

    private fun reviewKey(workId: Long) = "draft:review:$workId"

    private fun noteKey(id: String) = "draft:note:$id"

    private suspend fun cachedSummary(year: Int): JournalSummaryDto? =
        journal.cache(serverId, summaryKey(year))?.let {
            runCatching { ApiJson.decodeFromString(JournalSummaryDto.serializer(), it.json) }.getOrNull()
        }

    private suspend fun store(
        key: String,
        json: String,
    ) = journal.putCache(JournalCacheEntity(serverId, key, json, clock()))

    private suspend fun quietly(block: suspend () -> Unit): Boolean =
        try {
            block()
            true
        } catch (e: CancellationException) {
            throw e
        } catch (_: IOException) {
            false
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            false
        } catch (_: BadResponseException) {
            false
        }

    private fun tzOffsetMinutes(): Int = TimeZone.getDefault().getOffset(clock()) / 60_000

    private fun summaryKey(year: Int) = "summary:$year"

    private fun statsKey(year: Int) = "stats:$year"

    private fun activityKey(year: Int) = "activity:$year"

    private companion object {
        const val PAGE = 200
        const val READING_KEY = "reading"
    }
}
