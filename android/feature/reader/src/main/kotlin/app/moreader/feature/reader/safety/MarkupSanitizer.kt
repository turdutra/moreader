package app.moreader.feature.reader.safety

import org.jsoup.Jsoup
import org.jsoup.nodes.Document
import org.jsoup.nodes.Element
import org.jsoup.nodes.XmlDeclaration
import org.jsoup.parser.Parser
import java.io.ByteArrayInputStream

/**
 * Book content is untrusted. This is the Kotlin twin of `web/src/lib/reader/sanitize.ts` (same
 * rules, same fail-closed behaviour); the WebView reader runs the JavaScript port of it
 * (`assets/reader/sanitize.js`), [SanitizerParityTest] pins that the three agree. It strips what
 * could run code, embed another document or submit data before a chapter is shown (ADR 0013).
 */
object MarkupSanitizer {
    /** Elements that run code, embed other documents or submit data: always removed. */
    val FORBIDDEN_ELEMENTS =
        listOf("script", "iframe", "frame", "frameset", "embed", "object", "applet", "base", "foreignobject", "form")

    /** `<link rel>` values that make the browser fetch or run another document. */
    val FORBIDDEN_LINK_RELS =
        listOf("import", "preload", "prefetch", "prerender", "modulepreload", "dns-prefetch", "preconnect")

    /** Attributes that hold a URL. */
    val URL_ATTRIBUTES = listOf("href", "src", "xlink:href", "action", "formaction", "data", "poster")

    /** Attributes that are never kept: they submit data elsewhere or hold a whole document. */
    val FORBIDDEN_ATTRIBUTES = listOf("formaction", "srcdoc")

    /** What a chapter that cannot be cleaned is replaced with. */
    const val PLACEHOLDER_NOTE = "This section could not be displayed safely." // i18n-ignore: callers with resources pass theirs

    enum class Kind {
        /** `text/html`: parsed and written as HTML. */
        Html,

        /** XHTML, SVG, other XML: parsed and written as XML. */
        Xml,
    }

    /** The markup kind of a media type, or null for anything that is not markup (images, CSS...). */
    fun kindOfMediaType(mediaType: String?): Kind? {
        val bare = mediaType?.substringBefore(';')?.trim()?.lowercase() ?: return null
        return when {
            bare == "text/html" -> Kind.Html

            bare == "application/xml" || bare == "text/xml" -> Kind.Xml

            // XHTML, SVG, and whatever else: a web view takes every type that ends like this for a page of XML.
            bare.endsWith("+xml") -> Kind.Xml

            else -> null
        }
    }

    /** The markup kind of a path, for resources whose media type the manifest does not give. */
    fun kindOfPath(path: String): Kind? =
        when (
            path
                .substringBefore('#')
                .substringBefore('?')
                .substringAfterLast('.', "")
                .lowercase()
        ) {
            "html", "htm" -> Kind.Html
            "xhtml", "xht", "xml", "svg" -> Kind.Xml
            else -> null
        }

    fun isEventHandlerAttribute(name: String): Boolean = name.trim().startsWith("on", ignoreCase = true)

    /** A URL that would run script when followed, ignoring case and whitespace tricks. */
    fun isScriptUrl(value: String?): Boolean {
        if (value.isNullOrEmpty()) return false
        // Browsers drop tabs/newlines and leading control characters inside the scheme.
        val compact = value.filter { it.code > 0x20 }.lowercase()
        return compact.startsWith("javascript:") || compact.startsWith("vbscript:")
    }

    /**
     * Must this element go, with everything inside it? The always-forbidden ones, and those that are
     * harmless or dangerous depending on an attribute (meta refresh, link rel, SVG use and animate).
     */
    fun isForbiddenElement(el: Element): Boolean {
        val name = localName(el)
        if (name in FORBIDDEN_ELEMENTS) return true
        return when (name) {
            "meta" -> {
                el.attr("http-equiv").trim().equals("refresh", ignoreCase = true)
            }

            "link" -> {
                el
                    .attr("rel")
                    .lowercase()
                    .split(Regex("\\s+"))
                    .any { it in FORBIDDEN_LINK_RELS }
            }

            "use" -> {
                el.attributes().any { withoutPrefix(it.key) == "href" && !it.value.trim().startsWith("#") }
            }

            "animate", "set", "animatetransform", "animatemotion" -> {
                val bare = withoutPrefix(el.attr("attributeName").trim())
                bare == "href" || bare.startsWith("on")
            }

            else -> {
                false
            }
        }
    }

    /** The prefix of XLink is the book's to choose: the rules go by what stands behind it. */
    private fun withoutPrefix(name: String): String = name.substringAfterLast(':').lowercase()

    private fun localName(el: Element): String = el.tagName().substringAfterLast(':').lowercase()

    /** Drops the attributes of [el] that run script or submit data. */
    fun stripActiveAttributes(el: Element) {
        for (attribute in el.attributes().asList().toList()) {
            val name = attribute.key.lowercase()
            if (isEventHandlerAttribute(name) || name in FORBIDDEN_ATTRIBUTES) {
                el.removeAttr(attribute.key)
            } else if (withoutPrefix(name) in URL_ATTRIBUTES && isScriptUrl(attribute.value)) {
                el.removeAttr(attribute.key)
            }
        }
    }

    /** Removes everything from a parsed chapter that could run code or load another document. */
    fun stripActiveContent(doc: Document) {
        // A static list: removing an element also detaches its children, which is harmless.
        for (el in doc.getAllElements().toList()) {
            if (el === doc) continue
            if (isForbiddenElement(el)) el.remove() else stripActiveAttributes(el)
        }
    }

    /**
     * Parses, cleans and writes a chapter. Fails closed: markup that cannot be parsed is replaced by
     * [placeholder], never passed on as it is. With [csp], a `<meta http-equiv="Content-Security-Policy">`
     * becomes the first child of `<head>` of an (X)HTML page, as a second layer if a script ever got past the
     * cleaning. With [blockRemote], references to other hosts are removed too ([RemoteReferences]).
     */
    fun sanitize(
        source: String,
        kind: Kind,
        csp: String? = null,
        blockRemote: Boolean = false,
        note: String = PLACEHOLDER_NOTE,
    ): String =
        try {
            clean(Jsoup.parse(source, "", parserFor(kind)), kind, csp, blockRemote, note)
        } catch (_: RuntimeException) {
            placeholder(kind, note)
        }

    /**
     * Like [sanitize] for the bytes of a file: the encoding is detected (byte order mark, XML
     * declaration, `<meta charset>`), and the result is always UTF-8 with its declaration rewritten.
     */
    fun sanitizeBytes(
        bytes: ByteArray,
        kind: Kind,
        csp: String? = null,
        blockRemote: Boolean = false,
        note: String = PLACEHOLDER_NOTE,
    ): ByteArray =
        try {
            val doc = Jsoup.parse(ByteArrayInputStream(bytes), null, "", parserFor(kind))
            clean(doc, kind, csp, blockRemote, note).toByteArray(Charsets.UTF_8)
        } catch (_: RuntimeException) {
            placeholder(kind, note).toByteArray(Charsets.UTF_8)
        } catch (_: java.io.IOException) {
            placeholder(kind, note).toByteArray(Charsets.UTF_8)
        }

    private fun parserFor(kind: Kind): Parser = if (kind == Kind.Xml) Parser.xmlParser() else Parser.htmlParser()

    private fun clean(
        doc: Document,
        kind: Kind,
        csp: String?,
        blockRemote: Boolean,
        note: String,
    ): String {
        val root = doc.children().firstOrNull() ?: return placeholder(kind, note)
        stripActiveContent(doc)
        val output = doc.outputSettings().prettyPrint(false).charset(Charsets.UTF_8)
        // The syntax first: the style elements are rewritten as text or as data according to it.
        output.syntax(if (kind == Kind.Xml) Document.OutputSettings.Syntax.xml else Document.OutputSettings.Syntax.html)
        if (blockRemote) RemoteReferences.strip(doc)
        if (csp != null) insertCsp(root, csp)
        if (kind == Kind.Xml) {
            // The bytes are written as UTF-8 whatever the file said it was.
            doc.childNodes().filterIsInstance<XmlDeclaration>().forEach { it.attr("encoding", "UTF-8") }
        } else {
            doc.select("meta[charset]").forEach { it.attr("charset", "UTF-8") }
            doc.select("meta[http-equiv=content-type]").forEach { it.attr("content", "text/html; charset=UTF-8") }
        }
        return doc.outerHtml()
    }

    private fun insertCsp(
        root: Element,
        csp: String,
    ) {
        // Only (X)HTML pages get the policy: an SVG document has no head, and other XML (the NCX, a package
        // document) must not grow one.
        if (localName(root) != "html") return
        var head = root.children().firstOrNull { localName(it) == "head" }
        if (head == null) {
            val prefix = root.tagName().substringBeforeLast(':', "")
            val headName = if (prefix.isEmpty()) "head" else "$prefix:head"
            head = root.prependElement(headName)
        }
        val prefix = head.tagName().substringBeforeLast(':', "")
        val metaName = if (prefix.isEmpty()) "meta" else "$prefix:meta"
        head.prependElement(metaName).attr("http-equiv", "Content-Security-Policy").attr("content", csp)
    }

    /** What replaces a page that cannot be cleaned; [note] is the sentence shown, in the app's language. */
    fun placeholder(
        kind: Kind,
        note: String = PLACEHOLDER_NOTE,
    ): String {
        val text = note.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
        return when (kind) {
            Kind.Html -> {
                "<!DOCTYPE html><html><head><title>Unsafe section</title></head><body><p>$text</p></body></html>"
            }

            Kind.Xml -> {
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\">" +
                    "<head><title>Unsafe section</title></head><body><p>$text</p></body></html>"
            }
        }
    }
}
