package app.moreader.feature.reader.web

import app.moreader.feature.reader.PageAction
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.ReaderSelection
import app.moreader.feature.reader.marks.SearchHit
import app.moreader.feature.reader.marks.SearchState
import app.moreader.feature.reader.picture.BookPictures
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.put

/** One entry of the table of contents (both engines produce these). */
data class TocEntry(
    val label: String,
    /** What the engine navigates to: Readium's link href, or a foliate-js href. */
    val href: String,
    val children: List<TocEntry> = emptyList(),
)

/** What the page tells the app, over the web message channel (`moreaderHost.postMessage`). */
sealed interface FoliateEvent {
    data object Ready : FoliateEvent

    data class Opened(
        val title: String,
        val toc: List<TocEntry>,
        val rtl: Boolean,
        val fixedLayout: Boolean,
        /** The book's language, when it says. */
        val language: String? = null,
    ) : FoliateEvent

    data class Relocated(
        /** The section id: its number as text for MOBI/FB2, the path inside the zip for EPUB. */
        val href: String,
        val sectionIndex: Int,
        val sectionCount: Int,
        val progression: Double?,
        val totalProgression: Double,
        val cfi: String?,
        val title: String?,
        /** The screen's share of its chapter, and the chapter's place in the book, when the layout says. */
        val screenSize: Double? = null,
        val sectionStart: Double? = null,
        val sectionEnd: Double? = null,
        val words: Int? = null,
        val scrolled: Boolean = false,
    ) : FoliateEvent

    data class Action(
        val action: PageAction,
    ) : FoliateEvent

    data class ExternalLink(
        val url: String,
    ) : FoliateEvent

    /** A link inside the book was tapped. The page has not moved. */
    data class Link(
        val href: String,
        /** The words of the footnote or endnote behind it; null when it leads somewhere else. */
        val note: String?,
        /** The page does not show the note: there is no place to go to. */
        val hidden: Boolean,
    ) : FoliateEvent

    data class Failed(
        val message: String,
        /** Which of our errors this is (null: the engine's own words, in [message]). */
        val code: String? = null,
        /** The HTTP status or the engine's reason that goes with [code]. */
        val detail: String = "",
    ) : FoliateEvent {
        companion object {
            const val UNREADABLE = "unreadable"
            const val UNAVAILABLE = "unavailable"
            const val CANNOT_OPEN = "cannot-open"
        }
    }

    /** Text was selected, or the selection changed. */
    data class Selected(
        val selection: ReaderSelection,
    ) : FoliateEvent

    data object SelectionCleared : FoliateEvent

    /** A picture was tapped: which one, by what it is. Its bytes are read from the book, never sent by the page. */
    data class Picture(
        val size: Int,
        val sha256: String,
        val alt: String?,
    ) : FoliateEvent

    /** A drawn highlight was tapped. */
    data class MarkTapped(
        val id: String,
    ) : FoliateEvent

    /** Some hits of search number [request]. */
    data class SearchResults(
        val request: Int,
        val hits: List<SearchHit>,
    ) : FoliateEvent

    data class SearchDone(
        val request: Int,
        val failed: Boolean,
    ) : FoliateEvent

    /** The sentences of the next block to read aloud (request [request]); an empty list is the end of the book. */
    data class Sentences(
        val request: Int,
        val sentences: List<Sentence>,
    ) : FoliateEvent {
        data class Sentence(
            /** The name the page knows it by, to mark it. */
            val id: String,
            val text: String,
        )
    }
}

/**
 * Reads the text the page posted. The page is ours, but this is the one place bytes from a web
 * view become app data, so it accepts only the known shapes and ignores the rest (null).
 */
object FoliateMessages {
    private val json = Json { ignoreUnknownKeys = true }

    fun parse(text: String?): FoliateEvent? {
        if (text == null || text.length > MAX_MESSAGE_CHARS) return null
        val obj =
            try {
                json.parseToJsonElement(text) as? JsonObject
            } catch (_: Exception) {
                null
            } ?: return null
        return when (obj.string("type")) {
            "ready" -> {
                FoliateEvent.Ready
            }

            "opened" -> {
                FoliateEvent.Opened(
                    title = obj.string("title").orEmpty(),
                    toc = toc(obj["toc"], depth = 0),
                    rtl = obj.bool("rtl"),
                    fixedLayout = obj.bool("fixedLayout"),
                    language = obj.string("language")?.takeIf { LANGUAGE.matches(it) },
                )
            }

            "relocate" -> {
                val fraction = obj.number("fraction") ?: return null
                FoliateEvent.Relocated(
                    href = obj.string("href") ?: return null,
                    sectionIndex = obj.number("sectionIndex")?.toInt() ?: 0,
                    sectionCount = obj.number("sectionCount")?.toInt() ?: 0,
                    progression = obj.number("progression")?.takeIf { it.isFinite() }?.coerceIn(0.0, 1.0),
                    totalProgression = fraction.coerceIn(0.0, 1.0),
                    cfi = obj.string("cfi")?.takeIf { it.isNotEmpty() },
                    title = obj.string("title"),
                    screenSize = obj.number("screenSize")?.takeIf { it.isFinite() },
                    sectionStart = obj.number("sectionStart")?.takeIf { it.isFinite() },
                    sectionEnd = obj.number("sectionEnd")?.takeIf { it.isFinite() },
                    words = obj.number("words")?.toInt(),
                    scrolled = obj.bool("scrolled"),
                )
            }

            "action" -> {
                when (obj.string("action")) {
                    "prev" -> FoliateEvent.Action(PageAction.Previous)
                    "next" -> FoliateEvent.Action(PageAction.Next)
                    "toggle-chrome" -> FoliateEvent.Action(PageAction.ToggleChrome)
                    else -> null
                }
            }

            "external" -> {
                obj.string("url")?.let { FoliateEvent.ExternalLink(it) }
            }

            "link" -> {
                link(obj)
            }

            "error" -> {
                FoliateEvent.Failed(
                    message = obj.string("message").orEmpty().take(300),
                    code = obj.string("code"),
                    detail = obj.string("detail").orEmpty().take(300),
                )
            }

            "selection" -> {
                selection(obj)
            }

            "selection-cleared" -> {
                if (obj.only("type")) FoliateEvent.SelectionCleared else null
            }

            "picture" -> {
                picture(obj)
            }

            "mark-tap" -> {
                val id = obj.string("id")?.takeIf { MARK_ID.matches(it) }
                if (id != null && obj.only("type", "id")) FoliateEvent.MarkTapped(id) else null
            }

            "search-results" -> {
                searchResults(obj)
            }

            "search-done" -> {
                val request = obj.request()
                val failed = obj.strictBool("failed")
                if (request != null && failed != null && obj.only("type", "request", "failed")) {
                    FoliateEvent.SearchDone(request, failed)
                } else {
                    null
                }
            }

            "tts-block" -> {
                sentences(obj)
            }

            else -> {
                null
            }
        }
    }

    // The messages of reader 2 (ADR 0020) are read strictly: exactly the fields named here, of the right type and
    // within their limits, or the whole message is ignored.

    private fun selection(obj: JsonObject): FoliateEvent? {
        val keys = arrayOf("type", "text", "before", "after", "cfi", "href", "progression", "fraction", "title", "lowerHalf")
        if (!obj.only(*keys)) return null
        val text = obj.string("text")?.takeIf { it.isNotBlank() && it.length <= MAX_SELECTION_CHARS } ?: return null
        val before = obj.string("before")?.takeIf { it.length <= MAX_CONTEXT_CHARS } ?: return null
        val after = obj.string("after")?.takeIf { it.length <= MAX_CONTEXT_CHARS } ?: return null
        val cfi = obj.string("cfi")?.takeIf { isCfi(it) } ?: return null
        val href = obj.string("href")?.takeIf { it.length <= MAX_HREF_CHARS } ?: return null
        val lowerHalf = obj.strictBool("lowerHalf") ?: return null
        val fraction = obj.unit("fraction") ?: return null
        val progression = obj.optionalUnit("progression") ?: return null
        val title = obj.optionalText("title") ?: return null
        val position =
            BookPosition(
                href = href,
                type = BookPosition.EPUB_TYPE,
                title = title.value?.take(MAX_LABEL_CHARS),
                progression = progression.value,
                totalProgression = fraction,
                cfi = cfi,
            ).toJson()
        val locator =
            JsonObject(
                position +
                    (
                        "text" to
                            buildJsonObject {
                                put("before", before)
                                put("highlight", text)
                                put("after", after)
                            }
                    ),
            )
        return FoliateEvent.Selected(ReaderSelection(text, locator, lowerHalf))
    }

    private fun picture(obj: JsonObject): FoliateEvent? {
        if (!obj.only("type", "size", "sha256", "alt")) return null
        val number = obj.number("size") ?: return null
        val size = number.toInt().takeIf { it.toDouble() == number && it in 1..BookPictures.MAX_BYTES } ?: return null
        val sha256 = obj.string("sha256")?.takeIf { SHA256.matches(it) } ?: return null
        val alt = obj.optionalText("alt") ?: return null
        return FoliateEvent.Picture(size, sha256, alt.value)
    }

    private fun link(obj: JsonObject): FoliateEvent? {
        if (!obj.only("type", "href", "note", "hidden")) return null
        val href = obj.string("href")?.takeIf { it.isNotEmpty() && it.length <= MAX_HREF_CHARS } ?: return null
        val hidden = obj.strictBool("hidden") ?: return null
        val note = obj["note"]
        val text = if (note == null || note is JsonNull) null else obj.string("note")?.takeIf { it.isNotBlank() } ?: return null
        return FoliateEvent.Link(href, text?.take(MAX_NOTE_CHARS), hidden)
    }

    private fun searchResults(obj: JsonObject): FoliateEvent? {
        val request = obj.request() ?: return null
        val list = obj["results"] as? JsonArray ?: return null
        if (!obj.only("type", "request", "results") || list.size > SearchState.MAX_HITS) return null
        val hits =
            list.map { item ->
                val hit = item as? JsonObject ?: return null
                if (!hit.only("cfi", "before", "match", "after", "chapter")) return null
                val cfi = hit.string("cfi")?.takeIf { isCfi(it) } ?: return null
                val before = hit.string("before")?.takeIf { it.length <= MAX_CONTEXT_CHARS } ?: return null
                val match = hit.string("match")?.takeIf { it.length <= MAX_CONTEXT_CHARS * 2 } ?: return null
                val after = hit.string("after")?.takeIf { it.length <= MAX_CONTEXT_CHARS } ?: return null
                val chapter = hit.optionalText("chapter") ?: return null
                SearchHit(before, match, after, chapter.value?.take(MAX_LABEL_CHARS), buildJsonObject { put("cfi", cfi) })
            }
        return FoliateEvent.SearchResults(request, hits)
    }

    private fun sentences(obj: JsonObject): FoliateEvent? {
        val request = obj.request() ?: return null
        val list = obj["sentences"] as? JsonArray ?: return null
        if (!obj.only("type", "request", "sentences") || list.size > MAX_SENTENCES) return null
        val sentences =
            list.map { item ->
                val sentence = item as? JsonObject ?: return null
                if (!sentence.only("id", "text")) return null
                val id = sentence.string("id")?.takeIf { SENTENCE_ID.matches(it) } ?: return null
                val text = sentence.string("text")?.takeIf { it.length <= MAX_SELECTION_CHARS } ?: return null
                FoliateEvent.Sentences.Sentence(id, text)
            }
        return FoliateEvent.Sentences(request, sentences)
    }

    private fun isCfi(value: String) = value.length <= MAX_CFI_CHARS && value.startsWith("epubcfi(") && value.endsWith(")")

    private fun JsonObject.only(vararg allowed: String): Boolean = keys.all { it in allowed }

    private fun JsonObject.request(): Int? {
        val n = number("request") ?: return null
        return n.toInt().takeIf { n >= 0 && n <= Int.MAX_VALUE && n == it.toDouble() }
    }

    private fun JsonObject.strictBool(key: String): Boolean? = (this[key] as? JsonPrimitive)?.takeIf { !it.isString }?.booleanOrNull

    /** A number from 0 to 1; null when it is missing, not a number or outside. */
    private fun JsonObject.unit(key: String): Double? = number(key)?.takeIf { it.isFinite() && it in 0.0..1.0 }

    private class Optional<T>(
        val value: T?,
    )

    /** `null` (or absent) or a number from 0 to 1; anything else makes the message invalid (null result). */
    private fun JsonObject.optionalUnit(key: String): Optional<Double>? =
        if (this[key] == null || this[key] is JsonNull) Optional(null) else unit(key)?.let { Optional(it) }

    private fun JsonObject.optionalText(key: String): Optional<String>? =
        if (this[key] == null || this[key] is JsonNull) {
            Optional(null)
        } else {
            string(key)?.takeIf { it.length <= MAX_LABEL_CHARS * 4 }?.let { Optional(it) }
        }

    private fun toc(
        value: JsonElement?,
        depth: Int,
    ): List<TocEntry> {
        if (value !is JsonArray || depth > MAX_TOC_DEPTH) return emptyList()
        return value.take(MAX_TOC_ENTRIES).mapNotNull { item ->
            val o = item as? JsonObject ?: return@mapNotNull null
            val href = o.string("href") ?: return@mapNotNull null
            TocEntry(o.string("label")?.trim()?.takeIf { it.isNotEmpty() } ?: "—", href, toc(o["subitems"], depth + 1))
        }
    }

    private fun JsonObject.string(key: String): String? = (this[key] as? JsonPrimitive)?.takeIf { it.isString }?.content

    private fun JsonObject.bool(key: String): Boolean = (this[key] as? JsonPrimitive)?.booleanOrNull == true

    private fun JsonObject.number(key: String): Double? {
        val p = this[key] as? JsonPrimitive ?: return null
        if (p.isString) return null
        return p.doubleOrNull ?: p.intOrNull?.toDouble()
    }

    private const val MAX_MESSAGE_CHARS = 1_000_000
    private const val MAX_TOC_DEPTH = 8
    private const val MAX_TOC_ENTRIES = 5_000

    /** Longer selections are refused: a highlight may hold 4 KiB, a little more is kept to be able to say so. */
    private const val MAX_SELECTION_CHARS = 8_000
    private const val MAX_CONTEXT_CHARS = 400
    private const val MAX_NOTE_CHARS = 100_000
    private const val MAX_CFI_CHARS = 4_096
    private const val MAX_HREF_CHARS = 1_024
    private const val MAX_LABEL_CHARS = 200
    private const val MAX_SENTENCES = 2_000
    private val SHA256 = Regex("[0-9a-f]{64}")
    private val MARK_ID = Regex("[A-Za-z0-9-]{8,64}")
    private val SENTENCE_ID = Regex("[0-9]{1,6}")
    private val LANGUAGE = Regex("[A-Za-z]{2,3}(-[A-Za-z0-9]{1,8}){0,3}")
}
