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
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap

/**
 * Reading and listening positions, offline first (ADR 0015). A position is written to Room at once and sent right
 * away; when the server cannot be reached the send becomes a `progress_put` row of the outbox (one per item: only the
 * latest counts) which the background sender delivers. A `409` is the server's "I hold a newer one": its row replaces
 * ours and the caller is told ([PutProgressResult.Stale]).
 *
 * While somebody reads or listens the positions come through [keep], which stores each one but sends at most one a
 * minute (ADR 0032); [settle] sends the last one when they stop.
 */
class ProgressStore(
    private val api: MoreaderApi,
    private val personal: PersonalDao,
    private val writer: SyncWriter,
    private val rule: PositionRule,
    private val reachability: Reachability? = null,
    private val clock: () -> Long = System::currentTimeMillis,
    private val onUnauthorized: () -> Unit = {},
) {
    private val serverId get() = writer.serverId

    /** When each item's position was last sent (milliseconds). */
    private val sentAt = ConcurrentHashMap<Long, Long>()

    private val _saved = MutableStateFlow(0)

    /** Counts the positions the server has taken from here: its Continue row is another one after each. */
    val saved: StateFlow<Int> = _saved

    /** Whose row an item's position is: a book from the phone (ADR 0024) has its own, which is never sent. */
    private fun ownerOf(itemId: Long) = if (PhoneIds.isPhone(itemId)) PhoneIds.SERVER_ID else serverId

    /**
     * Stores [body] for [itemId] in Room at once, then sends it unless another device moved the position meanwhile
     * ([PositionRule]): then it waits, and [PutProgressResult.Stale] carries theirs for the question. Network trouble
     * is not an error: the row is queued before any request (a process killed mid-request loses nothing) and dropped
     * once the server has it. A 4xx other than 408/412/429 is thrown.
     */
    suspend fun put(
        itemId: Long,
        body: PutProgressRequestDto,
    ): PutProgressResult {
        store(itemId, body)
        return sendStored(itemId, body)
    }

    /**
     * [put] for a position that is one of many: stored and queued like any other, but the server is told at most once
     * in [SEND_EVERY_MS]. Every send is two requests, and one for each comic page or every 15 seconds of an audiobook
     * would keep a mobile radio from ever going back to sleep. What is held back goes with [settle], with whatever else
     * the outbox sends, or by itself a little later.
     */
    suspend fun keep(
        itemId: Long,
        body: PutProgressRequestDto,
    ): PutProgressResult {
        store(itemId, body)
        val since = clock() - (sentAt[itemId] ?: return sendStored(itemId, body))
        // A negative time: the clock was set back.
        if (since !in 0 until SEND_EVERY_MS) return sendStored(itemId, body)
        // The next position after the pause sends itself; this is for a reader who stays on one page.
        writer.wakeIn(SEND_EVERY_MS - since + SEND_SLACK_MS)
        return PutProgressResult.Saved(body.asRow(itemId))
    }

    /** The reader or the player paused or closed: sends the position that waits. Null when none does. */
    suspend fun settle(itemId: Long): PutProgressResult? {
        if (!unsent(itemId)) return null
        // While one waits, the stored row is that one: nothing from the server replaces it.
        val row = local(itemId) ?: return null
        return sendStored(itemId, PutProgressRequestDto(row.locator, row.percent, row.updatedAt, row.positionS))
    }

    /** The outbox has sent the waiting position of [itemId]. */
    fun onSent(itemId: Long) {
        sentAt[itemId] = clock()
        _saved.update { it + 1 }
    }

    private suspend fun store(
        itemId: Long,
        body: PutProgressRequestDto,
    ) {
        val row = body.asRow(itemId).toEntity(ownerOf(itemId))
        if (PhoneIds.isPhone(itemId)) {
            personal.upsertProgress(row)
        } else {
            // While one waits to be sent, the stored row is that one: [settle] and the next opening rely on it.
            writer.together(wake = false) {
                personal.upsertProgress(row)
                queue(itemId, body)
            }
        }
    }

    /**
     * What the server says about an item is stored, unless a position of this phone waits to be sent: that one is not
     * replaced behind the user's back, also when it was made while the answer was on its way.
     */
    private suspend fun merge(row: ProgressInfoDto) =
        writer.together(wake = false) {
            if (!writer.waiting(key(row.itemId))) personal.mergeProgress(row.toEntity(serverId))
        }

    private suspend fun sendStored(
        itemId: Long,
        body: PutProgressRequestDto,
    ): PutProgressResult {
        val local = body.asRow(itemId)
        if (PhoneIds.isPhone(itemId)) return PutProgressResult.Saved(local)
        sentAt[itemId] = clock()
        return try {
            val moved = rule.movedBy(rule.serverRow(itemId), local)
            if (moved != null) hold(moved) else send(itemId, body, body, again = true)
        } catch (e: CancellationException) {
            throw e
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            if (e.status in 400..499 && e.status != 408 && e.status != 429 && !e.isUnauthorized && !e.isRestored) {
                dropQueued(itemId, body) // refused for good
                throw e
            }
            later(local)
        } catch (_: IOException) {
            later(local)
        } catch (_: BadResponseException) {
            later(local)
        }
    }

    /** The queued row waits for the background sender. */
    private fun later(local: ProgressInfoDto): PutProgressResult {
        writer.wake()
        return PutProgressResult.Saved(local)
    }

    /** The queued row waits for the user's answer. */
    private fun hold(theirs: ProgressInfoDto): PutProgressResult {
        writer.wake()
        return PutProgressResult.Stale(theirs)
    }

    /** [queued] is the body the outbox row holds; [body] may be dated later. */
    private suspend fun send(
        itemId: Long,
        body: PutProgressRequestDto,
        queued: PutProgressRequestDto,
        again: Boolean,
    ): PutProgressResult =
        when (val result = api.putProgress(itemId, body)) {
            is PutProgressResult.Saved -> {
                rule.setBase(itemId, result.info)
                dropQueued(itemId, queued)
                merge(result.info)
                _saved.update { it + 1 }
                result
            }

            is PutProgressResult.Stale -> {
                val moved = rule.movedBy(result.current, body.asRow(itemId))
                when {
                    moved != null || !again -> {
                        hold(result.current)
                    }

                    // The background sender has sent a later one of this phone meanwhile: this one is old news.
                    !writer.waitingExactly(key(itemId), ProgressPutOp.serializer(), queued.asOp(itemId)) -> {
                        PutProgressResult.Saved(body.asRow(itemId))
                    }

                    // Newer by the clock but nothing new (ours, or the same place): ours goes after it.
                    else -> {
                        send(itemId, body.copy(updatedAt = maxOf(body.updatedAt, result.current.updatedAt)), queued, again = false)
                    }
                }
            }
        }

    private fun PutProgressRequestDto.asRow(itemId: Long) =
        ProgressInfoDto(itemId, locator, percent, updatedAt, changedAt = 0, deviceId = null, positionS = positionS)

    private suspend fun queue(
        itemId: Long,
        body: PutProgressRequestDto,
    ) = writer.queue(
        OutboxKinds.PROGRESS_PUT,
        ProgressPutOp.serializer(),
        body.asOp(itemId),
        dedupeKey = key(itemId),
        // Not yet: this call sends it. The sender is woken if it could not.
        wake = false,
    )

    /** Drops the row of [body], and only that one: a later position queued meanwhile stays. */
    private suspend fun dropQueued(
        itemId: Long,
        body: PutProgressRequestDto,
    ) = writer.dropExactly(key(itemId), ProgressPutOp.serializer(), body.asOp(itemId))

    private fun PutProgressRequestDto.asOp(itemId: Long) = ProgressPutOp(itemId, locator, percent, updatedAt, positionS)

    private fun key(itemId: Long) = "progress:$itemId"

    /**
     * Reading [itemId] begins from the stored row, which is returned. With nothing of ours waiting to be sent, a row
     * the server gave is what reading starts from; with no row, nothing is known of the server.
     */
    suspend fun startReading(itemId: Long): ProgressInfoDto? {
        val row = local(itemId)
        if (PhoneIds.isPhone(itemId) || writer.waiting(key(itemId))) return row
        if (row == null) {
            rule.setBase(itemId, null)
        } else if (row.changedAt > 0) {
            rule.setBase(itemId, row)
        }
        return row
    }

    /** Whether a position of this device for [itemId] has not reached the server. */
    suspend fun unsent(itemId: Long): Boolean = !PhoneIds.isPhone(itemId) && writer.waiting(key(itemId))

    /**
     * The answer to "another device is further": [jump] goes to [theirs] and forgets what waited; staying keeps the
     * place here, and what waited may go.
     */
    suspend fun answer(
        theirs: ProgressInfoDto,
        jump: Boolean,
    ) {
        rule.setBase(theirs.itemId, theirs)
        if (jump) {
            writer.together(wake = false) {
                personal.upsertProgress(theirs.toEntity(serverId))
                writer.drop(key(theirs.itemId))
            }
        } else {
            writer.wake()
        }
    }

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
            if (row != null) merge(row)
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
     * Another device's position past the one reading started from ([start]), once the server can be asked: a reader
     * that opened from the local row learns of it whenever the answer can be had. Null when there is none. Cancel it
     * with the screen.
     */
    suspend fun movedElsewhere(
        itemId: Long,
        start: ProgressInfoDto?,
    ): ProgressInfoDto? {
        if (PhoneIds.isPhone(itemId)) return null
        var attempt = 0
        while (true) {
            val seen = reachability?.recoveries?.value ?: 0
            try {
                val theirs = api.progress(itemId)
                val moved = rule.movedBy(theirs, start)
                if (moved == null && theirs != null) merge(theirs)
                return moved
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiException) {
                if (e.isUnauthorized) onUnauthorized()
                return null
            } catch (_: IOException) {
                // unreachable: ask again
            } catch (_: BadResponseException) {
                // likewise
            }
            val back = (reachability ?: return null).awaitRetry(seen, attempt)
            attempt = if (back) 0 else attempt + 1
        }
    }

    /** The local row only (no network). */
    suspend fun local(itemId: Long): ProgressInfoDto? = personal.progress(ownerOf(itemId), itemId)?.toDto()

    fun observe(itemId: Long): Flow<ProgressInfoDto?> = personal.observeProgress(ownerOf(itemId), itemId).map { it?.toDto() }

    private companion object {
        const val SEND_EVERY_MS = 60_000L

        /** Longer than the pause between two positions of an audiobook, so that those send themselves. */
        const val SEND_SLACK_MS = 30_000L
    }
}
