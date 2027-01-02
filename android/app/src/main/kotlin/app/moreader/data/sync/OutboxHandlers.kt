package app.moreader.data.sync

import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.CreateAnnotationRequestDto
import app.moreader.data.api.CreateBookmarkRequestDto
import app.moreader.data.api.CreateClippingRequestDto
import app.moreader.data.api.CreateCollectionRequestDto
import app.moreader.data.api.CreateReadRequestDto
import app.moreader.data.api.CreateWordRequestDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.PastReadRequestDto
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.api.PutProgressResult
import app.moreader.data.api.ReviewRequestDto
import app.moreader.data.db.JournalDao
import app.moreader.data.db.PersonalDao
import app.moreader.data.db.VisibilityDao
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxHandler
import app.moreader.data.outbox.OutboxOutcome
import kotlinx.coroutines.CancellationException
import kotlinx.serialization.KSerializer
import java.io.IOException

/**
 * Sends the rows of the outbox (ADR 0015) and keeps the local mirrors in step with the answers:
 *
 * - **Sent**: the server took it; its answer (new id, its `updated_at`) is merged into Room. A created folder or
 *   read gets its real id here: the local row, the rows that hang under it and the waiting outbox rows that name the
 *   temporary id all switch to it.
 * - Failed, no answer, or the server takes nothing now ([OutboxOutcome.of]): the row stays and goes out again, unchanged.
 * - **Dropped** (a 4xx other than 401, 408 and 429): a retry cannot help; where the optimistic local change is now known to be wrong (a
 *   hidden work the server cannot find) it is taken back. A 404 on a deletion counts as done.
 * - A progress `409` is not a failure: the server holds a newer position, which replaces the local one.
 */
class OutboxHandlers(
    private val api: MoreaderApi,
    private val personal: PersonalDao,
    private val visibility: VisibilityDao,
    private val outbox: Outbox,
    private val serverId: Long,
    private val userId: Long,
    private val onUnauthorized: () -> Unit = {},
    private val clock: () -> Long = { System.currentTimeMillis() / 1000 },
    /** The server took (or refused) the user's library choice: lists are loaded again. */
    private val onLibrariesSent: suspend () -> Unit = {},
    /** Clippings of the Journal (ADR 0023). */
    private val journal: JournalDao? = null,
    /** The server took a batch of hidden or unhidden works: its lists are other ones now. */
    private val onHiddenSent: () -> Unit = {},
    /** A folder made offline got its id from the server. */
    private val onFolderCreated: suspend (temporary: Long, real: Long) -> Unit = { _, _ -> },
    /** The server took the waiting position of an item. */
    private val onProgressSent: (itemId: Long) -> Unit = {},
    private val transaction: Transaction = { it() },
) {
    private val rule = journal?.let { PositionRule(api, it, serverId) }

    fun all(): Map<String, OutboxHandler> =
        mapOf(
            OutboxKinds.PROGRESS_PUT to op(ProgressPutOp.serializer()) { putProgress(it) },
            OutboxKinds.REVIEW_PUT to op(ReviewPutOp.serializer()) { putReview(it) },
            OutboxKinds.REVIEW_DELETE to op(WorkOp.serializer(), missingIsDone = true) { api.deleteReview(it.workId) },
            OutboxKinds.READ_CREATE to
                op(ReadCreateOp.serializer(), onRefused = { markReadDeleted(it.readId) }) { createRead(it) },
            OutboxKinds.READ_UPDATE to op(ReadUpdateOp.serializer(), needsServerId = { it.readId }) { updateRead(it) },
            OutboxKinds.READ_DELETE to
                op(ReadDeleteOp.serializer(), missingIsDone = true, needsServerId = { it.readId }) { api.deleteRead(it.readId) },
            OutboxKinds.HIDDEN_ADD to
                op(WorkOp.serializer(), onRefused = { revertHidden(it.workId) }) { api.hideWorks(listOf(it.workId)) },
            OutboxKinds.HIDDEN_REMOVE to op(WorkOp.serializer(), missingIsDone = true) { api.unhideWork(it.workId) },
            OutboxKinds.HIDDEN_ADD_BATCH to
                op(WorksOp.serializer()) {
                    hideBatch(it.workIds)
                    onHiddenSent()
                },
            OutboxKinds.HIDDEN_REMOVE_BATCH to
                op(WorksOp.serializer()) {
                    showBatch(it.workIds)
                    onHiddenSent()
                },
            OutboxKinds.COLLECTION_CREATE to
                op(CollectionCreateOp.serializer(), onRefused = { markCollectionDeleted(it.collectionId) }) { createCollection(it) },
            OutboxKinds.COLLECTION_UPDATE to
                op(
                    CollectionUpdateOp.serializer(),
                    needsServerId = { it.collectionId },
                ) { api.updateCollection(it.collectionId, it.fields) },
            OutboxKinds.COLLECTION_DELETE to
                op(
                    CollectionIdOp.serializer(),
                    missingIsDone = true,
                    needsServerId = { it.collectionId },
                    // A shelf that could not be deleted is there again; a folder is left to the next sync.
                    onRefused = { if (it.keepInside) restoreShelf(it.collectionId) },
                ) { deleteCollection(it) },
            OutboxKinds.COLLECTION_MOVE to
                op(CollectionMoveOp.serializer(), needsServerId = { it.collectionId }) { api.moveCollection(it.collectionId, it.parentId) },
            OutboxKinds.COLLECTION_ORDER to
                op(
                    CollectionWorksOp.serializer(),
                    needsServerId = { it.collectionId },
                ) { api.setCollectionOrder(it.collectionId, it.workIds) },
            OutboxKinds.COLLECTION_WORKS_ADD to
                op(
                    CollectionWorksOp.serializer(),
                    needsServerId = { it.collectionId },
                    onRefused = { revertCollectionWorks(it.collectionId, it.workIds) },
                ) { addWorksBatch(it.collectionId, it.workIds) },
            OutboxKinds.COLLECTION_WORKS_REMOVE to
                op(CollectionWorkRemoveOp.serializer(), missingIsDone = true, needsServerId = { it.collectionId }) {
                    api.removeCollectionWork(it.collectionId, it.workId)
                },
            OutboxKinds.LIBRARIES_PUT to
                op(LibrariesPutOp.serializer(), onRefused = { restoreLibraries() }) {
                    api.setMyLibraries(it.hiddenLibraryIds)
                    onLibrariesSent()
                },
            // Refused: the next sync brings the server's settings back.
            OutboxKinds.SETTINGS_PATCH to op(SettingsPatchOp.serializer()) { api.updateSettings(it.fields) },
            OutboxKinds.BOOKMARK_CREATE to
                op(BookmarkCreateOp.serializer(), onRefused = { markAnnotationDeleted(it.id) }) { createBookmark(it) },
            OutboxKinds.BOOKMARK_UPDATE to op(BookmarkUpdateOp.serializer()) { api.updateBookmark(it.id, it.fields) },
            OutboxKinds.BOOKMARK_DELETE to op(BookmarkIdOp.serializer(), missingIsDone = true) { api.deleteBookmark(it.id) },
            OutboxKinds.ANNOTATION_CREATE to
                op(AnnotationCreateOp.serializer(), onRefused = { markAnnotationDeleted(it.id) }) { createAnnotation(it) },
            OutboxKinds.ANNOTATION_UPDATE to
                op(AnnotationUpdateOp.serializer()) { personal.mergeAnnotation(api.updateAnnotation(it.id, it.fields).toEntity(serverId)) },
            OutboxKinds.ANNOTATION_DELETE to op(AnnotationIdOp.serializer(), missingIsDone = true) { api.deleteAnnotation(it.id) },
            OutboxKinds.CLIPPING_CREATE to
                op(ClippingCreateOp.serializer(), onRefused = { markClippingDeleted(it.id) }) { createClipping(it) },
            OutboxKinds.CLIPPING_UPDATE to
                op(ClippingUpdateOp.serializer(), missingIsDone = true) {
                    val saved = api.updateClipping(it.id, it.fields)
                    journal?.mergeClipping(saved.toEntity(serverId))
                },
            OutboxKinds.CLIPPING_DELETE to op(ClippingIdOp.serializer(), missingIsDone = true) { api.deleteClipping(it.id) },
            OutboxKinds.WORD_CREATE to op(WordCreateOp.serializer()) { createWord(it) },
            OutboxKinds.WORD_UPDATE to op(WordUpdateOp.serializer(), missingIsDone = true) { api.updateWord(it.id, it.known) },
            OutboxKinds.WORD_DELETE to op(WordIdOp.serializer(), missingIsDone = true) { api.deleteWord(it.id) },
            OutboxKinds.JOURNAL_REVIEW to
                op(JournalReviewOp.serializer(), onRefused = { markReadDeleted(it.readId) }) { createPastRead(it) },
            OutboxKinds.READING_GOAL_PUT to
                op(ReadingGoalOp.serializer(), missingIsDone = true) { api.putReadingGoal(it.year, it.books) },
        )

    private fun <T> op(
        serializer: KSerializer<T>,
        /** A 404 on this request means what it wanted is already so (a deletion). */
        missingIsDone: Boolean = false,
        /** The id (positive once the server knows it) the request is about: a temporary one means its creation failed. */
        needsServerId: (T) -> Long = { 1L },
        /** The server refused for good: undo the optimistic local change. */
        onRefused: suspend (T) -> Unit = {},
        block: suspend (T) -> Unit,
    ) = OutboxHandler { raw ->
        val payload =
            try {
                ApiJson.decodeFromString(serializer, raw)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                return@OutboxHandler OutboxOutcome.Dropped // unreadable: no retry can fix it
            }
        if (needsServerId(payload) <= 0) return@OutboxHandler OutboxOutcome.Dropped
        try {
            block(payload)
            OutboxOutcome.Sent
        } catch (_: HeldForTheUser) {
            OutboxOutcome.Held
        } catch (e: CancellationException) {
            throw e
        } catch (e: ApiException) {
            if (e.status == 404 && missingIsDone) return@OutboxHandler OutboxOutcome.Sent
            if (e.isUnauthorized) onUnauthorized()
            OutboxOutcome.of(e).also { if (it == OutboxOutcome.Dropped) onRefused(payload) }
        }
    }

    // ---- the kinds that need more than one call ----

    /** Waits, with the app closed too, when another device moved the position: the next opening asks. */
    private suspend fun putProgress(op: ProgressPutOp) {
        val rule = rule ?: return
        var body = PutProgressRequestDto(op.locator, op.percent, op.updatedAt, op.positionS)
        val mine = ProgressInfoDto(op.itemId, op.locator, op.percent, op.updatedAt, 0, null, op.positionS)
        if (rule.movedBy(rule.serverRow(op.itemId), mine) != null) throw HeldForTheUser()
        var result = api.putProgress(op.itemId, body)
        if (result is PutProgressResult.Stale && !stillWaits(op) && rule.writtenHere(result.current)) {
            // This device saved a later one meanwhile: the queued one is old news. (One that still waits is the latest of
            // this device, whatever the times say: the clock was set back in between. It goes after the server's.)
            rule.setBase(op.itemId, result.current)
            merge(op, result.current)
            return
        }
        if (result is PutProgressResult.Stale && rule.movedBy(result.current, mine) == null) {
            body = body.copy(updatedAt = maxOf(body.updatedAt, result.current.updatedAt))
            result = api.putProgress(op.itemId, body)
        }
        when (result) {
            is PutProgressResult.Saved -> {
                merge(op, result.info)
                rule.setBase(op.itemId, result.info)
                onProgressSent(op.itemId)
            }

            is PutProgressResult.Stale -> {
                throw HeldForTheUser()
            }
        }
    }

    private fun progressKey(op: ProgressPutOp) = "progress:${op.itemId}"

    /** Whether [op] is what the outbox holds for its item: no later position replaced it, and none was sent. */
    private suspend fun stillWaits(op: ProgressPutOp): Boolean =
        outbox.payload(serverId, userId, progressKey(op)) == ApiJson.encodeToString(ProgressPutOp.serializer(), op)

    /** The server's row, unless a later position of this phone than [op] waits: that one is not replaced. */
    private suspend fun merge(
        op: ProgressPutOp,
        row: ProgressInfoDto,
    ) = transaction {
        val waiting = outbox.payload(serverId, userId, progressKey(op))
        if (waiting == null || stillWaits(op)) personal.mergeProgress(row.toEntity(serverId))
    }

    private class HeldForTheUser : Exception()

    // ---- batches: one refused id must not keep the others out (the server answers 404 for the whole request) ----

    /** Sends [ids] in order, halving a refused part until the refused ids stand alone. */
    private suspend fun splitting(
        ids: List<Long>,
        refused: suspend (Long) -> Unit,
        send: suspend (List<Long>) -> Unit,
    ) {
        if (ids.isEmpty()) return
        try {
            send(ids)
        } catch (e: ApiException) {
            if (e.status != 404) throw e
            if (ids.size == 1) {
                refused(ids.single())
            } else {
                splitting(ids.subList(0, ids.size / 2), refused, send)
                splitting(ids.subList(ids.size / 2, ids.size), refused, send)
            }
        }
    }

    private suspend fun hideBatch(ids: List<Long>) =
        ids.chunked(OutboxKinds.BATCH_SIZE).forEach { part -> splitting(part, ::revertHidden) { api.hideWorks(it) } }

    private suspend fun showBatch(ids: List<Long>) {
        for (part in ids.chunked(OutboxKinds.BATCH_SIZE)) {
            try {
                api.showWorks(part)
            } catch (e: ApiException) {
                // A server without the route answers 405 (or 404): one at a time, a gone one counts as done.
                if (e.status != 404 && e.status != 405) throw e
                for (id in part) {
                    try {
                        api.unhideWork(id)
                    } catch (one: ApiException) {
                        if (one.status != 404) throw one
                    }
                }
            }
        }
    }

    /** As [hideBatch]; a folder that is gone refuses everything at once instead of id by id. */
    private suspend fun addWorksBatch(
        collectionId: Long,
        ids: List<Long>,
    ) {
        for (part in ids.chunked(OutboxKinds.BATCH_SIZE)) {
            try {
                api.addCollectionWorks(collectionId, part)
            } catch (e: ApiException) {
                if (e.status != 404 || part.size == 1) throw e
                try {
                    api.collectionWorks(collectionId, 1, 0)
                } catch (probe: ApiException) {
                    // Only "gone" refuses the add; a busy or failing server is asked again later.
                    throw if (probe.status == 404) e else probe
                }
                splitting(part, { revertCollectionWorks(collectionId, listOf(it)) }) { api.addCollectionWorks(collectionId, it) }
            }
        }
    }

    private suspend fun putReview(op: ReviewPutOp) {
        val saved = api.putReview(op.workId, ReviewRequestDto(op.body, op.ratingHalfStars))
        personal.mergeReview(saved.toEntity(serverId))
    }

    private suspend fun createRead(op: ReadCreateOp) {
        val made = api.createRead(op.workId, CreateReadRequestDto(op.status, op.startedOn, op.finishedOn, op.formatHint))
        // Together: a waiting change that kept the temporary id would be dropped as one of a read that was never made.
        transaction {
            personal.remapRead(serverId, op.readId, made.toEntity(serverId))
            outbox.remap(serverId, userId, OutboxKinds.READ_ID_FIELDS, op.readId, made.id)
        }
    }

    private suspend fun updateRead(op: ReadUpdateOp) {
        personal.mergeRead(api.updateRead(op.readId, op.fields).toEntity(serverId))
    }

    /**
     * The server deletes a folder with everything inside it. A shelf's inner folders are shelves of their own, so they
     * are moved to the top first, as the server lists them now (another device may have put one there). A move that
     * fails or is refused throws, and the delete is never sent.
     */
    private suspend fun deleteCollection(op: CollectionIdOp) {
        if (op.keepInside) {
            for (inner in api.collections().filter { it.mine && it.parentId == op.collectionId }) {
                try {
                    api.moveCollection(inner.id, null)
                } catch (e: ApiException) {
                    // Gone meanwhile: nothing of it to keep.
                    if (e.status != 404) throw e
                }
            }
        }
        api.deleteCollection(op.collectionId)
    }

    /** As it was before it was deleted here; an older time lets whatever the server says replace it. */
    private suspend fun restoreShelf(id: Long) {
        personal.collection(serverId, id)?.let { personal.upsertCollection(it.copy(deleted = false, updatedAt = 0)) }
    }

    private suspend fun createCollection(op: CollectionCreateOp) {
        val made =
            api.createCollection(
                CreateCollectionRequestDto(
                    name = op.name,
                    description = op.description,
                    filter = op.filter,
                    kind = op.kind,
                    ordered = op.ordered,
                    parentId = op.parentId,
                    visibility = op.visibility,
                ),
            )
        transaction {
            personal.remapCollection(serverId, op.collectionId, made.toEntity(serverId))
            outbox.remap(serverId, userId, OutboxKinds.COLLECTION_ID_FIELDS, op.collectionId, made.id)
            // Still inside: a change of the folder waits for this transaction, and then finds it by either id.
            onFolderCreated(op.collectionId, made.id)
        }
    }

    private suspend fun createBookmark(op: BookmarkCreateOp) {
        val locator =
            kotlinx.serialization.json.JsonObject(
                mapOf(
                    "type" to kotlinx.serialization.json.JsonPrimitive("comic"),
                    "page" to kotlinx.serialization.json.JsonPrimitive(op.page),
                    "pages" to kotlinx.serialization.json.JsonPrimitive(op.pages),
                ),
            )
        val made = api.createBookmark(op.itemId, CreateBookmarkRequestDto(color = op.color, id = op.id, locator = locator, note = op.note))
        personal.mergeAnnotation(made.toEntity(serverId))
    }

    private suspend fun createAnnotation(op: AnnotationCreateOp) {
        val made = api.createAnnotation(op.itemId, CreateAnnotationRequestDto(op.id, op.kind, op.locator, op.color, op.note))
        personal.mergeAnnotation(made.toEntity(serverId))
    }

    /** The word is worth keeping without its book: a server that does not know the item (or an old one) gets it bare. */
    private suspend fun createWord(op: WordCreateOp) {
        val body = CreateWordRequestDto(op.id, op.word, op.language, op.sentence, op.itemId, op.locator)
        try {
            api.createWord(body)
        } catch (e: ApiException) {
            if (e.status != 404 || op.itemId == null) throw e
            api.createWord(body.copy(itemId = null, locator = null))
        }
    }

    private suspend fun createClipping(op: ClippingCreateOp) {
        var body =
            CreateClippingRequestDto(
                kind = op.kind,
                id = op.id,
                note = op.note,
                locator = op.locator,
                pageIndex = op.pageIndex,
                rect = op.rect,
                positionS = op.positionS,
                spanS = op.spanS,
                sourceHighlightId = op.sourceHighlightId,
            )
        val made =
            try {
                api.createClipping(op.itemId, body)
            } catch (e: ApiException) {
                when {
                    // The highlight it was copied from never reached the server: the quote stands on its own.
                    e.status == 400 && body.sourceHighlightId != null -> {
                        body = body.copy(sourceHighlightId = null)
                        api.createClipping(op.itemId, body)
                    }

                    // The item is there but the route is not: a server older than the Journal. Keep it for later.
                    e.status == 404 && exists { api.item(op.itemId) } -> {
                        throw BadResponseException("the server has no clippings yet", e)
                    }

                    else -> {
                        throw e
                    }
                }
            }
        journal?.mergeClipping(made.toEntity(serverId))
    }

    private suspend fun createPastRead(op: JournalReviewOp) {
        val made =
            try {
                api.createPastReadReview(
                    op.workId,
                    PastReadRequestDto(op.body, op.ratingHalfStars, op.year, op.month),
                )
            } catch (e: ApiException) {
                // A read appeared meanwhile (`409 read_exists`), or the server is older than the Journal: the review
                // itself is what the user wrote, and it goes by the route both know. The local read is dropped; the
                // server's own comes with the next pull.
                if (e.status == 409 || (e.status == 404 && exists { api.work(op.workId) })) {
                    personal.mergeReview(api.putReview(op.workId, ReviewRequestDto(op.body, op.ratingHalfStars)).toEntity(serverId))
                    personal.deleteRead(serverId, op.readId)
                    return
                }
                throw e
            }
        transaction {
            personal.remapRead(serverId, op.readId, made.read.toEntity(serverId))
            outbox.remap(serverId, userId, OutboxKinds.READ_ID_FIELDS, op.readId, made.read.id)
            personal.mergeReview(made.review.toEntity(serverId))
        }
    }

    private suspend fun exists(call: suspend () -> Any?): Boolean =
        try {
            call()
            true
        } catch (_: ApiException) {
            false
        }

    private suspend fun markClippingDeleted(id: String) {
        val dao = journal ?: return
        dao.clipping(serverId, id)?.let { dao.upsertClipping(it.copy(deleted = true, updatedAt = clock())) }
    }

    // ---- taking back what the server refused ----

    private suspend fun revertHidden(workId: Long) {
        personal.hidden(serverId, workId)?.let { personal.upsertHidden(it.copy(deleted = true, updatedAt = clock())) }
    }

    /** A library that is gone or no longer allowed: what the server has replaces the choice. */
    private suspend fun restoreLibraries() {
        try {
            visibility.replaceHiddenLibraries(serverId, api.myLibraries().hiddenLibraryIds)
            onLibrariesSent()
        } catch (_: IOException) {
            // the next pull brings it
        } catch (_: ApiException) {
            // the next pull brings it
        }
    }

    private suspend fun markReadDeleted(id: Long) {
        personal.read(serverId, id)?.let { personal.upsertRead(it.copy(deleted = true, updatedAt = clock())) }
    }

    private suspend fun markCollectionDeleted(id: Long) {
        personal.collection(serverId, id)?.let { personal.upsertCollection(it.copy(deleted = true, updatedAt = clock())) }
    }

    private suspend fun revertCollectionWorks(
        collectionId: Long,
        workIds: List<Long>,
    ) {
        for (workId in workIds) {
            personal.collectionWork(serverId, collectionId, workId)?.let {
                personal.upsertCollectionWork(it.copy(deleted = true, updatedAt = clock()))
            }
        }
    }

    private suspend fun markAnnotationDeleted(id: String) {
        personal.annotation(serverId, id)?.let { personal.upsertAnnotation(it.copy(deleted = true, updatedAt = clock())) }
    }
}
