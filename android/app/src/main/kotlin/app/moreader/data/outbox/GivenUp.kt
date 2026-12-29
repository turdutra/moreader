package app.moreader.data.outbox

import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.JournalDao
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.serialization.json.Json

/**
 * What the outbox stopped trying to send, until the user has been told: it happens in the background, perhaps with the
 * app closed. How many of each [OutboxGroup]; cleared with everything else at sign-out.
 */
class GivenUp(
    private val dao: JournalDao,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    fun observe(serverId: Long): Flow<Map<OutboxGroup, Int>> =
        dao.observeCache(serverId, KEY).map { parse(it?.json) }.distinctUntilChanged()

    suspend fun add(
        serverId: Long,
        kind: String,
    ) {
        val group = OutboxGroup.of(kind)
        val before = parse(dao.cache(serverId, KEY)?.json)
        val counts = (before + (group to (before[group] ?: 0) + 1)).mapKeys { it.key.name }
        dao.upsertCache(JournalCacheEntity(serverId, KEY, Json.encodeToString(counts), clock()))
    }

    /** The user has read it. */
    suspend fun seen(serverId: Long) = dao.deleteCache(serverId, KEY)

    private fun parse(json: String?): Map<OutboxGroup, Int> {
        val counts = json?.let { runCatching { Json.decodeFromString<Map<String, Int>>(it) }.getOrNull() }.orEmpty()
        return OutboxGroup.entries.mapNotNull { group -> counts[group.name]?.let { group to it } }.toMap()
    }

    companion object {
        /** In `journal_cache`; [app.moreader.data.db.PersonalDao.deleteJournalCache] (a resync) leaves it. */
        const val KEY = "given_up"
    }
}
