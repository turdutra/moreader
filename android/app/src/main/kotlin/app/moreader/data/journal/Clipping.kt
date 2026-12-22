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
