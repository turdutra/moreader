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
    /** As the library cache has them; null when the book is not in it or in no series. */
    val seriesId: Long? = null,
    val seriesName: String? = null,
    val seriesIndex: Double? = null,
    val volume: Double? = null,
    val chapter: Double? = null,
    val comic: Boolean = false,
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

/** What a clipping contributes to the timeline: the count of its book, its date and the words the search finds. */
data class ClippedText(
    val workId: Long,
    val quote: String? = null,
    val note: String? = null,
    val id: String = "",
    /** Unix seconds. */
    val createdAt: Long = 0,
)

/** Where the user is in a book: its most recently saved position. */
data class BookProgress(
    val itemId: Long,
    val percent: Double,
    val updatedAt: Long,
)

data class JournalEntry(
    val book: JournalBook,
    /** Null for a book without a read: it has clippings (dated by the newest), or only a review ("Earlier"). */
    val read: JournalRead?,
    /** The day it is filed under; null: unknown date ("Earlier"). */
    val date: LocalDate?,
    /** The review of the book, on the one entry that carries it. */
    val review: MyReview?,
    /** The book has a review, here or on another entry. */
    val hasReview: Boolean,
    /** The book's clippings, on the one entry that carries them: its newest read, or its only card. */
    val clippings: Int,
    val progress: BookProgress? = null,
    /** The words of the book's review, folded, for the search. */
    internal val said: String = "",
    /** The clippings carried, with their words folded, newest first. */
    internal val quoted: List<Pair<String, String>> = emptyList(),
    /** Set by a search that found its words in a clipping: the newest clipping that has them. */
    val matched: String? = null,
) {
    val workId: Long get() = book.workId

    /** Tells entries apart in a list and in a link. */
    val key: String get() = read?.let { "read-${it.id}" } ?: "work-${book.workId}"
}

data class Journal(
    /** Finished and abandoned reads and books with only clippings, newest first, unknown dates last. */
    val timeline: List<JournalEntry> = emptyList(),
    /** Open reads with status "reading", most recently read first. */
    val readingNow: List<JournalEntry> = emptyList(),
    /** Reviews of books with no read and no clipping. */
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
    val clippingsByWork = clippings.groupBy { it.workId }.mapValues { (_, list) -> list.sortedByDescending { it.createdAt } }

    fun entry(
        read: JournalRead?,
        workId: Long,
        review: MyReview?,
        carries: Boolean,
        date: LocalDate? = read?.let(::dateOf),
    ): JournalEntry {
        val mine = if (carries) clippingsByWork[workId].orEmpty() else emptyList()
        return JournalEntry(
            book = books(workId),
            read = read,
            date = date,
            review = review,
            hasReview = workId in reviews,
            clippings = mine.size,
            said = reviews[workId]?.body?.let(::fold).orEmpty(),
            quoted = mine.map { it.id to fold(listOfNotNull(it.quote, it.note).joinToString("\n")) },
        )
    }

    val ended = reads.filter { it.status == ReadStatus.Finished || it.status == ReadStatus.Abandoned }.sortedWith(NEWEST_FIRST)
    val open = reads.filter { it.status == ReadStatus.Reading }.sortedWith(NEWEST_FIRST)
    // One review and one set of clippings per book: the newest ended read carries them, else the open one.
    val carriers = HashMap<Long, Long>()
    ended.forEach { carriers.putIfAbsent(it.workId, it.id) }
    open.forEach { carriers.putIfAbsent(it.workId, it.id) }

    fun of(read: JournalRead): JournalEntry {
        val carries = carriers[read.workId] == read.id
        return entry(read, read.workId, reviews[read.workId]?.takeIf { carries }, carries)
    }

    val clippedOnly =
        clippingsByWork
            .filterKeys { it !in carriers }
            .map { (workId, list) ->
                val day = LocalDate.ofEpochDay(list.first().createdAt.floorDiv(86_400))
                entry(null, workId, reviews[workId], carries = true, date = day) to list.first().createdAt
            }.sortedByDescending { it.second }
            .map { it.first }

    return Journal(
        // Stable: among entries of one day the reads keep their order.
        timeline = (clippedOnly + ended.map(::of)).sortedByDescending { it.date ?: LocalDate.MIN },
        readingNow =
            open
                .map { of(it).copy(progress = progress[it.workId]) }
                .sortedByDescending { it.progress?.updatedAt ?: it.read?.createdAt ?: 0 },
        withoutRead =
            reviews.keys
                .filter { it !in carriers && it !in clippingsByWork }
                .sorted()
                .map { entry(null, it, reviews[it], carries = true) },
    )
}

/**
 * [text] from a little before the first of [words] in it, so that a search shows what it found even far into a long
 * quote or note.
 */
fun excerpt(
    text: String,
    words: List<String>,
    before: Int = 40,
): String {
    // Folding drops and splits characters: each folded one remembers where it came from.
    val folded = StringBuilder(text.length)
    val origin = ArrayList<Int>(text.length)
    var i = 0
    while (i < text.length) {
        val next = i + Character.charCount(text.codePointAt(i))
        val part = fold(text.substring(i, next))
        folded.append(part)
        repeat(part.length) { origin.add(i) }
        i = next
    }
    val at = words.map { folded.indexOf(it) }.filter { it >= 0 }.minOrNull() ?: return text
    var from = origin.getOrElse(at) { 0 } - before
    if (from <= 0) return text
    if (text[from].isLowSurrogate()) from--
    return "…" + text.substring(from).trimStart()
}

/** The words a search looks for. */
fun searchWords(query: String): List<String> = fold(query).split(Regex("\\s+")).filter { it.isNotEmpty() }

/** What [filter] leaves of the journal. "Reading now" is not filtered, but says which of its clippings matched. */
fun Journal.filtered(filter: JournalFilter): Journal {
    val words = searchWords(filter.query)

    /** Null when [entry] is left out. */
    fun match(
        entry: JournalEntry,
        strict: Boolean = true,
    ): JournalEntry? {
        if (strict && filter.withReview && entry.review?.body.isNullOrBlank()) return null
        if (words.isEmpty()) return entry
        val here = fold(entry.book.title + "\n" + entry.book.authors) + "\n" + entry.said
        val missing = words.filter { it !in here }
        if (missing.isEmpty()) return entry
        if (missing.any { word -> entry.quoted.none { word in it.second } }) return null
        // The clipping with most of the words that only the clippings have.
        val best = entry.quoted.maxByOrNull { (_, text) -> missing.count { it in text } }
        return entry.copy(matched = best?.first)
    }
    val dated = filter.year != null || filter.status != null
    return copy(
        readingNow = readingNow.map { match(it, strict = false) ?: it },
        timeline =
            timeline
                .filter {
                    (filter.year == null || it.date?.year == filter.year) &&
                        (filter.status == null || it.read?.status == filter.status)
                }.mapNotNull { match(it) },
        withoutRead = if (dated) emptyList() else withoutRead.mapNotNull { match(it) },
    )
}

/**
 * The books finished in [year], each counted once however often it was read: what a reading goal is measured by, as the
 * web measures it (`distinct_works`). From what the phone holds, so that it is right offline. Reads of unknown date
 * belong to no year.
 */
fun Journal.finishedBooks(year: Int): Int =
    timeline
        .filter { entry ->
            val read = entry.read
            read != null && read.status == ReadStatus.Finished && entry.date?.year == year
        }.distinctBy { it.workId }
        .size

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
fun Journal.hasReadFor(workId: Long): Boolean = (timeline + readingNow).any { it.workId == workId && it.read != null }
