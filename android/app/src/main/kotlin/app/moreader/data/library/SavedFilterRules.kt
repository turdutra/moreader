package app.moreader.data.library

import app.moreader.data.api.ApiJson
import app.moreader.data.model.ItemKind
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.longOrNull

/**
 * The ticks that say what a saved filter's rules say, so that applying it shows them and it works without the server.
 * Null when the rules say more (or anything else) than the sheet can tick: they are then applied as they are.
 *
 * What is read is what [LibraryFilter.serverFilter] writes, and the same with single values: a list of groups that all
 * must hold, each one field (a value or a list) or an `any` of one field. No field twice.
 */
fun filterFromRules(json: String): LibraryFilter? {
    val root = runCatching { ApiJson.parseToJsonElement(json) }.getOrNull() as? JsonObject ?: return null
    val groups = (root["all"] as? JsonArray)?.toList() ?: listOf(root)
    var filter = LibraryFilter.NONE
    val seen = HashSet<String>()
    for (group in groups) {
        val (field, values) = fieldOf(group) ?: return null
        if (!seen.add(field) || values.isEmpty()) return null
        val words = values.mapNotNull { it.takeIf { v -> v.isString }?.content }
        val numbers = values.mapNotNull { it.takeUnless { v -> v.isString }?.longOrNull }
        val allWords = words.size == values.size
        val allNumbers = numbers.size == values.size
        filter =
            when {
                field == "kind" && allWords -> {
                    val kinds = words.map { wire -> ItemKind.entries.firstOrNull { it.wire == wire } ?: return null }
                    // Some of the ebook formats only: the sheet cannot say that.
                    if (kinds.any { it in EBOOK_KINDS } && !kinds.containsAll(EBOOK_KINDS)) return null
                    filter.copy(formats = kinds.toSet())
                }

                field == "genre" && allWords -> {
                    filter.copy(genres = words.toSet())
                }

                field == "tag" && allWords -> {
                    filter.copy(tags = words.toSet())
                }

                field == "language" && allWords -> {
                    filter.copy(languages = words.toSet())
                }

                field == "library_id" && allNumbers -> {
                    filter.copy(libraries = numbers.toSet())
                }

                field == "in_collection" && allNumbers -> {
                    filter.copy(shelves = numbers.toSet())
                }

                field == "match_state" && words == listOf("needs_review") -> {
                    filter.copy(needsReview = true)
                }

                field == "read_status" && allWords -> {
                    val statuses = FilterStatus.entries.filter { status -> status.serverValues.all { it in words } }
                    if (statuses.flatMap { it.serverValues }.toSet() != words.toSet()) return null
                    filter.copy(statuses = statuses.toSet())
                }

                else -> {
                    return null
                }
            }
    }
    return filter.takeIf { it.count > 0 }
}

/** The one field of a group and what it may be: `{"tag": "x"}`, `{"tag": ["x"]}` or `{"any": [{"tag": "x"}, …]}`. */
private fun fieldOf(element: JsonElement): Pair<String, List<JsonPrimitive>>? {
    val entry = (element as? JsonObject)?.entries?.singleOrNull() ?: return null
    val value = entry.value
    if (entry.key == "any") {
        val parts = (value as? JsonArray)?.map { fieldOf(it) ?: return null } ?: return null
        val field = parts.map { it.first }.distinct().singleOrNull() ?: return null
        return field to parts.flatMap { it.second }
    }
    if (entry.key == "all" || entry.key == "not") return null
    val values =
        when (value) {
            is JsonPrimitive -> listOf(value)
            is JsonArray -> value.map { it as? JsonPrimitive ?: return null }
            else -> return null
        }
    if (values.any { it.contentOrNull == null || (!it.isString && it.booleanOrNull != null) }) return null
    return entry.key to values
}

/** The shelves a saved filter names, anywhere in its rules. */
fun shelvesNamed(json: String): Set<Long> {
    val found = HashSet<Long>()

    fun read(element: JsonElement) {
        when (element) {
            is JsonObject -> {
                for ((key, value) in element) {
                    if (key == "in_collection") {
                        val ids = if (value is JsonArray) value.toList() else listOf(value)
                        ids.forEach { (it as? JsonPrimitive)?.longOrNull?.let(found::add) }
                    } else {
                        read(value)
                    }
                }
            }

            is JsonArray -> {
                element.forEach(::read)
            }

            else -> {
                Unit
            }
        }
    }
    runCatching { ApiJson.parseToJsonElement(json) }.getOrNull()?.let(::read)
    return found
}
