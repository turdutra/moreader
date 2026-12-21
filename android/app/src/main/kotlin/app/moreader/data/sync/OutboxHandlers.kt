package app.moreader.data.sync

import app.moreader.data.api.ApiException
import app.moreader.data.api.ApiJson
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.CreateAnnotationRequestDto
import app.moreader.data.api.CreateBookmarkRequestDto
import app.moreader.data.api.CreateCollectionRequestDto
import app.moreader.data.api.CreateReadRequestDto
import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.api.PutProgressResult
import app.moreader.data.api.ReviewRequestDto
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
 * - **Retry** (network, 5xx, 408, 429, a 401 of a login that just ended): the row stays and goes out again, unchanged.
 * - **Dropped** (any other 4xx): a retry cannot help; where the optimistic local change is now known to be wrong (a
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
) {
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
            OutboxKinds.COLLECTION_CREATE to
                op(CollectionCreateOp.serializer(), onRefused = { markCollectionDeleted(it.collectionId) }) { createCollection(it) },
            OutboxKinds.COLLECTION_UPDATE to
                op(
                    CollectionUpdateOp.serializer(),
                    needsServerId = { it.collectionId },
                ) { api.updateCollection(it.collectionId, it.fields) },
            OutboxKinds.COLLECTION_DELETE to
                op(CollectionIdOp.serializer(), missingIsDone = true, needsServerId = { it.collectionId }) {
                    api.deleteCollection(it.collectionId)
                },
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
                ) { api.addCollectionWorks(it.collectionId, it.workIds) },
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
        } catch (e: CancellationException) {
            throw e
        } catch (e: ApiException) {
            when {
                e.isUnauthorized -> {
                    onUnauthorized()
                    OutboxOutcome.Retry
                }

                e.status == 404 && missingIsDone -> {
                    OutboxOutcome.Sent
                }

                retryable(e.status) -> {
                    OutboxOutcome.Retry
                }

                else -> {
                    onRefused(payload)
                    OutboxOutcome.Dropped
                }
            }
        } catch (_: IOException) {
            OutboxOutcome.Retry
        } catch (_: BadResponseException) {
            OutboxOutcome.Retry
        }
    }

    private fun retryable(status: Int) = status !in 400..499 || status == 408 || status == 429

    // ---- the kinds that need more than one call ----

    private suspend fun putProgress(op: ProgressPutOp) {
        val body = PutProgressRequestDto(op.locator, op.percent, op.updatedAt, op.positionS)
        when (val result = api.putProgress(op.itemId, body)) {
            is PutProgressResult.Saved -> personal.mergeProgress(result.info.toEntity(serverId))

            // The server holds a newer position (another device): it replaces ours.
            is PutProgressResult.Stale -> personal.upsertProgress(result.current.toEntity(serverId))
        }
    }

    private suspend fun putReview(op: ReviewPutOp) {
        val saved = api.putReview(op.workId, ReviewRequestDto(op.body, op.ratingHalfStars))
        personal.mergeReview(saved.toEntity(serverId))
    }

    private suspend fun createRead(op: ReadCreateOp) {
        val made = api.createRead(op.workId, CreateReadRequestDto(op.status, op.startedOn, op.finishedOn, op.formatHint))
        personal.remapRead(serverId, op.readId, made.toEntity(serverId))
        outbox.remap(serverId, userId, OutboxKinds.READ_ID_FIELDS, op.readId, made.id)
    }

    private suspend fun updateRead(op: ReadUpdateOp) {
        personal.mergeRead(api.updateRead(op.readId, op.fields).toEntity(serverId))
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
        personal.remapCollection(serverId, op.collectionId, made.toEntity(serverId))
        outbox.remap(serverId, userId, OutboxKinds.COLLECTION_ID_FIELDS, op.collectionId, made.id)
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
