@file:OptIn(ExperimentalReadiumApi::class)

package app.moreader.feature.reader.readium

import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.locator.clampUnit
import app.moreader.feature.reader.locator.normalizeHref
import app.moreader.feature.reader.locator.pdfPage
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.readium.r2.shared.ExperimentalReadiumApi
import org.readium.r2.shared.publication.Link
import org.readium.r2.shared.publication.Locator
import org.readium.r2.shared.publication.Publication
import org.readium.r2.shared.publication.services.locateProgression
import org.readium.r2.shared.publication.services.positions
import org.readium.r2.shared.util.mediatype.MediaType
import kotlin.math.ceil

/** The reading-order link a stored chapter href names, whatever its spelling (see [normalizeHref]). */
internal fun Publication.chapterLink(href: String): Link? {
    val wanted = normalizeHref(href)
    return readingOrder.firstOrNull { normalizeHref(it.url().path.orEmpty()) == wanted }
}

/**
 * Where Readium should open for a position another client (or this one) saved: the chapter and the
 * place in it, else the place in the whole book. Null when the position says nothing that fits this
 * book (a different file, an audio locator): the reader then starts at the beginning.
 */
suspend fun BookPosition.toReadiumLocator(
    publication: Publication,
    format: BookFormat,
): Locator? =
    if (format == BookFormat.Pdf) pdfLocator(publication) else reflowableLocator(publication)

private suspend fun BookPosition.pdfLocator(publication: Publication): Locator? {
    val link = publication.readingOrder.firstOrNull() ?: return null
    val pages = publication.positions().size.takeIf { it > 0 } ?: return null
    val page =
        pdfPage(pages)
            ?: totalProgression?.let { ceil(clampUnit(it) * pages).toInt().coerceIn(1, pages) }
            ?: return null
    return Locator(
        href = link.url(),
        mediaType = link.mediaType ?: MediaType.PDF,
        locations =
            Locator.Locations(
                position = page,
                progression = clampUnit((page - 1).toDouble() / pages),
                totalProgression = clampUnit(page.toDouble() / pages),
            ),
    )
}

private suspend fun BookPosition.reflowableLocator(publication: Publication): Locator? {
    val link = publication.chapterLink(href)
    if (link != null) {
        val base = publication.locatorFromLink(link) ?: return null
        return base.copyWithLocations(
            progression = progression?.let { clampUnit(it) } ?: base.locations.progression,
            totalProgression = totalProgression?.let { clampUnit(it) } ?: base.locations.totalProgression,
            position = position ?: base.locations.position,
        )
    }
    // The chapter is not in this file (it was replaced by another edition): the place in the whole
    // book is still a good guess.
    return totalProgression?.let { publication.locateProgression(clampUnit(it)) }
}

/**
 * What to save for a Readium locator. EPUB: written like the web client does (`epubLocator`), minus
 * the CFI. PDF: like `pdfLocator`, from the page and the page count.
 */
fun Locator.toBookPosition(
    format: BookFormat,
    pages: Int?,
): BookPosition =
    if (format == BookFormat.Pdf) {
        val total = pages?.takeIf { it > 0 }
        val page = locations.position ?: 1
        if (total != null) {
            BookPosition.pdf(page, total)
        } else {
            BookPosition(
                href = BookPosition.PDF_HREF,
                type = BookPosition.PDF_TYPE,
                position = page,
                totalProgression = locations.totalProgression,
            )
        }
    } else {
        BookPosition(
            href = href.path ?: href.toString(),
            type = BookPosition.EPUB_TYPE,
            title = title,
            progression = locations.progression,
            totalProgression = locations.totalProgression,
            position = locations.position,
        )
    }

/** How much text is kept on each side of a highlight: enough to find the right one of equal phrases again. */
private const val CONTEXT_CHARS = 64

/**
 * A locator of an EPUB (a selection, a search hit, the sentence being spoken) in the shape the server stores: the
 * chapter's decoded path, the progression, and the text around it.
 */
fun Locator.toServerJson(): JsonObject {
    val position = toBookPosition(BookFormat.Epub, null).toJson()
    val quoted = text
    val highlight = quoted.highlight ?: return position
    return JsonObject(
        position +
            (
                "text" to
                    buildJsonObject {
                        quoted.before?.let { put("before", it.takeLast(CONTEXT_CHARS)) }
                        put("highlight", highlight)
                        quoted.after?.let { put("after", it.take(CONTEXT_CHARS)) }
                    }
            ),
    )
}

/**
 * The Readium locator of a stored highlight or search hit: the chapter of this file it names, its place and the text,
 * which Readium looks for to draw it. Null when the chapter is not in this file.
 */
suspend fun markLocator(
    json: JsonObject,
    publication: Publication,
): Locator? {
    val position = BookPosition.fromJson(json) ?: return null
    val link = publication.chapterLink(position.href) ?: return null
    val base = publication.locatorFromLink(link) ?: return null
    val text = json["text"] as? JsonObject

    fun part(name: String) = (text?.get(name) as? JsonPrimitive)?.takeIf { it.isString }?.content
    return base.copy(
        title = position.title ?: base.title,
        locations =
            Locator.Locations(
                progression = position.progression?.let { clampUnit(it) },
                totalProgression = position.totalProgression?.let { clampUnit(it) },
                position = position.position,
            ),
        text = Locator.Text(before = part("before"), highlight = part("highlight"), after = part("after")),
    )
}
