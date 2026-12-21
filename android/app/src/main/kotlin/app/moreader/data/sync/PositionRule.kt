package app.moreader.data.sync

import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.db.JournalDao
import kotlinx.coroutines.CancellationException
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.doubleOrNull
import kotlin.math.abs

/**
 * The one rule for positions (ADR 0015): this device never replaces a position that another device moved since this
 * device last knew the server's, without asking. For each item the **base** is kept: the server's row that reading
 * here started from, or none. Before anything is sent the server is asked; a row that is neither the base, nor this
 * device's own, nor the same place is another device's news, and the send waits. An unanswered question changes
 * nothing, so every later send waits too, in the readers and in the outbox alike.
 */
class PositionRule(
    private val api: MoreaderApi,
    private val cache: JournalDao,
    private val serverId: Long,
    private val clock: () -> Long = System::currentTimeMillis,
) {
    @Volatile
    private var device: Long? = null

    suspend fun base(itemId: Long): ProgressInfoDto? =
        cache.cache(serverId, key(itemId))?.let {
            runCatching { ApiJson.decodeFromString(ProgressInfoDto.serializer(), it.json) }.getOrNull()
        }

    suspend fun setBase(
        itemId: Long,
        row: ProgressInfoDto?,
    ) {
        if (row == null) {
            cache.deleteCache(serverId, key(itemId))
        } else {
            val json = ApiJson.encodeToString(ProgressInfoDto.serializer(), row)
            cache.upsertCache(JournalCacheEntity(serverId, key(itemId), json, clock()))
        }
    }

    /**
     * The server's row, to be judged before a send. A refusal about the item itself (a 404: it is gone) is left for
     * the send to meet; anything else, a server error too, is thrown, so that nothing goes out unchecked.
     */
    suspend fun serverRow(itemId: Long): ProgressInfoDto? =
        try {
            api.progress(itemId)
        } catch (e: ApiException) {
            if (e.isUnauthorized || e.status !in 400..499 || e.status == 408 || e.status == 429) throw e
            null
        }

    /**
     * [theirs] when another device moved the position and the user has not said what to do, else null. [mine] is the
     * place here: what is about to be sent, or what the reader started from.
     */
    suspend fun movedBy(
        theirs: ProgressInfoDto?,
        mine: ProgressInfoDto?,
    ): ProgressInfoDto? {
        if (theirs == null) return null
        val itemId = theirs.itemId
        val base = base(itemId)
        if (base != null && base.updatedAt == theirs.updatedAt && base.locator == theirs.locator) return null
        // Our own write whose answer was lost, the same place, or nothing worth going to.
        val nothingNew =
            if (mine == null) {
                theirs.percent < START_PERCENT
            } else {
                (mine.updatedAt == theirs.updatedAt && mine.locator == theirs.locator) || samePlace(theirs, mine)
            }
        if (nothingNew || writtenHere(theirs)) {
            setBase(itemId, theirs)
            return null
        }
        return theirs
    }

    private suspend fun writtenHere(row: ProgressInfoDto): Boolean {
        val writer = row.deviceId ?: return false
        val own =
            device ?: try {
                api
                    .devices()
                    .firstOrNull { it.current }
                    ?.id
                    ?.also { device = it }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                null
            }
        return writer == own
    }

    private fun samePlace(
        a: ProgressInfoDto,
        b: ProgressInfoDto,
    ): Boolean {
        if (a.locator == b.locator) return true
        val seconds = a.positionS
        val otherSeconds = b.positionS
        if (seconds != null && otherSeconds != null) return abs(seconds - otherSeconds) < SAME_SECONDS
        val page = a.locator["page"]
        if (page != null) return page == b.locator["page"]
        // An ebook: the same chapter and, in the whole book, within half a percent.
        val href = (a.locator["href"] as? JsonPrimitive)?.content
        return href != null && href == (b.locator["href"] as? JsonPrimitive)?.content && abs(a.percent - b.percent) < START_PERCENT
    }

    private fun key(itemId: Long) = "base:$itemId"

    private companion object {
        const val SAME_SECONDS = 10.0
        const val START_PERCENT = 0.5
    }
}
