package app.moreader.data.reading

import app.moreader.audio.ListeningPayload
import app.moreader.data.api.ApiException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ReadingRequestDto
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxHandler
import app.moreader.data.outbox.OutboxOutcome
import kotlinx.coroutines.CancellationException
import kotlinx.serialization.json.Json

/**
 * Reading time on its way to `POST /items/{id}/reading`, through the app-wide [Outbox] as listening time goes: stored
 * the moment it is cut, sent unchanged until the server answers, counted once by its `client_id`. A server that does not
 * know the route answers 404, and the chunk is dropped.
 */
class ReadingOutbox(
    private val outbox: Outbox,
    private val onQueued: () -> Unit = {},
) {
    suspend fun enqueue(
        serverId: Long,
        userId: Long,
        itemId: Long,
        chunk: ReadingChunk,
    ) {
        val payload =
            ListeningPayload(itemId, chunk.seconds, chunk.startedAt, chunk.clientId, reading = true, words = chunk.words)
        outbox.enqueue(serverId, userId, KIND, json.encodeToString(ListeningPayload.serializer(), payload))
        onQueued()
    }

    companion object {
        const val KIND = "reading"
        private val json = Json { ignoreUnknownKeys = true }

        /** Sends one `reading` row. [onUnauthorized]: the token was refused (the login ended). */
        fun handler(
            api: MoreaderApi,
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
                api.addReading(p.itemId, ReadingRequestDto(p.seconds.toLong(), p.clientId, p.startedAt, p.words?.toLong()))
                OutboxOutcome.Sent
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                if (e is ApiException && e.isUnauthorized) onUnauthorized()
                OutboxOutcome.of(e)
            }
        }
    }
}
