package app.moreader.data.sync

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * The sync rounds of the whole app, one at a time. There are many reasons to sync and they come together: a network
 * that returns is a callback or two and a server that answers again, and the periodic job starts a process that syncs
 * by itself. Whoever asks while a round is going on waits for the next one, which is one round for all of them.
 *
 * A round runs in [scope]: a screen that asked for it and is gone does not stop it for the others.
 */
class SyncRuns(
    private val scope: CoroutineScope,
    private val clock: () -> Long = System::currentTimeMillis,
    private val round: suspend () -> SyncResult?,
) {
    private class Next(
        val answer: Deferred<SyncResult?>,
        /** Somebody asked who needs what is new since now. */
        var must: Boolean,
    )

    private val turn = Mutex()

    /** The round that has not begun; guarded by this object. */
    private var next: Next? = null

    /** The last round that went through and when it ended; only touched in [turn]. */
    private var done: SyncResult.Done? = null
    private var doneAt = 0L

    /** Sends and pulls what there is. */
    suspend fun now(): SyncResult? = join(must = true).await()

    /** [now], for a mere hint that there may be something new: a round that ended a moment ago will do. */
    suspend fun unlessJustDone(): SyncResult? = join(must = false).await()

    @Synchronized
    private fun join(must: Boolean): Deferred<SyncResult?> {
        next?.let {
            it.must = it.must || must
            return it.answer
        }
        val answer =
            scope.async {
                turn.withLock {
                    val needed = begin()
                    val recent = done?.takeIf { !needed && clock() - doneAt in 0 until RECENT_MS }
                    recent ?: round().also {
                        done = it as? SyncResult.Done
                        doneAt = clock()
                    }
                }
            }
        next = Next(answer, must)
        return answer
    }

    /** From here on whoever asks gets the round after this one. */
    @Synchronized
    private fun begin(): Boolean = next?.must.also { next = null } ?: true

    private companion object {
        const val RECENT_MS = 10_000L
    }
}
