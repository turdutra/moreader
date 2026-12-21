package app.moreader.data.journal

import app.moreader.data.api.ApiJson
import app.moreader.data.db.ClippingEntity
import app.moreader.data.model.ClippingKind
import app.moreader.data.model.ItemKind
import kotlinx.serialization.json.JsonObject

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

/** What the clippings view shows: a kind, a book and words. */
data class ClippingFilter(
    val kind: ClippingGroup? = null,
    val workId: Long? = null,
    val query: String = "",
) {
    val active: Boolean get() = kind != null || workId != null || query.isNotBlank()
}

/** The kinds as the filter offers them. */
enum class ClippingGroup(
    val kinds: Set<ClippingKind>,
) {
    Quotes(setOf(ClippingKind.Quote)),
    Images(setOf(ClippingKind.Region, ClippingKind.Page)),
    Moments(setOf(ClippingKind.Moment)),
}

/** What [filter] leaves; the words are looked for in the quote, the note and the book's title and authors. */
fun List<Clipping>.filtered(
    filter: ClippingFilter,
    books: (Long) -> JournalBook,
): List<Clipping> {
    val words = fold(filter.query).split(Regex("\\s+")).filter { it.isNotEmpty() }
    return filter { c ->
        if (filter.kind != null && c.kind !in filter.kind.kinds) return@filter false
        if (filter.workId != null && c.workId != filter.workId) return@filter false
        if (words.isEmpty()) return@filter true
        val book = books(c.workId)
        val said = fold(listOfNotNull(c.quote, c.note, book.title, book.authors).joinToString("\n"))
        words.all { it in said }
    }
}
