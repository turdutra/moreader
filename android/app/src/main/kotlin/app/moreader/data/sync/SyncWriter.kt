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

    /** Wakes the sender again: rows queued inside a database transaction are only there once it has ended. */
    fun wake() = kick()
}
