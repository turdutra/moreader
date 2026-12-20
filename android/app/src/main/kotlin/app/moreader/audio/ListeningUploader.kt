package app.moreader.audio

import app.moreader.data.api.ApiException
import app.moreader.data.api.ListeningRequestDto
import app.moreader.data.api.MoreaderApi
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.IOException

/** What the uploader needs of the API (so tests can script it). */
fun interface ListeningSink {
    suspend fun send(
        itemId: Long,
        chunk: ListeningChunk,
    )
}

fun MoreaderApi.listeningSink() =
    ListeningSink { itemId, chunk ->
        addListening(itemId, ListeningRequestDto(chunk.seconds.toLong(), chunk.clientId, chunk.startedAt))
    }

/**
 * Sends listening chunks in order. A chunk that fails with a network error or a 5xx stays queued and
 * is sent again, unchanged, so its `client_id` is the same and the server counts it once. A chunk the
 * server refuses for good (4xx other than 408 and 429) is dropped, because retrying cannot help.
 * The queue is in memory: a chunk is lost only if the process dies before the network comes back.
 */
class ListeningUploader(
    private val sink: ListeningSink,
    private val maxQueued: Int = 200,
) {
    private data class Queued(
        val itemId: Long,
        val chunk: ListeningChunk,
    )

    private val queue = ArrayDeque<Queued>()
    private val lock = Mutex()

    val pending: Int get() = queue.size

    fun enqueue(
        itemId: Long,
        chunk: ListeningChunk,
    ) {
        synchronized(queue) {
            queue.addLast(Queued(itemId, chunk))
            while (queue.size > maxQueued) queue.removeFirst()
        }
    }

    /** Sends what is queued, oldest first, until the queue is empty or a send fails. True when it drained. */
    suspend fun drain(): Boolean =
        lock.withLock {
            var drained = false
            while (!drained) {
                val next = synchronized(queue) { queue.firstOrNull() }
                if (next == null) {
                    drained = true
                } else {
                    when (send(next)) {
                        Outcome.Sent, Outcome.Dropped -> synchronized(queue) { queue.removeFirstOrNull() }
                        Outcome.Retry -> return@withLock false
                    }
                }
            }
            true
        }

    private enum class Outcome { Sent, Dropped, Retry }

    private suspend fun send(next: Queued): Outcome =
        try {
            sink.send(next.itemId, next.chunk)
            Outcome.Sent
        } catch (e: CancellationException) {
            throw e
        } catch (e: ApiException) {
            if (retryable(e.status)) Outcome.Retry else Outcome.Dropped
        } catch (_: IOException) {
            Outcome.Retry
        } catch (_: Exception) {
            // An unreadable answer to a chunk the server may have stored: keep it, the retry is idempotent.
            Outcome.Retry
        }

    private fun retryable(status: Int) = status !in 400..499 || status == 408 || status == 429
}
