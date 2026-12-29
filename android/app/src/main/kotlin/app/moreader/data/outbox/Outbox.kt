package app.moreader.data.outbox

import app.moreader.data.db.OutboxDao
import app.moreader.data.db.OutboxEntity
import kotlinx.coroutines.CancellationException

/** What became of one row. */
enum class OutboxOutcome {
    /** The server took it. */
    Sent,

    /** The server refused it for good (a 4xx that a retry cannot change): forget it. */
    Dropped,

    /** The row waits for the user (another device moved the position): kept, and it holds nothing back. */
    Held,

    /** Not now (network, 5xx, 401 of a login that just ended): keep it and try again later. */
    Retry,
}

/** Sends the rows of one kind. A thrown exception counts as [OutboxOutcome.Retry]. */
fun interface OutboxHandler {
    suspend fun handle(payloadJson: String): OutboxOutcome
}

/** The login whose rows may be sent now, and how to send each kind of row. */
class OutboxTarget(
    val serverId: Long,
    val userId: Long,
    val handlers: Map<String, OutboxHandler>,
)

data class DrainResult(
    val sent: Int,
    val dropped: Int,
    /** Rows of this login still waiting. */
    val waiting: Int,
    /** Unix milliseconds of the earliest retry, or null when nothing waits. */
    val nextAttemptAt: Long?,
)

/**
 * The persistent queue of requests that must reach the server eventually (phase 7's outbox), in Room
 * so that it survives the process dying and a phone that stays offline. Each row is one request: a [kind]
 * and a JSON payload.
 *
 * Order matters: a folder must exist before works are put in it, so rows go out **oldest first, one at a
 * time**, and a row that waits in its backoff holds back every later row of an ordered kind (everything except
 * the independent ones, [INDEPENDENT_KINDS]: listening time depends on nothing). A failure that looks like the
 * network being down ends the round, because the rest would fail too. A row that fails stays, with exponential
 * backoff ([backoffMs]); retrying sends the same payload (for listening: the same `client_id`), so the server
 * counts it once. Each row is read again just before it is sent, so a handler that learned a server id
 * ([remap]) has already rewritten the rows that refer to the temporary one.
 */
class Outbox(
    private val dao: OutboxDao,
    private val clock: () -> Long = System::currentTimeMillis,
    /** The most rows kept per kind. */
    private val maxPerKind: Int = MAX_PER_KIND,
) {
    /**
     * Stores a request. A row with the same [dedupeKey] of the same login that has not gone out yet is replaced:
     * only the latest position, review or folder order counts.
     */
    suspend fun enqueue(
        serverId: Long,
        userId: Long,
        kind: String,
        payloadJson: String,
        dedupeKey: String? = null,
    ) {
        dao.put(
            OutboxEntity(
                serverId = serverId,
                userId = userId,
                kind = kind,
                payloadJson = payloadJson,
                createdAt = clock(),
                dedupeKey = dedupeKey,
            ),
            keep = maxPerKind,
        )
    }

    suspend fun waiting(
        serverId: Long,
        userId: Long,
        dedupeKey: String,
    ): Boolean = payload(serverId, userId, dedupeKey) != null

    /** What waits to be sent under [dedupeKey], or null. */
    suspend fun payload(
        serverId: Long,
        userId: Long,
        dedupeKey: String,
    ): String? = dao.waiting(serverId, userId, dedupeKey)

    suspend fun waitingKind(
        serverId: Long,
        userId: Long,
        kinds: Set<String>,
    ): Boolean = dao.waitingKind(serverId, userId, kinds)

    suspend fun drop(
        serverId: Long,
        userId: Long,
        dedupeKey: String,
    ) = dao.deleteByDedupe(serverId, userId, dedupeKey)

    suspend fun dropExactly(
        serverId: Long,
        userId: Long,
        dedupeKey: String,
        payloadJson: String,
    ) = dao.deleteExactly(serverId, userId, dedupeKey, payloadJson)

    /**
     * Sends what is due for [target] (everything when [ignoreBackoff]: the network just came back).
     * Rows of other logins stay untouched.
     */
    suspend fun drain(
        target: OutboxTarget,
        ignoreBackoff: Boolean = false,
    ): DrainResult {
        dao.deleteOlderThan(clock() - MAX_AGE_MS)
        var sent = 0
        var dropped = 0
        var blocked = false
        var clippingsBlocked = false
        var afterId = 0L
        while (true) {
            val row = dao.rows(target.serverId, target.userId, afterId, 1).firstOrNull() ?: break
            afterId = row.id
            val ordered = row.kind !in INDEPENDENT_KINDS
            val clipping = row.kind in CLIPPING_KINDS
            // Clippings wait for the rows before them (a quote of a highlight), but never hold back the others.
            if (ordered && (blocked || (clipping && clippingsBlocked))) continue
            if (!ignoreBackoff && row.nextAttemptAt > clock()) {
                if (clipping) {
                    clippingsBlocked = true
                } else if (ordered) {
                    blocked = true
                }
                continue
            }
            val handler = target.handlers[row.kind]
            if (handler == null) {
                // A kind this version does not know (a downgrade): keep it, do not send it anywhere, and do not let it
                // hold anything back (the rows it depends on are of its own, newer kind).
                dao.reschedule(row.id, row.attempts, clock() + backoffMs(row.attempts + 1))
                continue
            }
            when (run(handler, row)) {
                OutboxOutcome.Sent -> {
                    dao.delete(row.id)
                    sent++
                }

                OutboxOutcome.Dropped -> {
                    dao.delete(row.id)
                    dropped++
                }

                OutboxOutcome.Held -> {
                    dao.reschedule(row.id, row.attempts, clock() + MAX_BACKOFF_MS)
                }

                OutboxOutcome.Retry -> {
                    val attempts = row.attempts + 1
                    dao.reschedule(row.id, attempts, clock() + backoffMs(attempts))
                    if (clipping) {
                        clippingsBlocked = true
                    } else {
                        break
                    }
                }
            }
        }
        return DrainResult(sent, dropped, dao.count(target.serverId), dao.earliestAttempt(target.serverId, target.userId))
    }

    private suspend fun run(
        handler: OutboxHandler,
        row: OutboxEntity,
    ): OutboxOutcome =
        try {
            handler.handle(row.payloadJson)
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            OutboxOutcome.Retry
        }

    /**
     * The server gave an id to something made offline under the temporary id [from]: every waiting row of this login
     * that names it in one of [fields] (JSON number fields of the payload) is rewritten to [to].
     */
    suspend fun remap(
        serverId: Long,
        userId: Long,
        fields: Set<String>,
        from: Long,
        to: Long,
    ) {
        for (row in dao.all(serverId, userId)) {
            val rewritten = IdRemap.apply(row.payloadJson, fields, from, to) ?: continue
            dao.updatePayload(row.id, rewritten)
        }
    }

    suspend fun pending(serverId: Long): Int = dao.count(serverId)

    /** Forgets everything: the login ended (sign-out, revoked session) and no row may go out with another token. */
    suspend fun clear() = dao.deleteAll()

    companion object {
        /** A month of listening for more than five hours a day, in pieces of a minute. */
        const val MAX_PER_KIND = 10_000
        const val MAX_AGE_MS = 30L * 24 * 60 * 60 * 1000
        private const val BASE_BACKOFF_MS = 15_000L
        private const val MAX_BACKOFF_MS = 15L * 60 * 1000

        /** Kinds that depend on no other row: they are not held back by a row that waits. */
        val INDEPENDENT_KINDS = setOf("listening")

        /**
         * Ordered among themselves and behind the rows before them, but a clipping that cannot be sent (a server older
         * than the Journal) does not stop positions, reviews or folders.
         */
        val CLIPPING_KINDS = setOf("clipping_create", "clipping_update", "clipping_delete")

        /** 15 s after the first failure, doubling, at most 15 minutes. */
        fun backoffMs(attempts: Int): Long {
            val shift = (attempts - 1).coerceIn(0, 20)
            return minOf(MAX_BACKOFF_MS, BASE_BACKOFF_MS shl shift)
        }
    }
}
