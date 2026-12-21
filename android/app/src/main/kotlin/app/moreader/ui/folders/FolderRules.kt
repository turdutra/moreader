package app.moreader.ui.folders

import android.content.Context
import app.moreader.R
import app.moreader.data.api.ApiJson
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.ui.common.ratingText
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull

/*
 * A smart folder's rules as short words, for the locked chips of the Folders view (ADR 0023). The filter language is
 * the server's (`db::filter`): groups `all` / `any` of one-field conditions. What the app does not know is shown by its
 * field name, never dropped.
 */

/** One condition, or the alternatives of an `any` group. */
data class Rule(
    val alternatives: List<Condition>,
)

data class Condition(
    val field: String,
    val value: JsonElement,
)

fun rulesOf(filterJson: String?): List<Rule> {
    val root = filterJson?.let { runCatching { ApiJson.parseToJsonElement(it) }.getOrNull() } as? JsonObject ?: return emptyList()
    return rules(root)
}

private fun rules(node: JsonObject): List<Rule> =
    node.entries.flatMap { (key, value) ->
        when {
            key == "all" && value is JsonArray -> {
                value.filterIsInstance<JsonObject>().flatMap(::rules)
            }

            key == "any" && value is JsonArray -> {
                val alternatives = value.filterIsInstance<JsonObject>().flatMap(::rules).flatMap { it.alternatives }
                listOf(Rule(alternatives))
            }

            else -> {
                listOf(Rule(listOf(Condition(key, value))))
            }
        }
    }

private fun JsonElement.words(): List<String> =
    when (this) {
        is JsonArray -> flatMap { it.words() }
        is JsonPrimitive -> listOfNotNull(contentOrNull)
        is JsonObject -> values.flatMap { it.words() }
    }

private val FIELD_NAMES =
    mapOf(
        "kind" to R.string.rule_kind,
        "library_id" to R.string.rule_library,
        "author" to R.string.rule_author,
        "narrator" to R.string.rule_narrator,
        "series" to R.string.rule_series,
        "genre" to R.string.rule_genre,
        "tag" to R.string.rule_tag,
        "language" to R.string.rule_language,
        "age_rating" to R.string.rule_age_rating,
        "read_status" to R.string.rule_read_status,
        "rating" to R.string.rule_rating,
        "finished_on" to R.string.rule_finished_on,
        "added_at" to R.string.rule_added_at,
        "has_progress" to R.string.rule_has_progress,
        "in_collection" to R.string.rule_folder,
        "text" to R.string.rule_text,
        "match_state" to R.string.gear_identify,
    )

private fun value(
    context: Context,
    condition: Condition,
): String {
    val value = condition.value
    return when (condition.field) {
        "kind" -> {
            value.words().joinToString(", ") { wire ->
                when (ItemKind.entries.firstOrNull { it.wire == wire }) {
                    ItemKind.Audio -> context.getString(R.string.filter_audio)
                    ItemKind.Comic -> context.getString(R.string.filter_comic)
                    else -> wire.uppercase()
                }
            }
        }

        "read_status" -> {
            value.words().joinToString(", ") { wire ->
                when (ReadStatus.entries.firstOrNull { it.wire == wire }) {
                    ReadStatus.Want -> context.getString(R.string.status_want)
                    ReadStatus.Reading -> context.getString(R.string.status_reading)
                    ReadStatus.Finished -> context.getString(R.string.status_finished)
                    ReadStatus.Abandoned -> context.getString(R.string.status_abandoned)
                    else -> if (wire == "unread") context.getString(R.string.rule_unread) else wire
                }
            }
        }

        "rating" -> {
            val range = value as? JsonObject
            val min = (range?.get("min") as? JsonPrimitive)?.intOrNull
            val max = (range?.get("max") as? JsonPrimitive)?.intOrNull
            when {
                min != null && max != null -> "${ratingText(min)}–${ratingText(max)} ★"
                min != null -> "≥ ${ratingText(min)} ★"
                max != null -> "≤ ${ratingText(max)} ★"
                else -> context.getString(R.string.detail_not_rated)
            }
        }

        "has_progress" -> {
            context.getString(if (value.words().firstOrNull() == "true") R.string.rule_yes else R.string.rule_no)
        }

        "finished_on", "added_at" -> {
            val range = value as? JsonObject
            val from = range
                ?.get("from")
                ?.words()
                ?.firstOrNull()
                .orEmpty()
            val to = range
                ?.get("to")
                ?.words()
                ?.firstOrNull()
                .orEmpty()
            "$from … $to"
        }

        else -> {
            value.words().joinToString(", ")
        }
    }
}

/** The chip of each rule: "Genre: fantasy"; alternatives joined with "or". */
fun ruleLabels(
    context: Context,
    filterJson: String?,
): List<String> =
    rulesOf(filterJson).map { rule ->
        rule.alternatives.joinToString(" ${context.getString(R.string.rule_or)} ") { condition ->
            val name = FIELD_NAMES[condition.field]?.let(context::getString) ?: condition.field
            "$name: ${value(context, condition)}"
        }
    }
