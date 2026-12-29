package app.moreader.data.library

import app.moreader.data.api.ApiJson
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import java.util.Locale

/*
 * What the Library is filtered by (ADR 0023, amendment of 2026-12-22). Within a group any choice matches, between groups
 * all must. The server is asked with its filter language, and [LibraryFilter.matches] says the same about what is on
 * the phone, so that a book shows or not whether or not the server answers. No Android, no IO.
 */

/** How the server compares tags: ASCII case ignored, nothing else. */
fun asciiLower(text: String): String = String(CharArray(text.length) { text[it].let { c -> if (c in 'A'..'Z') c + 32 else c } })

/** The reading status of a book as the filter offers it. */
@Serializable
enum class FilterStatus(
    val wire: String,
    /** The `read_status` values of the server's filter language that it stands for. */
    val serverValues: List<String>,
) {
    @SerialName("not_started")
    NotStarted("not_started", listOf("unread", "want")),

    @SerialName("reading")
    Reading("reading", listOf("reading")),

    @SerialName("finished")
    Finished("finished", listOf("finished")),

    @SerialName("abandoned")
    Abandoned("abandoned", listOf("abandoned")),
    ;

    companion object {
        /** The status of a book whose latest read is [status]; null: no read. */
        fun of(status: ReadStatus?): FilterStatus =
            when (status) {
                ReadStatus.Reading -> Reading
                ReadStatus.Finished -> Finished
                ReadStatus.Abandoned -> Abandoned
                else -> NotStarted
            }
    }
}

/** What the filter needs to know of one book. */
data class FilterFacts(
    val kinds: Collection<ItemKind>,
    val genres: Collection<String> = emptyList(),
    val status: FilterStatus = FilterStatus.NotStarted,
    val libraries: Collection<Long> = emptyList(),
    val language: String? = null,
    val needsReview: Boolean = false,
    val hidden: Boolean = false,
    val onPhone: Boolean = false,
    /** The shelves the book is on (ADR 0036), at least of those the filter asks about. */
    val shelves: Collection<Long> = emptyList(),
    val tags: Collection<String> = emptyList(),
    /** The book is among those of the filter's [LibraryFilter.rule], as far as the phone was told. */
    val inRule: Boolean = false,
)

/** The formats that are one, "Ebook", with a server that has shelves (ADR 0036). */
val EBOOK_KINDS = setOf(ItemKind.Epub, ItemKind.Pdf, ItemKind.Mobi, ItemKind.Fb2)

/** A saved filter (a smart folder) whose rules say more than the sheet can tick: the server's JSON, applied as it is. */
@Serializable
data class SavedRule(
    val id: Long,
    val name: String,
    val json: String,
)

@Serializable
data class LibraryFilter(
    val formats: Set<ItemKind> = emptySet(),
    /** Genre slugs. */
    val genres: Set<String> = emptySet(),
    val statuses: Set<FilterStatus> = emptySet(),
    val libraries: Set<Long> = emptySet(),
    /** Language codes. */
    val languages: Set<String> = emptySet(),
    val showHidden: Boolean = false,
    val needsReview: Boolean = false,
    /** Only what is on this device; its default stays here too. */
    val onPhone: Boolean = false,
    /** Shelf ids (ADR 0036); negative for a shelf the server does not know yet. */
    val shelves: Set<Long> = emptySet(),
    val tags: Set<String> = emptySet(),
    val rule: SavedRule? = null,
    /** These ticks are a saved filter's, applied as it is. */
    val savedFrom: Boolean = false,
    /** A saved filter names a shelf that is gone: nothing is shown, and the line says why. */
    val shelfGone: Boolean = false,
) {
    /** Only the phone can answer: a shelf in it has not reached the server. */
    val localOnly: Boolean get() = shelfGone || shelves.any { it < 0 }

    /** [count] as the Filter button of a server with shelves shows it: Ebook is one choice. */
    val shelvedCount: Int
        get() = count - if (formats.containsAll(EBOOK_KINDS)) EBOOK_KINDS.size - 1 else 0

    /** A stored choice with some of the ebook formats means Ebook. */
    fun withEbooks(): LibraryFilter = if (formats.any { it in EBOOK_KINDS }) copy(formats = formats + EBOOK_KINDS) else this

    /** How many choices are on: what the Filter button shows. */
    val count: Int
        get() =
            formats.size + genres.size + statuses.size + libraries.size + languages.size + shelves.size + tags.size +
                (if (rule != null) 1 else 0) +
                listOf(showHidden, needsReview, onPhone).count { it }

    /** Whether the list can be narrower than without it (Show hidden only adds). */
    val narrows: Boolean
        get() = formats.isNotEmpty() || genres.isNotEmpty() || statuses.isNotEmpty() || libraries.isNotEmpty() ||
            languages.isNotEmpty() || needsReview || onPhone || shelves.isNotEmpty() || tags.isNotEmpty() || rule != null ||
            shelfGone

    /** Whether the server has to be given a filter. */
    val asksServer: Boolean
        get() = shelfGone || copy(showHidden = false, onPhone = false).count > 0

    /** The server's filter language (`POST /filters/validate` lists its fields); null when nothing needs saying. */
    fun serverFilter(): JsonObject? {
        if (!asksServer) return null
        val all =
            buildJsonArray {
                if (formats.isNotEmpty()) add(anyOf("kind", formats.map { it.wire }.sorted()))
                if (genres.isNotEmpty()) add(anyOf("genre", genres.sorted().take(MAX_GROUP)))
                if (statuses.isNotEmpty()) {
                    add(
                        buildJsonObject {
                            put(
                                "read_status",
                                buildJsonArray { statuses.sorted().flatMap { it.serverValues }.forEach { add(it) } },
                            )
                        },
                    )
                }
                if (libraries.isNotEmpty()) {
                    add(buildJsonObject { put("library_id", buildJsonArray { libraries.sorted().take(MAX_GROUP).forEach { add(it) } }) })
                }
                if (languages.isNotEmpty()) add(anyOf("language", languages.sorted().take(MAX_GROUP)))
                if (needsReview) add(buildJsonObject { put("match_state", JsonPrimitive("needs_review")) })
                // At the top level, where `sort=shelf` looks for its one shelf.
                val known = shelves.filter { it > 0 }.sorted().take(MAX_GROUP)
                if (known.isNotEmpty()) {
                    add(buildJsonObject { put("in_collection", buildJsonArray { known.forEach { add(it) } }) })
                }
                if (tags.isNotEmpty()) {
                    add(buildJsonObject { put("tag", buildJsonArray { tags.sorted().take(MAX_GROUP).forEach { add(it) } }) })
                }
                rule?.let { saved -> runCatching { ApiJson.parseToJsonElement(saved.json) }.getOrNull()?.let { add(it) } }
            }
        return buildJsonObject { put("all", all) }
    }

    private fun anyOf(
        field: String,
        values: List<String>,
    ) = buildJsonObject {
        put("any", buildJsonArray { values.forEach { add(buildJsonObject { put(field, JsonPrimitive(it)) }) } })
    }

    /** What the server would answer, for a book on the phone. */
    fun matches(book: FilterFacts): Boolean {
        if (shelfGone) return false
        if (!showHidden && book.hidden) return false
        if (onPhone && !book.onPhone) return false
        if (formats.isNotEmpty() && book.kinds.none { it in formats }) return false
        if (genres.isNotEmpty() && book.genres.none { genre -> genres.any { it.equals(genre, ignoreCase = true) } }) return false
        if (statuses.isNotEmpty() && book.status !in statuses) return false
        if (libraries.isNotEmpty() && book.libraries.none { it in libraries }) return false
        if (languages.isNotEmpty()) {
            val language = book.language?.lowercase(Locale.ROOT) ?: return false
            if (languages.map { it.lowercase(Locale.ROOT) }.none { language == it || language.startsWith("$it-") }) return false
        }
        if (shelves.isNotEmpty() && book.shelves.none { it in shelves }) return false
        if (tags.isNotEmpty()) {
            val wanted = tags.mapTo(HashSet(), ::asciiLower)
            if (book.tags.none { asciiLower(it) in wanted }) return false
        }
        if (rule != null && !book.inRule) return false
        return !needsReview || book.needsReview
    }

    companion object {
        val NONE = LibraryFilter()

        /** The server takes at most 50 entries in a group. */
        private const val MAX_GROUP = 40
    }
}
