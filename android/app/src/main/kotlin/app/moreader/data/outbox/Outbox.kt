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
 * and a JSON payload. A row that fails stays, with exponential backoff ([backoffMs]); rows are sent oldest
 * first and a failure that looks like the network being down ends the round, because the rest would fail too.
 * Retrying a row sends the same payload (for listening: the same `client_id`), so the server counts it once.
 */
class Outbox(
    private val dao: OutboxDao,
    private val clock: () -> Long = System::currentTimeMillis,
    /** The most rows kept per kind. */
    private val maxPerKind: Int = MAX_PER_KIND,
) {
    suspend fun enqueue(
        serverId: Long,
        userId: Long,
        kind: String,
        payloadJson: String,
    ) {
        dao.insert(OutboxEntity(serverId = serverId, userId = userId, kind = kind, payloadJson = payloadJson, createdAt = clock()))
        dao.trim(kind, maxPerKind)
    }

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
        var stop = false
        var afterId = 0L
        while (!stop) {
            val now = clock()
            val batch = dao.due(target.serverId, target.userId, if (ignoreBackoff) Long.MAX_VALUE else now, afterId, BATCH)
            if (batch.isEmpty()) break
            afterId = batch.last().id
            for (row in batch) {
                val handler = target.handlers[row.kind]
                if (handler == null) {
                    // A kind this version does not know (a downgrade): keep it, do not send it anywhere.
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

                    OutboxOutcome.Retry -> {
                        val attempts = row.attempts + 1
                        dao.reschedule(row.id, attempts, clock() + backoffMs(attempts))
                        stop = true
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

    suspend fun pending(serverId: Long): Int = dao.count(serverId)

    /** Forgets everything: the login ended (sign-out, revoked session) and no row may go out with another token. */
    suspend fun clear() = dao.deleteAll()

    companion object {
        const val MAX_PER_KIND = 1000
        const val MAX_AGE_MS = 30L * 24 * 60 * 60 * 1000
        private const val BATCH = 50
        private const val BASE_BACKOFF_MS = 15_000L
        private const val MAX_BACKOFF_MS = 15L * 60 * 1000

        /** 15 s after the first failure, doubling, at most 15 minutes. */
        fun backoffMs(attempts: Int): Long {
            val shift = (attempts - 1).coerceIn(0, 20)
            return minOf(MAX_BACKOFF_MS, BASE_BACKOFF_MS shl shift)
        }
    }
}
