package app.moreader.feature.reader.readium

import app.moreader.feature.reader.OwnFont
import org.readium.r2.shared.util.Url
import org.readium.r2.shared.util.data.Container
import org.readium.r2.shared.util.file.FileResource
import org.readium.r2.shared.util.resource.Resource

/** Where the user's own fonts are in the book's own origin. No book has a folder of this name. */
internal const val FONT_FOLDER = "moreader-fonts/"

/**
 * The book with the user's own fonts in it (ADR 0039): they reach the page the way its pictures do, through the container
 * Readium serves from, never over the network.
 */
internal class FontContainer(
    private val book: Container<Resource>,
    fonts: List<OwnFont>,
) : Container<Resource> {
    private val files = fonts.filter(OwnFont::isSafe).associateBy { checkNotNull(Url(FONT_FOLDER + it.path)) }

    override val sourceUrl = book.sourceUrl

    override val entries: Set<Url> = book.entries + files.keys

    override fun get(url: Url): Resource? = files[url]?.let { FileResource(it.file) } ?: book[url]

    override fun close() = book.close()
}
