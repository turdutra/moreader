@file:OptIn(ExperimentalReadiumApi::class)

package app.moreader.feature.reader.readium

import app.moreader.feature.reader.picture.TappedPicture
import app.moreader.feature.reader.picture.altOf
import app.moreader.feature.reader.picture.svgImage
import org.readium.r2.shared.ExperimentalReadiumApi
import org.readium.r2.shared.publication.Publication
import org.readium.r2.shared.publication.services.content.Content
import org.readium.r2.shared.util.Url
import org.readium.r2.shared.util.getOrElse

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
            val alt = page?.let { altOf(it, chapter, url.toString()) } ?: element.accessibilityLabel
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
        resource.read().getOrElse { null }
    } finally {
        resource.close()
    }
}
