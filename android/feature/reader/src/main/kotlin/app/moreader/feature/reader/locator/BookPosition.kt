package app.moreader.feature.reader.locator

import app.moreader.feature.reader.BookFormat
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import kotlin.math.floor
import kotlin.math.roundToInt

/**
 * A reading position, in the Readium Locator shape the server stores for every client (PLAN.md,
 * "Positions"; ADR 0010). This is the same model as `web/src/lib/reader/locator.ts`, and the
 * fixtures in `src/test/resources/locators` hold locators the web client wrote.
 *
 * - **EPUB**: `href` is the chapter's path inside the zip, *decoded* (`OEBPS/ch 2.xhtml`, what
 *   foliate-js calls `section.id`), `progression` the place inside it, `totalProgression` in the
 *   whole book. The web adds a `cfi`; this app never writes one (Readium cannot use it) and the
 *   web client falls back to href + progression when it is missing.
 * - **MOBI / FB2**: `href` is the section number as text (`"12"`), the rest as for EPUB.
 * - **PDF**: `href` is `pdf` and `position` the 1-based page.
 */
data class BookPosition(
    val href: String,
    val type: String? = null,
    val title: String? = null,
    /** Position inside the chapter, 0 to 1. */
    val progression: Double? = null,
    /** Position in the whole book, 0 to 1. */
    val totalProgression: Double? = null,
    /** 1-based ordinal position (the page, for a PDF). */
    val position: Int? = null,
    /** An EPUB CFI written by the web client. Kept so foliate-js can use it; never written by Readium. */
    val cfi: String? = null,
) {
    /** The percent (0 to 100, two decimals) the server stores for this position. */
    val percent: Double get() = percentOf(totalProgression ?: 0.0)

    fun toJson(): JsonObject =
        buildJsonObject {
            put("href", href)
            type?.let { put("type", it) }
            title?.takeIf { it.isNotBlank() }?.let { put("title", it) }
            put(
                "locations",
                buildJsonObject {
                    totalProgression?.let { put("totalProgression", clampUnit(it)) }
                    progression?.let { put("progression", clampUnit(it)) }
                    position?.let { put("position", it) }
                    cfi?.takeIf { it.isNotEmpty() }?.let { put("cfi", it) }
                },
            )
        }

    companion object {
        const val EPUB_TYPE = "application/xhtml+xml"
        const val PDF_TYPE = "application/pdf"

        /** `href` of every PDF position (the web client writes the same). */
        const val PDF_HREF = "pdf"

        /** The position of a PDF page, written exactly as the web reader does (`pdfLocator`). */
        fun pdf(
            page: Int,
            pages: Int,
        ): BookPosition {
            val total = maxOf(1, pages)
            val p = page.coerceIn(1, total)
            return BookPosition(
                href = PDF_HREF,
                type = PDF_TYPE,
                position = p,
                progression = clampUnit((p - 1).toDouble() / total),
                totalProgression = clampUnit(p.toDouble() / total),
            )
        }

        /**
         * Reads the JSON the server returns for `locator`. Null when it is not a locator (no text
         * `href`). Like the web's `parseLocator`: values out of range are clamped, wrong types are
         * dropped, unknown keys are ignored.
         */
        fun fromJson(value: JsonElement?): BookPosition? {
            val obj = value as? JsonObject ?: return null
            val href = (obj["href"] as? JsonPrimitive)?.takeIf { it.isString }?.content ?: return null
            val locations = obj["locations"] as? JsonObject
            return BookPosition(
                href = href,
                type = obj.text("type"),
                title = obj.text("title"),
                progression = locations?.unit("progression"),
                totalProgression = locations?.unit("totalProgression"),
                position = locations?.number("position")?.let { floor(it).toInt() }?.takeIf { it > 0 },
                cfi = locations?.text("cfi")?.takeIf { it.isNotEmpty() },
            )
        }
    }
}

/** A number clamped to 0..1 (like the web's `clampUnit`); not finite becomes [fallback]. */
fun clampUnit(
    value: Double?,
    fallback: Double = 0.0,
): Double = if (value == null || !value.isFinite()) fallback else value.coerceIn(0.0, 1.0)

/** A fraction (0..1) as the percent the server stores: 0 to 100 with two decimals (`percentOf`). */
fun percentOf(fraction: Double): Double = (clampUnit(fraction) * 10_000).roundToInt() / 100.0

private fun JsonObject.text(key: String): String? = (this[key] as? JsonPrimitive)?.takeIf { it.isString }?.contentOrNull

private fun JsonObject.number(key: String): Double? {
    val p = this[key] as? JsonPrimitive ?: return null
    if (p.isString || p is JsonNull) return null
    return p.doubleOrNull ?: p.longOrNull?.toDouble() ?: p.intOrNull?.toDouble()
}

private fun JsonObject.unit(key: String): Double? = number(key)?.takeIf { it.isFinite() }?.let { clampUnit(it) }

/** The page a stored PDF locator points at, clamped into the book (web: `pdfPageOf`). */
fun BookPosition.pdfPage(pages: Int): Int? {
    val p = position ?: return null
    return p.coerceIn(1, maxOf(1, pages))
}

/** What the format's own engine should be told to open at. Mirrors `restoreTarget` of `locator.ts`. */
sealed interface RestoreTarget {
    data class Cfi(
        val cfi: String,
    ) : RestoreTarget

    data class Chapter(
        val href: String,
        val progression: Double,
    ) : RestoreTarget

    data class Fraction(
        val fraction: Double,
    ) : RestoreTarget
}

/**
 * The most exact target the position gives: its CFI (only if [useCfi]: foliate-js reads it, Readium
 * does not), else the chapter and the place in it, else the position in the whole book. Null when
 * there is nothing to restore from.
 */
fun BookPosition.restoreTarget(useCfi: Boolean): RestoreTarget? =
    when {
        useCfi && cfi != null -> RestoreTarget.Cfi(cfi)
        progression != null -> RestoreTarget.Chapter(href, progression)
        totalProgression != null -> RestoreTarget.Fraction(totalProgression)
        else -> null
    }

/** The saved position of [format]; a PDF locator is only valid for a PDF, and the reverse. */
fun BookPosition.isFor(format: BookFormat): Boolean = (href == BookPosition.PDF_HREF) == (format == BookFormat.Pdf)
