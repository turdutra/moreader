package app.moreader.audio

import app.moreader.data.api.ApiException
import app.moreader.data.api.ListeningRequestDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxHandler
import app.moreader.data.outbox.OutboxOutcome
import kotlinx.coroutines.CancellationException
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.io.IOException

/** What the outbox needs of the API for listening time (so tests can script it). */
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

/** The payload of one `listening` row of the outbox: the chunk and the book it belongs to. */
@Serializable
internal data class ListeningPayload(
    @SerialName("item_id") val itemId: Long,
    val seconds: Int,
    @SerialName("started_at") val startedAt: Long,
    @SerialName("client_id") val clientId: String,
)

/**
 * Listening time on its way to `POST /items/{id}/listening`, through the app-wide [Outbox]: a chunk is stored
 * (in Room) the moment it is cut, so it survives going offline, closing the player, opening another book and
 * the process dying, and is sent again, unchanged, until the server answers. The `client_id` stays the same
 * on every retry, so the server counts a chunk once. A chunk the server refuses for good (4xx other than
 * 408 and 429) is dropped, because retrying cannot help.
 */
class ListeningOutbox(
    private val outbox: Outbox,
    /** Called after a chunk was stored: wakes the background sender. */
    private val onQueued: () -> Unit = {},
) {
    suspend fun enqueue(
        serverId: Long,
        userId: Long,
        itemId: Long,
        chunk: ListeningChunk,
    ) {
        val payload = ListeningPayload(itemId, chunk.seconds, chunk.startedAt, chunk.clientId)
        outbox.enqueue(serverId, userId, KIND, json.encodeToString(ListeningPayload.serializer(), payload))
        onQueued()
    }

    companion object {
        const val KIND = "listening"
        private val json = Json { ignoreUnknownKeys = true }

        /** Sends one `listening` row through [sink]. [onUnauthorized]: the token was refused (the login ended). */
        fun handler(
            sink: ListeningSink,
            onUnauthorized: () -> Unit = {},
        ) = OutboxHandler { raw ->
            val p =
                try {
                    json.decodeFromString(ListeningPayload.serializer(), raw)
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    return@OutboxHandler OutboxOutcome.Dropped // unreadable: no retry can fix it
                }
            try {
                sink.send(p.itemId, ListeningChunk(p.seconds, p.startedAt, p.clientId))
                OutboxOutcome.Sent
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiException) {
                when {
                    e.isUnauthorized -> {
                        onUnauthorized()
                        OutboxOutcome.Retry
                    }

                    retryable(e.status) -> {
                        OutboxOutcome.Retry
                    }

                    else -> {
                        OutboxOutcome.Dropped
                    }
                }
            } catch (_: IOException) {
                OutboxOutcome.Retry
            } catch (_: Exception) {
                // An unreadable answer to a chunk the server may have stored: keep it, the retry is idempotent.
                OutboxOutcome.Retry
            }
        }

        private fun retryable(status: Int) = status !in 400..499 || status == 408 || status == 429
    }
}
