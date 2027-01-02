package app.moreader.feature.reader.picture

import org.jsoup.Jsoup
import org.jsoup.parser.Parser
import java.net.URI
import java.net.URISyntaxException

/** Any address works: both sides are resolved against it. */
private val BASE = URI("https://book/")

private fun resolve(
    from: URI,
    href: String,
): URI? =
    try {
        from.resolve(URI(href.trim().replace(" ", "%20")))
    } catch (_: URISyntaxException) {
        null
    } catch (_: IllegalArgumentException) {
        null
    }

/**
 * The `alt` of the picture [image] (its address in the book) on the page [chapter] whose markup is [html]. Readium names the
 * tapped picture and its `aria-label`, not its `alt`.
 */
fun altOf(
    html: String,
    chapter: String,
    image: String,
): String? {
    val page = resolve(BASE, chapter) ?: return null
    val wanted = resolve(BASE, image) ?: return null
    return Jsoup
        .parse(html)
        .select("img[src]")
        .firstOrNull { resolve(page, it.attr("src")) == wanted }
        ?.attr("alt")
        ?.trim()
        ?.takeIf { it.isNotEmpty() }
}

/** The picture an `<svg>` shows (a cover, mostly): the address of its `<image>` in the book, or null. */
fun svgImage(
    svg: String,
    chapter: String,
): String? {
    val href =
        Jsoup
            .parse(svg, "", Parser.xmlParser())
            .getElementsByTag("image")
            .firstOrNull()
            ?.let { it.attr("xlink:href").ifEmpty { it.attr("href") } }
            ?.takeIf { it.isNotEmpty() } ?: return null
    val page = resolve(BASE, chapter) ?: return null
    val at = resolve(page, href) ?: return null
    return if (at.scheme == BASE.scheme && at.host == BASE.host) BASE.relativize(at).toString() else null
}
