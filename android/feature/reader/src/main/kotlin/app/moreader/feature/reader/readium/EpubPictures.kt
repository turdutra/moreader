@file:OptIn(ExperimentalReadiumApi::class)

package app.moreader.feature.reader.readium

import app.moreader.feature.reader.picture.BookPictures
import app.moreader.feature.reader.picture.TappedPicture
import app.moreader.feature.reader.picture.altOf
import app.moreader.feature.reader.picture.svgImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.readium.r2.shared.ExperimentalReadiumApi
import org.readium.r2.shared.publication.Publication
import org.readium.r2.shared.publication.services.content.Content
import org.readium.r2.shared.util.Url
import org.readium.r2.shared.util.getOrElse
import org.readium.r2.shared.util.resource.Resource

/** The tapped element as a picture to show large; null when it is none that can be. */
internal suspend fun epubPicture(
    publication: Publication,
    element: Content.Element,
): TappedPicture? {
    val chapter = element.locator.href.toString()
    return when (element) {
        is Content.ImageElement -> {
            val url = element.embeddedLink.url()
            val page = read(publication, element.locator.href)?.toString(Charsets.UTF_8)
            // The chapter can be a whole book in one file, and the tap is answered on the main thread.
            val alt =
                page?.let { withContext(Dispatchers.Default) { altOf(it, chapter, url.toString()) } } ?: element.accessibilityLabel
            TappedPicture(alt) { read(publication, url) }
        }

        is Content.SvgElement -> {
            val url = svgImage(element.svg, chapter)?.let { Url(it) } ?: return null
            TappedPicture(element.accessibilityLabel) { read(publication, url) }
        }

        else -> {
            null
        }
    }
}

private suspend fun read(
    publication: Publication,
    url: Url,
): ByteArray? {
    val resource = publication.get(url) ?: return null
    return try {
        readBounded(resource)
    } finally {
        resource.close()
    }
}

/**
 * All of [resource], or null when it is larger than any picture that is shown ([BookPictures.MAX_BYTES]): a few KB in a zip can
 * be gigabytes when they are read, and would end the app. What the book says of its length is only where to begin.
 */
internal suspend fun readBounded(
    resource: Resource,
    most: Int = BookPictures.MAX_BYTES,
): ByteArray? {
    val length = resource.length().getOrElse { null }
    if (length != null && length > most) return null
    // One byte more than there should be tells a book that lied.
    val bytes = resource.read(0L..(length ?: most.toLong())).getOrElse { null } ?: return null
    return bytes.takeIf { it.size <= (length ?: most.toLong()) }
}
