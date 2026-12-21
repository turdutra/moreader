package app.moreader.data.journal

import app.moreader.data.model.ReadStatus
import app.moreader.data.sync.MyReview
import java.text.Normalizer
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.DateTimeParseException
import java.util.Locale

/*
 * The Journal (ADR 0023) as data: the same rules as the server's `db::journal`, applied to what Room holds, so that
 * the timeline reads offline and shows a change the moment it is made. No Android, no IO.
 */

/** The book of an entry. */
data class JournalBook(
    val workId: Long,
    val title: String,
    /** "A, B". */
    val authors: String = "",
    val coverUrl: String? = null,
    /** Its files are gone from the server: there is no book page to open. */
    val gone: Boolean = false,
)

enum class DatePrecision { Day, Month, Unknown }

data class JournalRead(
    /** Negative while it exists only on this device. */
    val id: Long,
    val workId: Long,
    val status: ReadStatus,
    val startedOn: String? = null,
    val finishedOn: String? = null,
    val precision: DatePrecision = DatePrecision.Day,
    /** Unix seconds. */
    val createdAt: Long = 0,
)

/** What a clipping contributes to the timeline: the count of its book and the words the search finds. */
data class ClippedText(
    val workId: Long,
    val quote: String? = null,
    val note: String? = null,
)

/** Where the user is in a book: its most recently saved position. */
data class BookProgress(
    val itemId: Long,
    val percent: Double,
    val updatedAt: Long,
)

data class JournalEntry(
    val book: JournalBook,
    /** Null for a review of a book without any read ("Earlier"). */
    val read: JournalRead?,
    /** The day it is filed under; null: unknown date ("Earlier"). */
    val date: LocalDate?,
    /** The review of the book, on the one entry that carries it. */
    val review: MyReview?,
    /** The book has a review, here or on another entry. */
    val hasReview: Boolean,
    val clippings: Int,
    val progress: BookProgress? = null,
    /** The words of the book's review and clippings, folded, for the search. */
    internal val said: String = "",
) {
    val workId: Long get() = book.workId

    /** Tells entries apart in a list and in a link. */
    val key: String get() = read?.let { "read-${it.id}" } ?: "work-${book.workId}"
}

data class Journal(
    /** Finished and abandoned reads, newest first, unknown dates last. */
    val timeline: List<JournalEntry> = emptyList(),
    /** Open reads with status "reading", most recently read first. */
    val readingNow: List<JournalEntry> = emptyList(),
    /** Reviews of books with no read at all. */
    val withoutRead: List<JournalEntry> = emptyList(),
) {
    /** The years that have entries, newest first. */
    val years: List<Int> get() = timeline.mapNotNull { it.date?.year }.distinct().sortedDescending()

    val isEmpty: Boolean get() = timeline.isEmpty() && readingNow.isEmpty() && withoutRead.isEmpty()
}

data class JournalFilter(
    val year: Int? = null,
    /** Finished or abandoned. */
    val status: ReadStatus? = null,
    /** Only entries that carry a review with text. */
    val withReview: Boolean = false,
    val query: String = "",
) {
    val active: Boolean get() = year != null || status != null || withReview || query.isNotBlank()
}

/** Lower case without accents, as the search compares. */
fun fold(text: String): String =
    Normalizer
        .normalize(text, Normalizer.Form.NFD)
        .replace(Regex("\\p{Mn}+"), "")
        .lowercase(Locale.ROOT)

private fun parseDay(value: String?): LocalDate? =
    try {
        value?.let { LocalDate.parse(it.take(10)) }
    } catch (_: DateTimeParseException) {
        null
    }

/** The day a read is filed under: when it ended, else started, else was added; null when unknown. */
fun dateOf(read: JournalRead): LocalDate? =
    if (read.precision == DatePrecision.Unknown) {
        null
    } else {
        parseDay(read.finishedOn) ?: parseDay(read.startedOn) ?: LocalDate.ofEpochDay(read.createdAt.floorDiv(86_400))
    }

/** Newest first; unknown dates last. A read not sent yet (negative id) counts as the newer one of a day. */
private val NEWEST_FIRST: Comparator<JournalRead> =
    compareByDescending<JournalRead> { dateOf(it) ?: LocalDate.MIN }
        .thenByDescending { if (it.id < 0) Long.MAX_VALUE / 2 - it.id else it.id }

fun buildJournal(
    reads: List<JournalRead>,
    reviews: Map<Long, MyReview>,
    books: (Long) -> JournalBook,
    clippings: List<ClippedText> = emptyList(),
    progress: Map<Long, BookProgress> = emptyMap(),
): Journal {
    val clippingsByWork = clippings.groupBy { it.workId }
    val said =
        (reviews.keys + clippingsByWork.keys).associateWith { id ->
            fold(
                buildString {
                    reviews[id]?.body?.let { appendLine(it) }
                    clippingsByWork[id]?.forEach {
                        it.quote?.let(::appendLine)
                        it.note?.let(::appendLine)
                    }
                },
            )
        }

    fun entry(
        read: JournalRead?,
        workId: Long,
        review: MyReview?,
    ) = JournalEntry(
        book = books(workId),
        read = read,
        date = read?.let(::dateOf),
        review = review,
        hasReview = workId in reviews,
        clippings = clippingsByWork[workId]?.size ?: 0,
        said = said[workId].orEmpty(),
    )

    val ended = reads.filter { it.status == ReadStatus.Finished || it.status == ReadStatus.Abandoned }.sortedWith(NEWEST_FIRST)
    val open = reads.filter { it.status == ReadStatus.Reading }.sortedWith(NEWEST_FIRST)
    // One review per book: the newest ended read carries it, else the open one.
    val carriers = HashMap<Long, Long>()
    ended.forEach { carriers.putIfAbsent(it.workId, it.id) }
    open.forEach { carriers.putIfAbsent(it.workId, it.id) }

    fun reviewOf(read: JournalRead) = reviews[read.workId]?.takeIf { carriers[read.workId] == read.id }

    return Journal(
        timeline = ended.map { entry(it, it.workId, reviewOf(it)) },
        readingNow =
            open
                .map { entry(it, it.workId, reviewOf(it)).copy(progress = progress[it.workId]) }
                .sortedByDescending { it.progress?.updatedAt ?: it.read?.createdAt ?: 0 },
        withoutRead =
            reviews.keys
                .filter { it !in carriers }
                .sorted()
                .map { entry(null, it, reviews[it]) },
    )
}

/** What [filter] leaves of the journal. "Reading now" is not filtered. */
fun Journal.filtered(filter: JournalFilter): Journal {
    val words = fold(filter.query).split(Regex("\\s+")).filter { it.isNotEmpty() }

    fun matches(entry: JournalEntry): Boolean {
        if (filter.withReview && entry.review?.body.isNullOrBlank()) return false
        if (words.isEmpty()) return true
        val names = fold(entry.book.title + "\n" + entry.book.authors)
        return words.all { it in names || it in entry.said }
    }
    val dated = filter.year != null || filter.status != null
    return copy(
        timeline =
            timeline.filter {
                (filter.year == null || it.date?.year == filter.year) &&
                    (filter.status == null || it.read?.status == filter.status) &&
                    matches(it)
            },
        withoutRead = if (dated) emptyList() else withoutRead.filter(::matches),
    )
}

/** A part of the timeline: a month, or "Earlier" ([month] null). */
data class JournalMonth(
    val month: YearMonth?,
    val entries: List<JournalEntry>,
)

/** By month, newest first; the unknown dates and the reviews without a read come last, under "Earlier". */
fun Journal.months(): List<JournalMonth> {
    val dated =
        timeline
            .filter { it.date != null }
            .groupBy { YearMonth.from(it.date) }
            .map { (month, entries) -> JournalMonth(month, entries) }
    val earlier = timeline.filter { it.date == null } + withoutRead
    return if (earlier.isEmpty()) dated else dated + JournalMonth(null, earlier)
}

/**
 * The entry a link means: the read [readId]; else the entry of [workId] that carries the review; else any entry of
 * the book. Null when the book is not in the journal (it was never read).
 */
fun Journal.target(
    readId: Long?,
    workId: Long?,
): JournalEntry? {
    val all = timeline + readingNow + withoutRead
    if (readId != null) all.firstOrNull { it.read?.id == readId }?.let { return it }
    if (workId == null) return null
    val mine = all.filter { it.workId == workId }
    return mine.firstOrNull { it.review != null } ?: mine.firstOrNull()
}

/** Whether a review written now has a read to sit on; else the app asks when the book was read. */
fun Journal.hasReadFor(workId: Long): Boolean = (timeline + readingNow).any { it.workId == workId }
