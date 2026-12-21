package app.moreader.feature.reader.safety

import org.jsoup.nodes.DataNode
import org.jsoup.nodes.Document
import org.jsoup.nodes.Element
import org.jsoup.nodes.TextNode

/**
 * Takes the references to other hosts out of a book's markup and style sheets, so that opening a book never
 * asks the network for anything: a remote `<img>`, `<link rel=stylesheet>`, `url()` or `@import` would reveal
 * the reader's address and what they read (ADR 0013). A book that is read from a local file has no use for
 * them: its images, fonts and styles are inside the file.
 *
 * This is the first layer; the page's Content-Security-Policy and Readium's own request handling (it answers
 * every request of the WebView itself) are the others. The standalone SVG pages of an EPUB have no `<head>` for
 * a policy, so for them this and Readium's handling are what there is.
 *
 * Plain links (`<a href>`, `<area href>`) stay: following one is the reader's decision (the app asks first).
 */
object RemoteReferences {
    /** Attributes that make the browser load the URL they hold. */
    private val LOADING_ATTRIBUTES = listOf("src", "poster", "href", "xlink:href", "background", "lowsrc", "data", "manifest")

    /** Elements whose `href` is a link the reader may follow, not something that is loaded. */
    private val LINK_ELEMENTS = setOf("a", "area")

    private val SCHEME = Regex("^([a-z][a-z0-9+.-]*):")
    private val IMPORT = Regex("@import\\b[^;{}]*;?", RegexOption.IGNORE_CASE)
    private val URL = Regex("url\\(\\s*(?:\"([^\"]*)\"|'([^']*)'|([^)\"'\\s]*))\\s*\\)", RegexOption.IGNORE_CASE)
    private val IMAGE_SET = Regex("image-set\\(", RegexOption.IGNORE_CASE)

    /** Is [value] a URL that is not part of the book: any scheme but `data:`, or a scheme-relative `//host/...`. */
    fun isRemote(value: String?): Boolean {
        if (value.isNullOrBlank()) return false
        val compact = value.filter { it.code > 0x20 }.lowercase()
        if (compact.startsWith("//")) return true
        val scheme = SCHEME.find(compact)?.groupValues?.get(1) ?: return false
        return scheme != "data"
    }

    /** CSS without `@import`, without `url()` that points outside the book, without `image-set()`. */
    fun scrubCss(css: String): String {
        if ('@' !in css && "url" !in css.lowercase() && "image-set" !in css.lowercase()) return css
        var out = IMPORT.replace(css, "")
        out =
            URL.replace(out) { m ->
                val target = m.groupValues[1].ifEmpty { m.groupValues[2] }.ifEmpty { m.groupValues[3] }
                // A backslash escape can spell a scheme the checks do not see: refuse those too.
                if (isRemote(target) || '\\' in target) "url()" else m.value
            }
        // `image-set("https://x" 1x)` names its URL as a string: make the declaration invalid.
        return IMAGE_SET.replace(out, "moreader-removed(")
    }

    /** Applies the rules above to every element of [doc]. */
    fun strip(doc: Document) {
        for (el in doc.getAllElements().toList()) {
            if (el === doc) continue
            val name = el.tagName().substringAfterLast(':').lowercase()
            for (attribute in el.attributes().asList().toList()) {
                val key = attribute.key.lowercase()
                when {
                    key == "ping" -> {
                        el.removeAttr(attribute.key)
                    }

                    key == "srcset" -> {
                        if (srcsetIsRemote(attribute.value)) el.removeAttr(attribute.key)
                    }

                    key == "style" -> {
                        el.attr(attribute.key, scrubCss(attribute.value))
                    }

                    key in LOADING_ATTRIBUTES -> {
                        val isLink = name in LINK_ELEMENTS && (key == "href" || key == "xlink:href")
                        if (!isLink && isRemote(attribute.value)) el.removeAttr(attribute.key)
                    }
                }
            }
            if (name == "style") scrubStyleElement(el)
        }
    }

    private fun srcsetIsRemote(value: String): Boolean =
        value.split(',').any { candidate -> isRemote(candidate.trim().substringBefore(' ')) }

    private fun scrubStyleElement(el: Element) {
        val text = el.childNodes().joinToString("") { (it as? DataNode)?.wholeData ?: (it as? TextNode)?.wholeText.orEmpty() }
        val scrubbed = scrubCss(text)
        if (scrubbed == text) return
        el.empty()
        el.appendChild(
            if (el.ownerDocument()?.outputSettings()?.syntax() ==
                Document.OutputSettings.Syntax.xml
            ) {
                TextNode(scrubbed)
            } else {
                DataNode(scrubbed)
            },
        )
    }
}
