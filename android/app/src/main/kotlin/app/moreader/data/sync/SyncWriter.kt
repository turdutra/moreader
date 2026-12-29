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
    private val transaction: Transaction = { it() },
    private val kick: () -> Unit = {},
) {
    /**
     * Runs [change], which writes Room and queues what tells the server, in one transaction: both are stored or neither. A
     * change that is only in Room (the app died in between) would look done here and never reach the server. What it
     * reads is as it writes it, so two quick taps do not undo each other. The sender is woken when it is over.
     */
    suspend fun <T> together(
        wake: Boolean = true,
        change: suspend () -> T,
    ): T {
        val made = arrayOfNulls<Any?>(1)
        transaction { made[0] = change() }
        if (wake) kick()
        @Suppress("UNCHECKED_CAST")
        return made[0] as T
    }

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

    /** Whether the row that waits under [dedupeKey] says exactly [op]: nothing later has been queued, and it was not sent. */
    suspend fun <T> waitingExactly(
        dedupeKey: String,
        serializer: KSerializer<T>,
        op: T,
    ): Boolean = outbox.payload(serverId, userId, dedupeKey) == ApiJson.encodeToString(serializer, op)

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
