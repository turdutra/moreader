package app.moreader.data.sync

import app.moreader.data.api.ApiJson
import app.moreader.data.outbox.Outbox
import kotlinx.serialization.KSerializer

/** Queues the requests of one login on the [Outbox] and wakes the sender (the repositories write Room first, then call this). */
class SyncWriter(
    private val outbox: Outbox,
    val serverId: Long,
    val userId: Long,
    private val kickIn: (delayMs: Long) -> Unit = {},
    private val kick: () -> Unit = {},
) {
    suspend fun <T> queue(
        kind: String,
        serializer: KSerializer<T>,
        op: T,
        dedupeKey: String? = null,
        /** False when the caller sends it itself first. */
        wake: Boolean = true,
    ) {
        outbox.enqueue(serverId, userId, kind, ApiJson.encodeToString(serializer, op), dedupeKey)
        if (wake) kick()
    }

    /** Forgets the row with [dedupeKey] if it still says exactly [op]. */
    suspend fun <T> dropExactly(
        dedupeKey: String,
        serializer: KSerializer<T>,
        op: T,
    ) = outbox.dropExactly(serverId, userId, dedupeKey, ApiJson.encodeToString(serializer, op))

    /** Whether a row with [dedupeKey] has not reached the server. */
    suspend fun waiting(dedupeKey: String): Boolean = outbox.waiting(serverId, userId, dedupeKey)

    /** Whether a row of one of [kinds] has not reached the server. */
    suspend fun waitingKind(kinds: Set<String>): Boolean = outbox.waitingKind(serverId, userId, kinds)

    /** Forgets the row with [dedupeKey]: what it said no longer counts. */
    suspend fun drop(dedupeKey: String) = outbox.drop(serverId, userId, dedupeKey)

    /** Wakes the sender again: rows queued inside a database transaction are only there once it has ended. */
    fun wake() = kick()

    /** [wake] in [delayMs]; asking again starts the wait over. */
    fun wakeIn(delayMs: Long) = kickIn(delayMs)
}
