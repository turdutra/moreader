package app.moreader.data.journal

import app.moreader.data.api.ApiJson
import app.moreader.data.api.ContributorDto
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer

/** The names credited on a book as the journal keeps them: a JSON array of strings. */
object JournalNames {
    private val names = ListSerializer(String.serializer())
    private val contributors = ListSerializer(ContributorDto.serializer())

    fun toJson(list: List<String>): String = ApiJson.encodeToString(names, list)

    /** From the contributors column of the library cache (authors, or everyone when nobody is an author). */
    fun fromContributors(json: String): String {
        val all = runCatching { ApiJson.decodeFromString(contributors, json) }.getOrDefault(emptyList())
        return toJson(credited(all))
    }

    fun credited(all: List<ContributorDto>): List<String> =
        all
            .filter { it.role == app.moreader.data.model.ContributorRole.Author }
            .ifEmpty { all }
            .map { it.name }

    fun read(json: String): String = runCatching { ApiJson.decodeFromString(names, json) }.getOrDefault(emptyList()).joinToString(", ")
}
