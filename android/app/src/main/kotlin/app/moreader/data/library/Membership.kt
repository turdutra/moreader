package app.moreader.data.library

import app.moreader.data.api.ApiJson
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.MoreaderDatabase
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer

/*
 * What the filter asks of a book that the book's own row does not say (ADR 0036): its shelves, which are in Room, and
 * its tags and whether a saved filter holds it, which the server's lists do not say. For those the server is asked which
 * books they are whenever it can be ([keys] of the journal cache), and the answer is kept. A book whose page was asked
 * for after that answer says its tags itself.
 */

/** The server's answer to "which books have this tag" (or are in this saved filter), and when it was given. */
@Serializable
data class KeptAnswer(
    val at: Long,
    val ids: List<Long>,
) {
    fun row(
        serverId: Long,
        key: String,
    ) = JournalCacheEntity(serverId, key, ApiJson.encodeToString(serializer(), this), at)

    companion object {
        fun tagKey(tag: String) = "tag:" + asciiLower(tag)

        fun ruleKey(id: Long) = "rule:$id"

        suspend fun read(
            db: MoreaderDatabase,
            serverId: Long,
            key: String,
        ): KeptAnswer? =
            db.journal().cache(serverId, key)?.let { runCatching { ApiJson.decodeFromString(serializer(), it.json) }.getOrNull() }
    }
}

class Membership(
    private val shelves: Map<Long, Set<Long>>,
    private val tags: Map<Long, Set<String>>,
    private val rule: Set<Long>,
    /** Every tag and saved filter asked about had an answer: without one, some books may be missing. */
    val complete: Boolean,
) {
    fun add(
        facts: FilterFacts,
        workId: Long,
    ): FilterFacts =
        facts.copy(shelves = shelves[workId].orEmpty(), tags = tags[workId].orEmpty(), inRule = workId in rule)

    companion object {
        val NONE = Membership(emptyMap(), emptyMap(), emptySet(), complete = true)

        /** Whether [filter] needs any of this. */
        fun needed(filter: LibraryFilter) = filter.shelves.isNotEmpty() || filter.tags.isNotEmpty() || filter.rule != null

        suspend fun load(
            db: MoreaderDatabase,
            serverId: Long,
            filter: LibraryFilter,
        ): Membership {
            if (!needed(filter)) return NONE
            val shelves = HashMap<Long, MutableSet<Long>>()
            for (shelf in filter.shelves) {
                for (member in db.personal().collectionWorks(serverId, shelf)) {
                    shelves.getOrPut(member.workId) { HashSet() } += shelf
                }
            }
            var complete = true
            val tags = HashMap<Long, MutableSet<String>>()
            if (filter.tags.isNotEmpty()) {
                val strings = ListSerializer(String.serializer())
                val details =
                    db.journal().detailTags(serverId).map {
                        Triple(
                            it.workId,
                            it.cachedAt,
                            runCatching {
                                ApiJson.decodeFromString(
                                    strings,
                                    it.tagsJson,
                                )
                            }.getOrDefault(emptyList()).mapTo(HashSet(), ::asciiLower),
                        )
                    }
                for (tag in filter.tags) {
                    val name = asciiLower(tag)
                    val answer = KeptAnswer.read(db, serverId, KeptAnswer.tagKey(tag))
                    if (answer == null) complete = false
                    // A page asked for since then knows better, also that the tag is gone.
                    val newer = answer?.let { db.journal().detailsSince(serverId, it.at).toHashSet() }.orEmpty()
                    answer?.ids?.forEach { if (it !in newer) tags.getOrPut(it) { HashSet() } += name }
                    for ((id, at, own) in details) {
                        if ((answer == null || at > answer.at) && name in own) tags.getOrPut(id) { HashSet() } += name
                    }
                }
            }
            val rule =
                filter.rule
                    ?.let {
                        val answer = KeptAnswer.read(db, serverId, KeptAnswer.ruleKey(it.id))
                        if (answer == null) complete = false
                        answer?.ids?.toHashSet()
                    }.orEmpty()
            return Membership(shelves, tags, rule, complete)
        }
    }
}
