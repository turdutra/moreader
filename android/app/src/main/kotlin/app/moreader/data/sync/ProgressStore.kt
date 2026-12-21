package app.moreader.data.sync

import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.api.PutProgressResult
import app.moreader.data.db.PersonalDao
import app.moreader.data.net.Reachability
import app.moreader.data.phone.PhoneIds
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import java.io.IOException

/**
 * Reading and listening positions, offline first (ADR 0015). A position is written to Room at once and sent right
 * away; when the server cannot be reached the send becomes a `progress_put` row of the outbox (one per item: only the
 * latest counts) which the background sender delivers. A `409` is the server's "I hold a newer one": its row replaces
 * ours and the caller is told ([PutProgressResult.Stale]).
 */
class ProgressStore(
    private val api: MoreaderApi,
    private val personal: PersonalDao,
    private val writer: SyncWriter,
    private val reachability: Reachability? = null,
    private val onUnauthorized: () -> Unit = {},
) {
    private val serverId get() = writer.serverId

    /** Whose row an item's position is: a book from the phone (ADR 0024) has its own, which is never sent. */
    private fun ownerOf(itemId: Long) = if (PhoneIds.isPhone(itemId)) PhoneIds.SERVER_ID else serverId

    /** Stores [body] for [itemId]. Network trouble is not an error here: it is queued. A 4xx other than 408/429 is thrown. */
    suspend fun put(
        itemId: Long,
        body: PutProgressRequestDto,
    ): PutProgressResult {
        val local =
            ProgressInfoDto(itemId, body.locator, body.percent, body.updatedAt, changedAt = 0, deviceId = null, positionS = body.positionS)
        personal.upsertProgress(local.toEntity(ownerOf(itemId)))
        if (PhoneIds.isPhone(itemId)) return PutProgressResult.Saved(local)
        return try {
            when (val result = api.putProgress(itemId, body)) {
                is PutProgressResult.Saved -> {
                    personal.mergeProgress(result.info.toEntity(serverId))
                    result
                }

                is PutProgressResult.Stale -> {
                    personal.upsertProgress(result.current.toEntity(serverId))
                    result
                }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            if (e.status in 400..499 && e.status != 408 && e.status != 429 && !e.isUnauthorized) throw e
            queue(itemId, body)
            PutProgressResult.Saved(local)
        } catch (_: IOException) {
            queue(itemId, body)
            PutProgressResult.Saved(local)
        } catch (_: BadResponseException) {
            queue(itemId, body)
            PutProgressResult.Saved(local)
        }
    }

    private suspend fun queue(
        itemId: Long,
        body: PutProgressRequestDto,
    ) = writer.queue(
        OutboxKinds.PROGRESS_PUT,
        ProgressPutOp.serializer(),
        ProgressPutOp(itemId, body.locator, body.percent, body.updatedAt, body.positionS),
        dedupeKey = "progress:$itemId",
    )

    /**
     * The saved position of an item, or null. Asks the server when it can (so another device's position shows) and
     * keeps whichever of the server's and the local row is newer; when the server cannot be reached, or answers
     * anything odd, it is the local row. Screens that must not wait use [local] and then [fromServer].
     */
    suspend fun get(itemId: Long): ProgressInfoDto? {
        if (PhoneIds.isPhone(itemId)) return local(itemId)
        ask(itemId)
        return local(itemId)
    }

    /** What the server says about [itemId], merged into Room; null when it could not say. */
    private suspend fun ask(itemId: Long): Answer? =
        try {
            val row = api.progress(itemId)
            row?.let { personal.mergeProgress(it.toEntity(serverId)) }
            Answer(row)
        } catch (e: CancellationException) {
            throw e
        } catch (e: ApiException) {
            if (e.isUnauthorized) {
                onUnauthorized()
                throw e
            }
            null // any other refusal (a 404 for an item that is gone): the position we have
        } catch (_: IOException) {
            null
        } catch (_: BadResponseException) {
            null // not "no position": the answer could not be read
        }

    private class Answer(
        val row: ProgressInfoDto?,
    )

    /**
     * The server's own position of [itemId] (null: it has none), waiting for the server to be reachable: a reader
     * that opened from the local row learns of another device's position whenever the answer can be had. Cancel it
     * with the screen. Returns null as well when it can never be had (signed out).
     */
    suspend fun fromServer(itemId: Long): ProgressInfoDto? {
        if (PhoneIds.isPhone(itemId)) return null
        while (true) {
            val seen = reachability?.recoveries?.value
            val answer =
                try {
                    ask(itemId)
                } catch (_: ApiException) {
                    return null
                }
            if (answer != null) return answer.row
            val back = reachability?.recoveries ?: return null
            back.first { it != seen }
        }
    }

    /** The local row only (no network). */
    suspend fun local(itemId: Long): ProgressInfoDto? = personal.progress(ownerOf(itemId), itemId)?.toDto()

    fun observe(itemId: Long): Flow<ProgressInfoDto?> = personal.observeProgress(ownerOf(itemId), itemId).map { it?.toDto() }
}
