package app.moreader.data.journal

import app.moreader.data.api.ApiJson
import app.moreader.data.db.ClippingEntity
import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ItemKind
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.doubleOrNull

/** A rectangle of a page as fractions of it, from the top left. */
data class PageRect(
    val x: Double,
    val y: Double,
    val w: Double,
    val h: Double,
) {
    companion object {
        val WHOLE = PageRect(0.0, 0.0, 1.0, 1.0)
    }
}

/** A clipping as the screens see it. */
data class Clipping(
    val id: String,
    val workId: Long,
    /** Null once the file is gone from the server: the text stays, with nothing to open. */
    val itemId: Long?,
    val itemKind: ItemKind?,
    val kind: ClippingKind,
    val quote: String?,
    val note: String?,
    /** A Readium Locator (ebook quotes). */
    val locator: JsonObject?,
    /** 0 for the first page. */
    val pageIndex: Int?,
    val rect: PageRect?,
    val positionS: Double?,
    val spanS: Double?,
    /** Unix seconds. */
    val createdAt: Long,
) {
    /** Whether its image is drawn from a page (a region or a whole page). */
    val isImage: Boolean get() = kind == ClippingKind.Region || kind == ClippingKind.Page
}

fun ClippingEntity.toClipping(): Clipping =
    Clipping(
        id = id,
        workId = workId,
        itemId = itemId,
        itemKind = itemKind?.let { wire -> ItemKind.entries.firstOrNull { it.wire == wire } },
        kind = ClippingKind.entries.firstOrNull { it.wire == kind } ?: ClippingKind.Unknown,
        quote = quote,
        note = note,
        locator = locatorJson?.let { runCatching { ApiJson.parseToJsonElement(it) as? JsonObject }.getOrNull() },
        pageIndex = pageIndex?.toInt(),
        rect = rectX?.let { x -> PageRect(x, rectY ?: 0.0, rectW ?: 1.0, rectH ?: 1.0) },
        positionS = positionS,
        spanS = spanS,
        createdAt = createdAt,
    )

/** The kinds as the filter of a book's clippings offers them. */
enum class ClippingGroup(
    val kinds: Set<ClippingKind>,
) {
    Quotes(setOf(ClippingKind.Quote)),
    Images(setOf(ClippingKind.Region, ClippingKind.Page)),
    Moments(setOf(ClippingKind.Moment)),
}

enum class ClippingOrder { Newest, Book }

/** How far into its file a clipping is: the page, the time, or how far through an ebook. */
private fun placeOf(c: Clipping): Double {
    c.pageIndex?.let { return it.toDouble() }
    c.positionS?.let { return it }
    val locations = c.locator?.get("locations") as? JsonObject ?: return 0.0
    return listOf("totalProgression", "position", "progression")
        .firstNotNullOfOrNull { (locations[it] as? JsonPrimitive)?.doubleOrNull } ?: 0.0
}

/** The clippings of one book, newest first or in the book's order (one file after the other). */
fun List<Clipping>.ofBook(
    workId: Long,
    kind: ClippingGroup? = null,
    order: ClippingOrder = ClippingOrder.Newest,
): List<Clipping> {
    val mine = filter { it.workId == workId && (kind == null || it.kind in kind.kinds) }
    return when (order) {
        ClippingOrder.Newest -> mine.sortedByDescending { it.createdAt }
        ClippingOrder.Book -> mine.sortedWith(compareBy({ it.itemId ?: Long.MAX_VALUE }, ::placeOf, { it.createdAt }))
    }
}

/** A heading or a clipping of the page that lists clippings. */
sealed interface ClippingRow {
    val key: String

    data class Volume(
        val workId: Long,
        val title: String,
    ) : ClippingRow {
        override val key get() = "volume-$workId"
    }

    data class Item(
        val clipping: Clipping,
    ) : ClippingRow {
        override val key get() = clipping.id
    }
}

/**
 * The books of [workId]'s series that have clippings, in reading order: as [volumes] (the server's order, when it is
 * stored) has them, else by series index, then title. Only [workId] when it is in no series.
 */
fun JournalData.clippedVolumes(
    workId: Long,
    volumes: List<Long> = emptyList(),
): List<Long> {
    val series = book(workId).seriesId
    val order = volumes.withIndex().associate { (index, id) -> id to index }
    val clipped = clippings.mapTo(HashSet()) { it.workId }
    return clipped
        .filter { it == workId || it in order || (series != null && book(it).seriesId == series) }
        .sortedWith(
            compareBy<Long> { order[it] ?: Int.MAX_VALUE }
                .thenBy(nullsLast()) { book(it).run { seriesIndex ?: volume } }
                .thenBy(nullsLast()) { book(it).chapter }
                .thenBy { fold(book(it).title) },
        )
}

/** Comics and manga open on the whole series. */
fun JournalData.isComic(workId: Long): Boolean =
    book(workId).comic || clippings.any { it.workId == workId && it.itemKind == ItemKind.Comic }

/** Whether the quote or the note has every one of [words]. */
private fun Clipping.says(words: List<String>): Boolean {
    if (words.isEmpty()) return true
    val text = fold(listOfNotNull(quote, note).joinToString("\n"))
    return words.all { it in text }
}

/**
 * What the page lists for [books]: with [headings] each volume under its title and in its own order, else one book in
 * [order].
 */
fun JournalData.clippingRows(
    books: List<Long>,
    headings: Boolean,
    kind: ClippingGroup? = null,
    order: ClippingOrder = ClippingOrder.Newest,
    query: String = "",
): List<ClippingRow> {
    val words = searchWords(query)
    val wanted = books.toSet()
    val found = clippings.filter { it.workId in wanted && it.says(words) }.groupBy { it.workId }
    return books.flatMap { workId ->
        val mine = found[workId].orEmpty().ofBook(workId, kind, if (headings) ClippingOrder.Book else order)
        val rows = mine.map { ClippingRow.Item(it) }
        if (headings && rows.isNotEmpty()) listOf(ClippingRow.Volume(workId, book(workId).title)) + rows else rows
    }
}
