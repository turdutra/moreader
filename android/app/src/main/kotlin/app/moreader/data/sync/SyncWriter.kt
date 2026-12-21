package app.moreader.data.sync

import app.moreader.data.api.ApiJson
import app.moreader.data.outbox.Outbox
import kotlinx.serialization.KSerializer

/** Queues the requests of one login on the [Outbox] and wakes the sender (the repositories write Room first, then call this). */
class SyncWriter(
    private val outbox: Outbox,
    val serverId: Long,
    val userId: Long,
    private val kick: () -> Unit = {},
) {
    suspend fun <T> queue(
        kind: String,
        serializer: KSerializer<T>,
        op: T,
        dedupeKey: String? = null,
    ) {
        outbox.enqueue(serverId, userId, kind, ApiJson.encodeToString(serializer, op), dedupeKey)
        kick()
    }

    /** Whether a row with [dedupeKey] has not reached the server. */
    suspend fun waiting(dedupeKey: String): Boolean = outbox.waiting(serverId, userId, dedupeKey)

    /** Forgets the row with [dedupeKey]: what it said no longer counts. */
    suspend fun drop(dedupeKey: String) = outbox.drop(serverId, userId, dedupeKey)

    /** Wakes the sender again: rows queued inside a database transaction are only there once it has ended. */
    fun wake() = kick()
}
