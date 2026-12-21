package app.moreader.feature.reader.marks

import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.locator.normalizeHref
import kotlinx.coroutines.flow.Flow
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlin.math.abs

/** The five highlight colours of ADR 0020, with the colour drawn on the page. */
enum class HighlightColor(
    /** The name the server stores. */
    val wire: String,
    /** Opaque 0xRRGGBB; the engines draw it translucent. */
    val rgb: Int,
) {
    Yellow("yellow", 0xF9D648),
    Green("green", 0x7FD17F),
    Blue("blue", 0x7BB8F5),
    Pink("pink", 0xF59BBE),
    Purple("purple", 0xC39BF0),
    ;

    /** `#f9d648`, for the foliate page. */
    val hex: String get() = "#%06x".format(rgb)

    companion object {
        /** A colour this app does not know (a newer client) is shown as yellow. */
        fun of(wire: String?): HighlightColor = entries.firstOrNull { it.wire == wire } ?: Yellow
    }
}

/** A highlight or a bookmark of this book, as the reader shows it. */
data class ReaderMark(
    val id: String,
    val highlight: Boolean,
    /** The Readium Locator JSON the server stores. */
    val locator: JsonObject,
    val color: HighlightColor,
    val note: String?,
) {
    val position: BookPosition? get() = BookPosition.fromJson(locator)

    /** The marked text of a highlight. */
    val quote: String get() = textPart("highlight")

    val textBefore: String get() = textPart("before")

    val textAfter: String get() = textPart("after")

    private fun textPart(name: String): String =
        ((locator["text"] as? JsonObject)?.get(name) as? JsonPrimitive)?.takeIf { it.isString }?.content.orEmpty()
}

/**
 * The reader's marks, which the app keeps (Room, the outbox, sync): the reader only shows them and says what the user
 * did. The add functions return null, or a message for the user when the mark was refused.
 */
interface ReaderNotes {
    val marks: Flow<List<ReaderMark>>

    suspend fun highlight(
        locator: JsonObject,
        color: HighlightColor,
        note: String? = null,
    ): String?

    suspend fun bookmark(locator: JsonObject): String?

    suspend fun edit(
        id: String,
        color: HighlightColor?,
        note: String?,
    )

    suspend fun remove(id: String)

    /** The user asked for the Markdown export (the app fetches it and offers to share or save it). */
    fun export()
}

/** Marks in reading order: by place in the book, then by the order they were given (oldest first). */
fun List<ReaderMark>.inReadingOrder(): List<ReaderMark> =
    sortedWith(compareBy<ReaderMark> { it.position?.totalProgression ?: 1.0 }.thenBy { it.position?.position ?: 0 })

/** How close two chapter progressions must be to count as the same page. */
private const val SAME_PAGE = 0.001

/**
 * The bookmark of the page shown at [current], if there is one: the same PDF page, or the same chapter at (about) the
 * same place. A highlight is never one.
 */
fun List<ReaderMark>.bookmarkAt(current: BookPosition?): ReaderMark? {
    if (current == null) return null
    return firstOrNull { mark ->
        if (mark.highlight) return@firstOrNull false
        val at = mark.position ?: return@firstOrNull false
        if (normalizeHref(at.href) != normalizeHref(current.href)) return@firstOrNull false
        if (current.href == BookPosition.PDF_HREF) return@firstOrNull at.position == current.position
        val a = at.progression
        val b = current.progression
        if (a != null && b != null) {
            abs(a - b) < SAME_PAGE
        } else {
            val ta = at.totalProgression
            val tb = current.totalProgression
            ta != null && tb != null && abs(ta - tb) < SAME_PAGE
        }
    }
}
