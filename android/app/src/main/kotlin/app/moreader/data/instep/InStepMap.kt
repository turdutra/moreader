package app.moreader.data.instep

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/** The words of a place, from a moment on. */
data class InStepTitle(
    val seconds: Double,
    val title: String,
)

/** A place in the text: a file of the EPUB and how far into it. */
data class InStepPlace(
    val href: String,
    val progression: Double,
)

/** A moment of the audio and the place read then. */
data class InStepAnchor(
    val seconds: Double,
    val chapter: Int,
    val progression: Double,
)

/**
 * An ebook and its audiobook in step (ADR 0040): the conversions between a moment of the audio and a place in the text.
 * The same rules as the server's `domain::in_step` and the web's `inStep/map.ts`, held to the same table
 * (`fixtures/in-step.json`).
 */
class InStepMap(
    val anchors: List<InStepAnchor>,
    /** The `href` of every file of the EPUB's spine. */
    val chapters: List<String>,
    val titles: List<InStepTitle>,
) {
    /** The moment a place of the text is read at; null outside what is paired. */
    fun secondsOf(
        href: String,
        progression: Double,
    ): Double? {
        val chapter = chapterOf(href) ?: return null
        if (anchors.isEmpty()) return null
        val at = progression.coerceIn(0.0, 1.0)
        val last = anchors.last()

        fun behind(a: InStepAnchor) = a.chapter < chapter || (a.chapter == chapter && a.progression <= at)
        if (!behind(anchors.first()) || chapter > last.chapter || (chapter == last.chapter && at > last.progression)) {
            return null
        }
        val i = anchors.indexOfLast(::behind)
        val a = anchors[i]
        val b = anchors.getOrNull(i + 1)
        return if (b != null && a.chapter == chapter && b.chapter == chapter && b.progression > a.progression) {
            a.seconds + (b.seconds - a.seconds) * (at - a.progression) / (b.progression - a.progression)
        } else {
            a.seconds
        }
    }

    /** The last anchor at or before [seconds], which is not before the first: there is one for each sentence of a book. */
    private fun before(seconds: Double): Int = -anchors.binarySearch { if (it.seconds <= seconds) -1 else 1 } - 2

    /** The index in [chapters] of the file that is read at a moment of the audio, as [placeAt] says it. */
    fun chapterAt(seconds: Double): Int? {
        if (anchors.isEmpty() || seconds < anchors.first().seconds || seconds > anchors.last().seconds) return null
        val i = before(seconds)
        val next = anchors.getOrNull(i + 1)
        val chapter = if (next != null && seconds > anchors[i].seconds) next.chapter else anchors[i].chapter
        return chapter.takeIf { it in chapters.indices }
    }

    /** The place that is read at a moment of the audio; null outside what is paired. */
    fun placeAt(seconds: Double): InStepPlace? {
        if (anchors.isEmpty() || seconds < anchors.first().seconds || seconds > anchors.last().seconds) return null
        val i = before(seconds)
        val a = anchors[i]
        val b = anchors.getOrNull(i + 1)
        var chapter = a.chapter
        var progression = a.progression
        if (b != null && b.chapter == a.chapter) {
            val span = b.seconds - a.seconds
            if (span > 0) progression += (b.progression - a.progression) * (seconds - a.seconds) / span
        } else if (b != null && seconds > a.seconds) {
            // Between two files, and no moment of either: what is read next.
            chapter = b.chapter
            progression = b.progression
        }
        return chapters.getOrNull(chapter)?.let { InStepPlace(it, progression) }
    }

    /**
     * Is the place at [there] seconds worth offering to somebody who is at [here] seconds: more than a page away, and
     * more than 2% of the book or a chapter's length. A [here] outside the map counts as its start or its end; a
     * [there] outside it is never offered.
     */
    fun worthOffering(
        here: Double,
        there: Double,
    ): Boolean {
        if (anchors.isEmpty()) return false
        val first = anchors.first().seconds
        val last = anchors.last().seconds
        if (there < first || there > last) return false
        val at = here.coerceIn(first, last)
        val next = titles.indexOfFirst { it.seconds > at }.let { if (it < 0) titles.size else it }
        val chapter =
            if (next == 0) Double.MAX_VALUE else (titles.getOrNull(next)?.seconds ?: last) - titles[next - 1].seconds
        return abs(there - at) > max(min(SHARE * (last - first), chapter), PAGE_S)
    }

    /** As [secondsOf], with a place before the paired range at its start and one after it at its end. */
    fun secondsNear(
        href: String,
        progression: Double,
    ): Double =
        secondsOf(href, progression)
            ?: chapterOf(href)?.takeIf { it >= anchors.last().chapter }?.let { anchors.last().seconds }
            ?: anchors.first().seconds

    /** The words of the place read at [seconds]. */
    fun titleAt(seconds: Double): String = titles.lastOrNull { it.seconds <= seconds }?.title.orEmpty()

    /** The index in [chapters] of the file [href] names. */
    fun chapterOf(href: String): Int? {
        val wanted = plain(href)
        if (wanted.isEmpty()) return null
        val exact = chapters.indexOfFirst { plain(it) == wanted }
        if (exact >= 0) return exact
        // A client that names it from the package's folder.
        return chapters.indices.filter { plain(chapters[it]).endsWith("/$wanted") }.singleOrNull()
    }

    private companion object {
        /** The least a place has to be away to be worth offering: about a page. */
        const val PAGE_S = 120.0

        /** Else: this share of the book, or a chapter, whichever is less. */
        const val SHARE = 0.02

        /** `href` as it is compared: no fragment, no leading slash, no percent-encoding. */
        fun plain(href: String): String {
            val path = href.substringBefore('#').substringBefore('?').trimStart('/')
            if ('%' !in path) return path
            val bytes = path.encodeToByteArray()
            val out = java.io.ByteArrayOutputStream(bytes.size)
            var i = 0
            while (i < bytes.size) {
                val high = bytes.getOrNull(i + 1)?.let { Character.digit(it.toInt().toChar(), 16) } ?: -1
                val low = bytes.getOrNull(i + 2)?.let { Character.digit(it.toInt().toChar(), 16) } ?: -1
                if (bytes[i] == '%'.code.toByte() && high >= 0 && low >= 0) {
                    out.write(high * 16 + low)
                    i += 3
                } else {
                    out.write(bytes[i].toInt())
                    i++
                }
            }
            return out.toByteArray().decodeToString()
        }
    }
}
