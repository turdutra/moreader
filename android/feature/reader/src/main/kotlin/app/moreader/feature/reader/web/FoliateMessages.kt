package app.moreader.feature.reader.web

import app.moreader.feature.reader.PageAction
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull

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
    ) : FoliateEvent

    data class Action(
        val action: PageAction,
    ) : FoliateEvent

    data class ExternalLink(
        val url: String,
    ) : FoliateEvent

    data class Failed(
        val message: String,
    ) : FoliateEvent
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

            "error" -> {
                FoliateEvent.Failed(obj.string("message").orEmpty().take(300))
            }

            else -> {
                null
            }
        }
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
}
