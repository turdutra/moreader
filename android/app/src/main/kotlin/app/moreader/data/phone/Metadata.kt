package app.moreader.data.phone

import android.util.Base64
import android.util.Xml
import org.xmlpull.v1.XmlPullParser
import org.xmlpull.v1.XmlPullParserException
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FilterInputStream
import java.io.IOException
import java.io.InputStream
import java.io.RandomAccessFile
import java.net.URLDecoder
import java.nio.ByteBuffer
import java.nio.MappedByteBuffer
import java.nio.channels.FileChannel
import java.util.zip.ZipFile

/** What a file says about itself; anything may be missing (then the file name is the title). */
data class BookMetadata(
    val title: String? = null,
    val author: String? = null,
    val cover: ByteArray? = null,
)

/** Covers and XML parts larger than this are not read: the files come from anywhere. */
private const val MAX_PART_BYTES = 12 * 1024 * 1024

/** How much of an FB2 is read (its title page is at the start; the cover, a `binary`, at the end). */
private const val MAX_FB2_BYTES = 32L * 1024 * 1024

/** More entries than any EPUB or zipped FB2 has. */
private const val MAX_EPUB_ENTRIES = 20_000
private const val MAX_FB2_ENTRIES = 100

/** The first [left] bytes of a stream; [cut] says there were more. */
private class Limited(
    stream: InputStream,
    private var left: Long,
) : FilterInputStream(stream) {
    var cut = false
        private set

    override fun read(): Int {
        if (left <= 0) return end()
        return super.read().also { if (it >= 0) left-- }
    }

    override fun read(
        b: ByteArray,
        off: Int,
        len: Int,
    ): Int {
        if (left <= 0) return end()
        return super.read(b, off, minOf(len.toLong(), left).toInt()).also { if (it > 0) left -= it }
    }

    private fun end(): Int {
        cut = true
        return -1
    }
}

/** The whole stream, or null when it is longer than [limit]. */
internal fun InputStream.readAtMost(limit: Int = MAX_PART_BYTES): ByteArray? {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(64 * 1024)
    while (true) {
        val n = read(buffer)
        if (n < 0) return out.toByteArray()
        if (out.size() + n > limit) return null
        out.write(buffer, 0, n)
    }
}

private fun String?.cleaned(): String? = this
    ?.replace(Regex("\\s+"), " ")
    ?.trim()
    ?.takeIf { it.isNotEmpty() }
    ?.take(500)

private fun parserOf(stream: InputStream): XmlPullParser =
    Xml.newPullParser().apply {
        setFeature(XmlPullParser.FEATURE_PROCESS_NAMESPACES, true)
        // No encoding given: the parser takes the one the document declares (FB2 is often windows-1251).
        setInput(stream, null)
    }

private fun XmlPullParser.attribute(name: String): String? =
    (0 until attributeCount).firstOrNull { getAttributeName(it) == name }?.let { getAttributeValue(it) }

/** The OPF's title, creators and cover image. */
object EpubMetadata {
    fun read(file: File): BookMetadata =
        ZipFile(file).use { zip ->
            if (zip.size() > MAX_EPUB_ENTRIES) throw IOException("The book has too many files.")

            fun bytes(path: String): ByteArray? = zip.getEntry(path)?.let { e -> zip.getInputStream(e).use { it.readAtMost() } }
            val container = bytes("META-INF/container.xml") ?: return BookMetadata()
            var opfPath: String? = null
            parserOf(container.inputStream()).forEachStartTag {
                if (name == "rootfile" &&
                    opfPath == null
                ) {
                    opfPath = attribute("full-path")
                }
            }
            val path = opfPath ?: return BookMetadata()
            val opf = bytes(path) ?: return BookMetadata()
            var title: String? = null
            val authors = mutableListOf<String>()
            var coverId: String? = null
            var coverHref: String? = null
            val hrefById = mutableMapOf<String, String>()
            parserOf(opf.inputStream()).forEachStartTag {
                when (name) {
                    "title" -> {
                        if (title == null) title = nextText().cleaned()
                    }

                    "creator" -> {
                        nextText().cleaned()?.let(authors::add)
                    }

                    "meta" -> {
                        if (attribute("name") == "cover") coverId = attribute("content")
                    }

                    "item" -> {
                        val href = attribute("href") ?: return@forEachStartTag
                        attribute("id")?.let { hrefById[it] = href }
                        if (attribute("properties")?.split(' ')?.contains("cover-image") == true) coverHref = href
                    }
                }
            }
            val href = coverHref ?: coverId?.let(hrefById::get)
            val cover = href?.let { bytes(resolve(path, it)) }?.takeIf(::looksLikeImage)
            BookMetadata(title, authors.joinToString(", ").cleaned(), cover)
        }

    /** [href] of the manifest, relative to the OPF, as a zip entry name. */
    private fun resolve(
        opf: String,
        href: String,
    ): String {
        val decoded = URLDecoder.decode(href.substringBefore('#').replace("+", "%2B"), "UTF-8")
        val parts = opf.split('/').dropLast(1).toMutableList()
        for (part in decoded.split('/')) {
            when (part) {
                "", "." -> Unit
                ".." -> parts.removeLastOrNull()
                else -> parts.add(part)
            }
        }
        return parts.joinToString("/")
    }
}

private inline fun XmlPullParser.forEachStartTag(block: XmlPullParser.() -> Unit) {
    while (true) {
        val event = next()
        if (event == XmlPullParser.END_DOCUMENT) return
        if (event == XmlPullParser.START_TAG) block()
    }
}

/** PNG, JPEG, GIF or WebP by their first bytes. */
internal fun looksLikeImage(bytes: ByteArray): Boolean {
    if (bytes.size < 12) return false
    val head = String(bytes, 0, 12, Charsets.ISO_8859_1)
    return head.startsWith("\u0089PNG") ||
        (bytes[0] == 0xFF.toByte() && bytes[1] == 0xD8.toByte()) ||
        head.startsWith("GIF8") ||
        (head.startsWith("RIFF") && head.substring(8) == "WEBP")
}

/** FictionBook's title page: title, first author, cover (a `binary` element of the same file). */
object Fb2Metadata {
    fun read(
        file: File,
        zipped: Boolean,
    ): BookMetadata {
        if (!zipped) return file.inputStream().buffered().use(::parseStart)
        return ZipFile(file).use { zip ->
            if (zip.size() > MAX_FB2_ENTRIES) throw IOException("The archive has too many files.")
            val entries = zip
                .entries()
                .asSequence()
                .filterNot { it.isDirectory }
                .toList()
            val entry = entries.firstOrNull { it.name.endsWith(".fb2", ignoreCase = true) } ?: entries.firstOrNull()
            entry?.let { e -> zip.getInputStream(e).use { parseStart(it.buffered()) } } ?: BookMetadata()
        }
    }

    private class Found {
        var title: String? = null
        var author: String? = null
        var cover: ByteArray? = null
    }

    /** What the first [MAX_FB2_BYTES] say: a longer book keeps its title and author and has no cover. */
    private fun parseStart(stream: InputStream): BookMetadata {
        val start = Limited(stream, MAX_FB2_BYTES)
        val found = Found()
        try {
            parse(start, found)
        } catch (e: IOException) {
            if (!start.cut) throw e
        } catch (e: XmlPullParserException) {
            if (!start.cut) throw e
        }
        return BookMetadata(found.title, found.author, found.cover)
    }

    private fun parse(
        stream: InputStream,
        found: Found,
    ) {
        val parser = parserOf(stream)
        val name = mutableListOf<String>()
        var coverId: String? = null
        var inTitleInfo = false
        var inAuthor = false
        var inCoverPage = false
        while (true) {
            when (parser.next()) {
                XmlPullParser.END_DOCUMENT -> {
                    return
                }

                XmlPullParser.START_TAG -> {
                    when (parser.name) {
                        "title-info" -> {
                            inTitleInfo = true
                        }

                        "author" -> {
                            inAuthor = inTitleInfo
                        }

                        "coverpage" -> {
                            inCoverPage = inTitleInfo
                        }

                        "book-title" -> {
                            if (inTitleInfo) found.title = parser.nextText().cleaned()
                        }

                        "first-name", "middle-name", "last-name", "nickname" -> {
                            if (inAuthor && found.author == null) parser.nextText().cleaned()?.let(name::add)
                        }

                        "image" -> {
                            if (inCoverPage) coverId = parser.attribute("href")?.removePrefix("#")
                        }

                        "binary" -> {
                            if (coverId != null && parser.attribute("id") == coverId) {
                                found.cover =
                                    parser
                                        .nextText()
                                        .takeIf { it.length < MAX_PART_BYTES }
                                        ?.let { runCatching { Base64.decode(it, Base64.DEFAULT) }.getOrNull() }
                                        ?.takeIf(::looksLikeImage)
                                return
                            }
                        }
                    }
                }

                XmlPullParser.END_TAG -> {
                    when (parser.name) {
                        "title-info" -> {
                            inTitleInfo = false
                            if (coverId == null) return
                        }

                        "author" -> {
                            if (inAuthor && found.author == null) found.author = name.joinToString(" ").cleaned()
                            inAuthor = false
                        }

                        "coverpage" -> {
                            inCoverPage = false
                        }
                    }
                }
            }
        }
    }
}

/** MOBI and AZW3: the EXTH records (100 author, 503 title, 201 cover) of record 0. */
object MobiMetadata {
    /** The text is encrypted: nothing can open it. */
    class Protected : IOException("The book is protected (DRM).")

    fun read(file: File): BookMetadata =
        RandomAccessFile(file, "r").use { input ->
            val size = input.length()
            if (size < 86) return BookMetadata()
            val head = ByteArray(78).also(input::readFully)
            val count = ByteBuffer.wrap(head, 76, 2).short.toInt() and 0xffff
            if (count == 0 || 78L + 8L * count > size) return BookMetadata()
            val table = ByteArray(8 * count).also(input::readFully)
            val offsets = LongArray(count) { ByteBuffer.wrap(table, 8 * it, 4).int.toLong() and 0xffffffffL }

            fun record(index: Int): ByteArray? {
                if (index < 0 || index >= count) return null
                val start = offsets[index]
                val end = if (index + 1 < count) offsets[index + 1] else size
                if (start < 0 || end < start || end > size || end - start > MAX_PART_BYTES) return null
                input.seek(start)
                return ByteArray((end - start).toInt()).also(input::readFully)
            }
            val zero = record(0) ?: return BookMetadata()
            val data = ByteBuffer.wrap(zero)

            fun int(at: Int): Long = if (at + 4 <= zero.size) data.getInt(at).toLong() and 0xffffffffL else 0

            fun text(
                at: Long,
                length: Long,
                utf8: Boolean,
            ): String? {
                if (at < 0 || length <= 0 || length > 4096 || at + length > zero.size) return null
                return String(zero, at.toInt(), length.toInt(), if (utf8) Charsets.UTF_8 else charset("windows-1252")).cleaned()
            }
            if (zero.size > 14 && data.getShort(12).toInt() != 0) throw Protected()
            if (zero.size < 132 || String(zero, 16, 4, Charsets.ISO_8859_1) != "MOBI") {
                return BookMetadata(title = String(head, 0, 32, Charsets.ISO_8859_1).substringBefore('\u0000').cleaned())
            }
            val utf8 = int(28) == 65001L
            val headerLength = int(20).toInt()
            var title = text(int(84), int(88), utf8)
            val authors = mutableListOf<String>()
            var coverOffset: Long? = null
            val exth = 16 + headerLength
            if (int(128) and 0x40 != 0L && exth > 16 && exth + 12 <= zero.size && String(zero, exth, 4, Charsets.ISO_8859_1) == "EXTH") {
                var at = exth + 12
                var left = int(exth + 8).coerceAtMost(1000)
                while (left-- > 0 && at + 8 <= zero.size) {
                    val type = int(at)
                    val length = int(at + 4)
                    if (length < 8 || at + length > zero.size) break
                    when (type) {
                        100L -> text(at + 8L, length - 8, utf8)?.let(authors::add)
                        503L -> text(at + 8L, length - 8, utf8)?.let { title = it }
                        201L -> if (length == 12L) coverOffset = int(at + 8)
                    }
                    at += length.toInt()
                }
            }
            val firstImage = int(108)
            val cover =
                coverOffset
                    ?.takeIf { firstImage != 0xffffffffL && it != 0xffffffffL && firstImage + it < count }
                    ?.let { record((firstImage + it).toInt()) }
                    ?.takeIf(::looksLikeImage)
            BookMetadata(title, authors.joinToString(", ").cleaned(), cover)
        }
}

/**
 * The title and author of a PDF: its Info dictionary, else its XMP. A PDF that keeps the Info dictionary in a compressed
 * object stream and has no XMP gives nothing, and the file name is the title. The cover is the first page, rendered by
 * the caller.
 */
object PdfMetadata {
    private const val MAX_DICTIONARY = 64 * 1024

    fun read(file: File): BookMetadata =
        RandomAccessFile(file, "r").use { input ->
            val size = input.length()
            if (size == 0L || size > Int.MAX_VALUE) return BookMetadata()
            val bytes = input.channel.map(FileChannel.MapMode.READ_ONLY, 0, size)
            val info = infoDictionary(bytes)
            val title = info?.let { value(it, "Title") } ?: xmp(bytes, "dc:title")
            val author = info?.let { value(it, "Author") } ?: xmp(bytes, "dc:creator")
            BookMetadata(title.cleaned(), author.cleaned())
        }

    /** The text of the dictionary that the last `/Info N G R` points at, one Latin-1 char per byte. */
    private fun infoDictionary(bytes: MappedByteBuffer): String? {
        val at = lastIndexOf(bytes, "/Info", bytes.limit()) ?: return null
        val reference = Regex("^/Info\\s+(\\d+)\\s+(\\d+)\\s+R").find(latin1(bytes, at, 64)) ?: return null
        val (number, generation) = reference.destructured
        val marker = "$number $generation obj"
        var from = bytes.limit()
        while (true) {
            val found = lastIndexOf(bytes, marker, from) ?: return null
            // "14 0 obj" also ends "114 0 obj".
            if (found == 0 || !bytes
                    .get(found - 1)
                    .toInt()
                    .toChar()
                    .isDigit()
            ) {
                return latin1(bytes, found, MAX_DICTIONARY).substringBefore("endobj")
            }
            from = found
        }
    }

    private fun latin1(
        bytes: MappedByteBuffer,
        from: Int,
        length: Int,
    ): String {
        val count = minOf(length, bytes.limit() - from)
        return String(ByteArray(count) { bytes.get(from + it) }, Charsets.ISO_8859_1)
    }

    private fun matches(
        bytes: MappedByteBuffer,
        at: Int,
        word: ByteArray,
    ) = word.indices.all { bytes.get(at + it) == word[it] }

    private fun lastIndexOf(
        bytes: MappedByteBuffer,
        word: String,
        before: Int,
    ): Int? {
        val needle = word.toByteArray(Charsets.ISO_8859_1)
        for (at in minOf(before - 1, bytes.limit() - needle.size) downTo 0) {
            if (matches(bytes, at, needle)) return at
        }
        return null
    }

    private fun indexOf(
        bytes: MappedByteBuffer,
        word: String,
    ): Int? {
        val needle = word.toByteArray(Charsets.ISO_8859_1)
        for (at in 0..bytes.limit() - needle.size) {
            if (matches(bytes, at, needle)) return at
        }
        return null
    }

    private fun value(
        dictionary: String,
        key: String,
    ): String? {
        var at = Regex("/$key(?![A-Za-z])\\s*")
            .find(dictionary)
            ?.range
            ?.last
            ?.plus(1) ?: return null
        val raw = StringBuilder()
        when (dictionary.getOrNull(at)) {
            '<' -> {
                val hex = dictionary.substring(at + 1).substringBefore('>').filterNot(Char::isWhitespace)
                for (pair in hex.chunked(2)) raw.append((pair.padEnd(2, '0').toIntOrNull(16) ?: return null).toChar())
            }

            '(' -> {
                var depth = 0
                while (at < dictionary.length) {
                    when (val c = dictionary[at]) {
                        '\\' -> {
                            at = escape(dictionary, at + 1, raw)
                        }

                        '(' -> {
                            if (depth++ > 0) raw.append(c)
                        }

                        ')' -> {
                            if (--depth == 0) break
                            raw.append(c)
                        }

                        else -> {
                            raw.append(c)
                        }
                    }
                    at++
                }
            }

            else -> {
                return null
            }
        }
        return decode(raw.toString())
    }

    /** Appends what the escape at [at] stands for and returns the index of its last char. */
    private fun escape(
        text: String,
        at: Int,
        out: StringBuilder,
    ): Int {
        val c = text.getOrNull(at) ?: return at
        if (c in '0'..'7') {
            var end = at
            while (end + 1 < text.length && end - at < 2 && text[end + 1] in '0'..'7') end++
            out.append((text.substring(at, end + 1).toInt(8) and 0xff).toChar())
            return end
        }
        when (c) {
            'n' -> out.append('\n')
            'r' -> out.append('\r')
            't' -> out.append('\t')
            '\n', '\r' -> Unit
            else -> out.append(c)
        }
        return at
    }

    /** UTF-16BE or UTF-8 by their byte order mark, else PDFDocEncoding (close to Latin-1). */
    private fun decode(raw: String): String {
        val bytes = raw.toByteArray(Charsets.ISO_8859_1)
        return when {
            raw.startsWith("þÿ") -> String(bytes, 2, bytes.size - 2, Charsets.UTF_16BE)
            raw.startsWith("ï»¿") -> String(bytes, 3, bytes.size - 3, Charsets.UTF_8)
            else -> raw
        }
    }

    private fun xmp(
        bytes: MappedByteBuffer,
        tag: String,
    ): String? {
        val at = indexOf(bytes, "<$tag") ?: return null
        val count = minOf(4096, bytes.limit() - at)
        val block = String(ByteArray(count) { bytes.get(at + it) }, Charsets.UTF_8).substringBefore("</$tag>", "")
        return Regex("<rdf:li[^>]*>([^<]*)</rdf:li>")
            .find(block)
            ?.groupValues
            ?.get(1)
            ?.replace("&lt;", "<")
            ?.replace("&gt;", ">")
            ?.replace("&quot;", "\"")
            ?.replace("&apos;", "'")
            ?.replace("&amp;", "&")
    }
}
