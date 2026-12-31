package app.moreader.data.outbox

import app.moreader.data.api.ApiException
import app.moreader.data.db.OutboxDao
import app.moreader.data.db.OutboxEntity
import kotlinx.coroutines.CancellationException
import java.io.IOException

/** What became of one row. */
enum class OutboxOutcome {
    /** The server took it. */
    Sent,

    /** The server refused it for good (a 4xx that a retry cannot change): forget it. */
    Dropped,

    /** The row waits for the user (another device moved the position): kept, and it holds nothing back. */
    Held,

    /** The server answered, but could not take this one (a 500, an answer nobody can read): kept, its lane waits. */
    Failed,

    /** No answer. Whether that is about this row or about the server is asked ([OutboxTarget.serverAnswers]). */
    NoAnswer,

    /** The server takes nothing now (its disk is full, too many requests, the login just ended): kept, all rows wait. */
    Retry,
    ;

    companion object {
        /** What a request that failed with [e] means for its row. */
        fun of(e: Exception): OutboxOutcome =
            when (e) {
                is ApiException -> {
                    when (e.status) {
                        408 -> NoAnswer

                        // 412: the server was restored from an older copy; the next sync comes first.
                        401, 412, 429, 502, 503, 504, 507 -> Retry

                        in 400..499 -> Dropped

                        else -> Failed
                    }
                }

                is IOException -> {
                    NoAnswer
                }

                else -> {
                    Failed
                }
            }
    }
}

/** Sends the rows of one kind. A thrown exception counts as [OutboxOutcome.of] says. */
fun interface OutboxHandler {
    suspend fun handle(payloadJson: String): OutboxOutcome
}

/** The login whose rows may be sent now, and how to send each kind of row. */
class OutboxTarget(
    val serverId: Long,
    val userId: Long,
    val handlers: Map<String, OutboxHandler>,
    /** Asks the server something small, after a row got no answer: true when it is there, so the row is what fails. */
    val serverAnswers: suspend () -> Boolean = { false },
)

data class DrainResult(
    val sent: Int,
    val dropped: Int,
    /** Rows of this login still waiting. */
    val waiting: Int,
    /** Unix milliseconds of the earliest retry, or null when nothing waits. */
    val nextAttemptAt: Long?,
    /** Rows the server failed on for so long that they were given up. */
    val givenUp: Int = 0,
)

/**
 * The persistent queue of requests that must reach the server eventually (phase 7's outbox), in Room
 * so that it survives the process dying and a phone that stays offline. Each row is one request: a [kind]
 * and a JSON payload.
 *
 * Order matters where one row needs another (a folder must exist before works are put in it), so rows go out **oldest
 * first, one at a time**, and one that cannot go out holds back the later rows of its lane ([Lanes]), not the others.
 * A row that fails stays, with exponential backoff ([backoffMs]); retrying sends the same payload (for listening: the
 * same `client_id`), so the server counts it once. When the server itself is away or takes nothing, that is no failure
 * of the row: the round ends and the whole queue pauses, so a phone that is offline does not try row after row.
 * Each row is read again just before it is sent, so a handler that learned a server id ([remap]) has already rewritten
 * the rows that refer to the temporary one.
 *
 * A row waits as long as the phone is offline, however long that is. Only one the server itself keeps failing on, for
 * [MAX_FAILING_MS], is given up, and the user is told ([onGivenUp]).
 */
class Outbox(
    private val dao: OutboxDao,
    private val clock: () -> Long = System::currentTimeMillis,
    /** The most rows kept per kind. */
    private val maxPerKind: Int = MAX_PER_KIND,
    /** A row of this server and kind is given up; called before it goes. */
    private val onGivenUp: suspend (serverId: Long, kind: String) -> Unit = { _, _ -> },
) {
    /** Until when nothing is sent, after rounds that the server cut short. In memory: a new process may ask at once. */
    @Volatile
    private var pausedUntil = 0L

    @Volatile
    private var shortRounds = 0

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
        if (!ignoreBackoff && isAhead(pausedUntil)) return result(target, next = pausedUntil)
        var sent = 0
        var dropped = 0
        var givenUp = 0
        var failures = 0
        var next: Long? = null
        val lanes = Lanes()
        var afterId = 0L
        while (true) {
            val row = dao.rows(target.serverId, target.userId, afterId, 1).firstOrNull() ?: break
            afterId = row.id
            if (lanes.waits(row.kind)) continue
            if (!ignoreBackoff && isAhead(row.nextAttemptAt)) {
                lanes.block(row.kind)
                next = earlier(next, row.nextAttemptAt)
                continue
            }
            val handler = target.handlers[row.kind]
            if (handler == null) {
                // A kind this version does not know (a downgrade): keep it, and do not send it anywhere.
                next = earlier(next, putOff(row, backoffMs(row.attempts + 1)))
                continue
            }
            var outcome = run(handler, row)
            if (outcome == OutboxOutcome.NoAnswer) {
                outcome = if (target.serverAnswers()) OutboxOutcome.Failed else OutboxOutcome.Retry
            }
            when (outcome) {
                OutboxOutcome.Sent -> {
                    dao.delete(row.id)
                    sent++
                }

                OutboxOutcome.Dropped -> {
                    dao.delete(row.id)
                    dropped++
                }

                OutboxOutcome.Held -> {
                    next = earlier(next, putOff(row, MAX_BACKOFF_MS))
                }

                OutboxOutcome.Failed -> {
                    val retryAt = failed(row)
                    if (retryAt == null) {
                        givenUp++
                    } else {
                        lanes.block(row.kind)
                        next = earlier(next, retryAt)
                    }
                    // Nothing seems to work: the rest is not sent into it as well.
                    if (++failures == MAX_FAILURES) return cutShort(target, sent, dropped, givenUp)
                }

                OutboxOutcome.Retry, OutboxOutcome.NoAnswer -> {
                    return cutShort(target, sent, dropped, givenUp)
                }
            }
        }
        shortRounds = 0
        pausedUntil = 0
        return result(target, next, sent, dropped, givenUp)
    }

    /** Whether [at] is still to come. Further away than any backoff it was set by a clock that has been put back since. */
    private fun isAhead(at: Long): Boolean = at - clock() in 1..MAX_BACKOFF_MS

    private fun earlier(
        a: Long?,
        b: Long,
    ): Long = if (a == null) b else minOf(a, b)

    /** The round ends here, and the next one waits longer each time in a row that nothing went out. */
    private suspend fun cutShort(
        target: OutboxTarget,
        sent: Int,
        dropped: Int,
        givenUp: Int,
    ): DrainResult {
        shortRounds = if (sent > 0) 1 else shortRounds + 1
        pausedUntil = clock() + backoffMs(shortRounds)
        return result(target, pausedUntil, sent, dropped, givenUp)
    }

    private suspend fun result(
        target: OutboxTarget,
        next: Long?,
        sent: Int = 0,
        dropped: Int = 0,
        givenUp: Int = 0,
    ): DrainResult {
        val waiting = dao.count(target.serverId)
        return DrainResult(sent, dropped, waiting, next.takeIf { waiting > 0 }, givenUp)
    }

    /** Not a failure: [row] is looked at again in [delayMs]. Returns when. */
    private suspend fun putOff(
        row: OutboxEntity,
        delayMs: Long,
    ): Long {
        val at = clock() + delayMs
        dao.reschedule(row.id, row.attempts, at, row.firstFailedAt)
        return at
    }

    /** Returns when [row] is tried again, or null: given up. A position never is: nothing waits for it, and it is replaced. */
    private suspend fun failed(row: OutboxEntity): Long? {
        val now = clock()
        val attempts = row.attempts + 1
        val since = row.firstFailedAt ?: now
        // Many tries too: a clock that jumped ahead makes the first one look old.
        if (now - since >= MAX_FAILING_MS && attempts >= MIN_ATTEMPTS && OutboxGroup.of(row.kind) != OutboxGroup.Positions) {
            onGivenUp(row.serverId, row.kind)
            dao.delete(row.id)
            return null
        }
        val at = now + backoffMs(attempts)
        dao.reschedule(row.id, attempts, at, since)
        return at
    }

    private suspend fun run(
        handler: OutboxHandler,
        row: OutboxEntity,
    ): OutboxOutcome =
        try {
            handler.handle(row.payloadJson)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            OutboxOutcome.of(e)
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
    suspend fun clear() {
        dao.deleteAll()
        shortRounds = 0
        pausedUntil = 0
    }

    companion object {
        /** A month of listening for more than five hours a day, in pieces of a minute. */
        const val MAX_PER_KIND = 10_000

        /** How long the server may fail on a row (answering, not away) before it is given up, and in how many tries. */
        const val MAX_FAILING_MS = 30L * 24 * 60 * 60 * 1000
        const val MIN_ATTEMPTS = 20

        /** After so many failed rows a round ends. */
        const val MAX_FAILURES = 5
        private const val BASE_BACKOFF_MS = 15_000L
        private const val MAX_BACKOFF_MS = 15L * 60 * 1000

        /** 15 s after the first failure, doubling, at most 15 minutes. */
        fun backoffMs(attempts: Int): Long {
            val shift = (attempts - 1).coerceIn(0, 20)
            return minOf(MAX_BACKOFF_MS, BASE_BACKOFF_MS shl shift)
        }
    }
}
