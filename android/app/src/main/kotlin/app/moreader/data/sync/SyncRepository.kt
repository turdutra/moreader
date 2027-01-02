package app.moreader.data.sync

import androidx.room.withTransaction
import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.ChangesInfoDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.ClippingEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.SyncStateEntity
import app.moreader.data.outbox.OutboxGroup
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.IOException

/** What a sync round did. */
sealed interface SyncResult {
    /** [rows] changes were applied; [resynced]: the server asked for everything to be fetched again. */
    data class Done(
        val rows: Int,
        val resynced: Boolean,
        /** Outbox rows of this login that are still waiting. */
        val outboxWaiting: Int,
    ) : SyncResult

    /** The server could not be reached; nothing changed. */
    data object Offline : SyncResult

    /** The token was refused or the server answered something unusable. */
    data class Failed(
        val error: Throwable,
    ) : SyncResult
}

/**
 * Pulls the server's changes into Room (ADR 0015): `GET /me/changes?since=` (reviews, reads, folders, hidden works,
 * bookmarks, clippings, with tombstones) and `GET /progress?since=`, each with its own cursor, the `server_time` of its last
 * answer. Rules:
 *
 * - The outbox goes first, so what this device wrote is on the server before its rows come back.
 * - Every row is merged by `updated_at`, last write wins ([app.moreader.data.db.PersonalDao]): a server row older than
 *   the local one (a change not sent yet) is ignored, a tombstone is a row with `deleted = true`. The margin the server
 *   leaves before `server_time` makes rows arrive twice; merging them is harmless.
 * - `resync: true` (an admin changed what this user may see): everything cached from the server is dropped (works,
 *   folders, hidden, bookmarks, reads, reviews, positions, the cursors) and fetched again from the start;
 *   [afterResync] then checks that the downloaded items are still allowed (a 404 removes them). The outbox stays.
 * - `restored` (the server's database is an older copy, ADR 0038): the same, but what only this phone has is kept first
 *   ([LostChanges]), and nothing stays under an id that may be another book's.
 */
class SyncRepository(
    private val api: MoreaderApi,
    private val db: MoreaderDatabase,
    private val serverId: Long,
    private val userId: Long,
    /** Sends the outbox; returns how many rows still wait. */
    private val flushOutbox: suspend () -> Int = { 0 },
    private val afterResync: suspend () -> Unit = {},
    /** Before a resync drops what is stored: deleted books still have their positions and marks here (ADR 0030). */
    private val beforeResync: suspend () -> Unit = {},
    private val onUnauthorized: () -> Unit = {},
    private val clock: () -> Long = System::currentTimeMillis,
    /** Where the account's settings in the feed go (ADR 0025). */
    private val settings: AccountSettingsRepository? = null,
    /** Whether the login this is for is still signed in: an answer that comes after it ended is not stored. */
    private val current: () -> Boolean = { true },
    /** What a server restored from an older copy does not have (ADR 0038); null: it is told nothing. */
    private val lost: LostChanges? = null,
    /** Lets go of what this phone has under the ids after `known`; returns the items whose place and marks went along. */
    private val leaveItemsAfter: suspend (known: Long) -> Set<Long> = { emptySet() },
    /** The server's revision of the hidden comic pages (ADR 0039 slice 13): downloads take their lists again. */
    private val onHiddenPages: suspend (Long) -> Unit = {},
    /** Whether a book with an id after `known` is open: what is read there would be saved under it. */
    private val isOpenAfter: (known: Long) -> Boolean = { false },
) {
    private val personal = db.personal()
    private val mutex = Mutex()

    suspend fun sync(): SyncResult =
        mutex.withLock {
            try {
                val waiting = flushOutbox()
                val librariesBefore = db.visibility().hiddenLibraries(serverId)
                val settingsBefore = settings?.snapshot()
                var state = personal.syncState(serverId, userId) ?: SyncStateEntity(serverId, userId, 0, 0, 0)
                var changes = api.changes(state.changesSince)
                var resynced = false
                if (!current()) return@withLock SignedOutMeanwhile
                val restored = changes.restored.takeIf { lost != null }
                var kept = emptySet<Long>()
                if (restored != null) {
                    // The server takes nothing from here until this is dealt with, and the next sync asks again.
                    if (isOpenAfter(restored.knownItem)) return@withLock SyncResult.Done(0, resynced = false, waiting)
                    kept = leaveItemsAfter(restored.knownItem)
                    // This answer is complete already.
                    state = SyncStateEntity(serverId, userId, 0, 0, 0)
                    resynced = true
                } else if (changes.resync) {
                    // Fetch it all again; a `resync` on that answer is not asked for again (nothing is older than 0).
                    // What is here stays until it has all arrived: a server that is away in the middle leaves no gap.
                    beforeResync()
                    state = SyncStateEntity(serverId, userId, 0, 0, 0)
                    changes = api.changes(0)
                    resynced = true
                }
                val progress = api.progressSince(state.progressSince)
                var rows = 0
                var signedIn = true
                db.withTransaction {
                    // Asked in here: a sign-out that begins now wipes after this transaction.
                    signedIn = current()
                    if (!signedIn) return@withTransaction
                    val aside = restored?.let { lost?.setAside(it, kept) }
                    if (resynced) wipeServerData()
                    rows += apply(changes)
                    applyLibraries(changes, librariesBefore)
                    // A position that waits to be sent (or for the user's answer) is not replaced behind their back.
                    val waitingRows = db.outbox().all(serverId, userId)
                    val unsent = waitingRows.mapNotNullTo(HashSet()) { it.dedupeKey }
                    for (p in progress.progress) {
                        if ("progress:${p.itemId}" !in unsent && personal.mergeProgress(p.toEntity(serverId))) rows++
                    }
                    if (aside != null) lost?.compare(aside, progress.progress)
                    personal.upsertSyncState(
                        SyncStateEntity(serverId, userId, changes.serverTime, progress.serverTime, clock()),
                    )
                    // A deletion that has not reached the server must not be forgotten here before it does.
                    if (waitingRows.all { OutboxGroup.of(it.kind) in WITHOUT_TOMBSTONES }) {
                        personal.purgeTombstones(clock() / 1000 - TOMBSTONE_KEEP_SECONDS)
                    }
                }
                if (!signedIn) return@withLock SignedOutMeanwhile
                changes.settings?.let { server -> settingsBefore?.let { settings?.receive(server, it) } }
                if (resynced) afterResync()
                changes.hiddenPagesRevision?.let { onHiddenPages(it) }
                lost?.deliver()
                SyncResult.Done(rows, resynced, waiting)
            } catch (e: CancellationException) {
                throw e
            } catch (e: IOException) {
                SyncResult.Offline
            } catch (e: ApiException) {
                if (e.isUnauthorized) onUnauthorized()
                SyncResult.Failed(e)
            } catch (e: Exception) {
                SyncResult.Failed(e)
            }
        }

    /**
     * The feed's list of unticked libraries replaces ours, unless a choice made here has not reached the server (still
     * in the outbox, or made while the answer was on its way).
     */
    private suspend fun applyLibraries(
        changes: ChangesInfoDto,
        before: List<Long>,
    ) {
        val theirs = changes.hiddenLibraries ?: return
        val waiting = db.outbox().all(serverId, userId).any { it.kind == OutboxKinds.LIBRARIES_PUT }
        if (waiting || db.visibility().hiddenLibraries(serverId) != before) return
        db.visibility().replaceHiddenLibraries(serverId, theirs)
    }

    /** Drops what was cached from the server for this login: mirrors, cursors and the library cache. The outbox stays. */
    private suspend fun wipeServerData() {
        db.withTransaction {
            val unsent = unsentClippings()
            val positions = unsentPositions()
            val bases = positions.mapNotNull { db.journal().cache(serverId, "base:${it.itemId}") }
            personal.wipeMirrors(serverId)
            db.library().wipeServer(serverId)
            db.visibility().wipeCache(serverId)
            db.journal().deleteSeriesCache(serverId)
            unsent.forEach { db.journal().upsertClipping(it) }
            positions.forEach { personal.upsertProgress(it) }
            bases.forEach { db.journal().upsertCache(it) }
        }
    }

    /** The positions still waiting in the outbox, and the rows they were read from: a resync must not lose them. */
    private suspend fun unsentPositions() =
        db
            .outbox()
            .all(serverId, userId)
            .filter { it.kind == OutboxKinds.PROGRESS_PUT }
            .mapNotNull { row -> row.dedupeKey?.removePrefix("progress:")?.toLongOrNull() }
            .mapNotNull { personal.progress(serverId, it) }

    /** The clippings whose creation is still waiting in the outbox: the server cannot give them back yet. */
    private suspend fun unsentClippings(): List<ClippingEntity> =
        db
            .outbox()
            .all(serverId, userId)
            .filter { it.kind == OutboxKinds.CLIPPING_CREATE }
            .mapNotNull { row ->
                val op = runCatching { ApiJson.decodeFromString(ClippingCreateOp.serializer(), row.payloadJson) }.getOrNull()
                op?.let { db.journal().clipping(serverId, it.id) }
            }

    /** Merges one answer of the changes feed; returns how many rows changed something. */
    internal suspend fun apply(changes: ChangesInfoDto): Int {
        var n = 0
        for (r in changes.reviews) if (personal.mergeReview(r.toEntity(serverId))) n++
        for (r in changes.reads) if (personal.mergeRead(r.toEntity(serverId))) n++
        for (c in changes.collections) if (personal.mergeCollection(c.toEntity(serverId))) n++
        for (w in changes.collectionWorks) if (personal.mergeCollectionWork(w.toEntity(serverId))) n++
        for (h in changes.hiddenWorks) if (personal.mergeHidden(h.toEntity(serverId))) n++
        for (a in changes.annotations) if (personal.mergeAnnotation(a.toEntity(serverId))) n++
        for (c in changes.clippings) if (db.journal().mergeClipping(c.toEntity(serverId))) n++
        return n
    }

    companion object {
        private val SignedOutMeanwhile = SyncResult.Failed(IllegalStateException("signed out during the sync"))

        private val WITHOUT_TOMBSTONES = setOf(OutboxGroup.Positions, OutboxGroup.Listening, OutboxGroup.Settings)

        /** Tombstones are kept this long, and until what waits in the outbox has gone out. */
        const val TOMBSTONE_KEEP_SECONDS = 35L * 24 * 60 * 60
    }
}
