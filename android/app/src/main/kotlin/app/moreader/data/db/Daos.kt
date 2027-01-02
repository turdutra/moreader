package app.moreader.data.db

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.Query
import androidx.room.RawQuery
import androidx.room.Transaction
import androidx.room.Upsert
import androidx.sqlite.db.SupportSQLiteQuery
import kotlinx.coroutines.flow.Flow

data class DetailTagsRow(
    val workId: Long,
    val tagsJson: String,
    val cachedAt: Long,
)

@Dao
abstract class ServerDao {
    @Query("SELECT * FROM servers WHERE id = :id")
    abstract suspend fun byId(id: Long): ServerEntity?

    @Query("SELECT * FROM servers WHERE url = :url")
    abstract suspend fun byUrl(url: String): ServerEntity?

    @Query("SELECT * FROM servers ORDER BY lastUsedAt DESC LIMIT 1")
    abstract suspend fun lastUsed(): ServerEntity?

    @Query("SELECT url FROM servers WHERE allowCleartext = 1")
    abstract suspend fun cleartextUrls(): List<String>

    @Insert(onConflict = OnConflictStrategy.ABORT)
    abstract suspend fun insert(server: ServerEntity): Long

    @Query(
        "UPDATE servers SET name = :name, version = :version, allowCleartext = allowCleartext OR :allowCleartext, " +
            "lastUsedAt = :now WHERE id = :id",
    )
    abstract suspend fun update(
        id: Long,
        name: String,
        version: String,
        allowCleartext: Boolean,
        now: Long,
    )

    /** Adds the server, or refreshes its name and version; a confirmed cleartext host stays confirmed. */
    @Transaction
    open suspend fun save(
        url: String,
        name: String,
        version: String,
        allowCleartext: Boolean,
        now: Long,
    ): Long {
        val existing = byUrl(url)
        if (existing == null) {
            return insert(ServerEntity(0, url, name, version, allowCleartext, now, now))
        }
        update(existing.id, name, version, allowCleartext, now)
        return existing.id
    }
}

@Dao
interface SessionDao {
    @Query("SELECT * FROM sessions ORDER BY signedInAt DESC LIMIT 1")
    suspend fun current(): SessionEntity?

    @Upsert
    suspend fun upsert(session: SessionEntity)

    @Query("DELETE FROM sessions")
    suspend fun deleteAll()
}

@Dao
abstract class LibraryDao {
    /** Of these works, the cached ones whose libraries are known. */
    @Query("SELECT id FROM works WHERE serverId = :serverId AND id IN (:ids) AND libraryIds != ''")
    abstract suspend fun worksWithLibraries(
        serverId: Long,
        ids: List<Long>,
    ): List<Long>

    @Upsert
    abstract suspend fun putWorks(works: List<WorkEntity>)

    /** For the offline order of the series: when a book of each was last added and read. */
    @Query(
        "SELECT seriesId, MAX(addedAt) AS addedAt, MAX(lastReadAt) AS lastReadAt FROM works " +
            "WHERE serverId = :serverId AND seriesId IS NOT NULL GROUP BY seriesId",
    )
    abstract suspend fun seriesDates(serverId: Long): List<SeriesDates>

    @Query("SELECT COUNT(*) FROM works WHERE serverId = :serverId AND genres IS NULL")
    abstract fun observeUnchecked(serverId: Long): Flow<Int>

    @Query("UPDATE works SET genres = '' WHERE serverId = :serverId AND genres IS NULL")
    abstract suspend fun markChecked(serverId: Long)

    /** The genres column of every cached work that has any. */
    @Query("SELECT genres FROM works WHERE serverId = :serverId AND genres IS NOT NULL AND genres != ''")
    abstract fun observeGenres(serverId: Long): Flow<List<String>>

    @Query("SELECT DISTINCT language FROM works WHERE serverId = :serverId AND language IS NOT NULL AND language != '' ORDER BY language")
    abstract fun observeLanguages(serverId: Long): Flow<List<String>>

    @Query("SELECT EXISTS(SELECT 1 FROM work_details WHERE serverId = :serverId AND canIdentify = 1)")
    abstract fun observeMayIdentify(serverId: Long): Flow<Boolean>

    /**
     * What an answer does not say is kept from before: a book's details give no dates or filing name, and an older
     * server no genres at all. A book that is as it was is not written: every write to this table runs all the queries
     * over it again, and a list that is only looked at mostly changes nothing.
     */
    @Transaction
    open suspend fun upsertWorks(works: List<WorkEntity>) {
        val known =
            works
                .groupBy({ it.serverId }, { it.id })
                .flatMap { (serverId, ids) -> ids.distinct().chunked(QUERY_PART).flatMap { worksByIds(serverId, it) } }
                .associateBy { it.serverId to it.id }
        val changed =
            works.mapNotNull { new ->
                val old = known[new.serverId to new.id] ?: return@mapNotNull new
                val merged = new.copy(
                    genres = new.genres ?: old.genres,
                    language = if (new.genres == null) new.language ?: old.language else new.language,
                    addedAt = new.addedAt ?: old.addedAt,
                    lastReadAt = new.lastReadAt ?: old.lastReadAt,
                    publishedYear = new.publishedYear ?: old.publishedYear,
                    authorSort = new.authorSort ?: old.authorSort.takeIf { new.contributorsJson == old.contributorsJson },
                )
                merged.takeIf { it != old.copy(cachedAt = it.cachedAt) }
            }
        if (changed.isNotEmpty()) putWorks(changed)
    }

    /** In no order; at most [QUERY_PART] ids. */
    @Query("SELECT * FROM works WHERE serverId = :serverId AND id IN (:ids)")
    abstract suspend fun worksByIds(
        serverId: Long,
        ids: List<Long>,
    ): List<WorkEntity>

    @Query("SELECT EXISTS(SELECT 1 FROM works WHERE serverId = :serverId)")
    abstract suspend fun hasWorks(serverId: Long): Boolean

    /** The caller builds the SQL (see [app.moreader.data.repo.WorkQueries]): search words and kind vary. */
    @RawQuery
    abstract suspend fun rawWorks(query: SupportSQLiteQuery): List<WorkEntity>

    /** [rawWorks] without the columns a list is not filtered or sorted by (see [app.moreader.data.repo.WorkQueries]). */
    @RawQuery
    abstract suspend fun rawWorkKeys(query: SupportSQLiteQuery): List<WorkKeys>

    @Query("SELECT * FROM works WHERE serverId = :serverId AND id = :id")
    abstract fun observeWork(
        serverId: Long,
        id: Long,
    ): Flow<WorkEntity?>

    @Query("SELECT * FROM work_details WHERE serverId = :serverId AND workId = :workId")
    abstract fun observeDetail(
        serverId: Long,
        workId: Long,
    ): Flow<WorkDetailEntity?>

    /** Every series of the stored books with its name, for the offline search. */
    @Query("SELECT DISTINCT seriesId AS id, seriesName AS name FROM works WHERE serverId = :serverId AND seriesId IS NOT NULL")
    abstract suspend fun seriesNames(serverId: Long): List<SeriesNameRow>

    /** How many books of each of [seriesIds] are stored; one with none is not listed. */
    @Query("SELECT seriesId AS id, COUNT(*) AS books FROM works WHERE serverId = :serverId AND seriesId IN (:seriesIds) GROUP BY seriesId")
    abstract suspend fun seriesSizes(
        serverId: Long,
        seriesIds: List<Long>,
    ): List<SeriesSizeRow>

    @Query("SELECT * FROM items WHERE serverId = :serverId AND workId IN (:workIds)")
    abstract suspend fun itemsOfWorks(
        serverId: Long,
        workIds: List<Long>,
    ): List<ItemEntity>

    /** Of [workIds], those that are cached, with their series. */
    @Query("SELECT id AS workId, seriesId FROM works WHERE serverId = :serverId AND id IN (:workIds)")
    abstract suspend fun seriesOfWorks(
        serverId: Long,
        workIds: List<Long>,
    ): List<WorkSeriesRow>

    @Query("SELECT * FROM items WHERE serverId = :serverId AND id IN (:itemIds)")
    abstract fun observeItemsById(
        serverId: Long,
        itemIds: List<Long>,
    ): Flow<List<ItemEntity>>

    @Query(
        "SELECT * FROM works WHERE serverId = :serverId AND id IN (SELECT workId FROM items WHERE serverId = :serverId AND id IN (:itemIds))",
    )
    abstract fun observeWorksOfItems(
        serverId: Long,
        itemIds: List<Long>,
    ): Flow<List<WorkEntity>>

    @Query("SELECT DISTINCT workId FROM items WHERE serverId = :serverId AND id IN (:itemIds)")
    abstract suspend fun worksOfItems(
        serverId: Long,
        itemIds: List<Long>,
    ): List<Long>

    @Query("SELECT * FROM items WHERE serverId = :serverId AND workId = :workId ORDER BY id")
    abstract fun observeItems(
        serverId: Long,
        workId: Long,
    ): Flow<List<ItemEntity>>

    @Query("SELECT * FROM works WHERE serverId = :serverId AND id = :id")
    abstract suspend fun work(
        serverId: Long,
        id: Long,
    ): WorkEntity?

    @Query("SELECT * FROM items WHERE serverId = :serverId AND id = :id")
    abstract suspend fun item(
        serverId: Long,
        id: Long,
    ): ItemEntity?

    @Query("SELECT * FROM work_details WHERE serverId = :serverId AND workId = :workId")
    abstract suspend fun detail(
        serverId: Long,
        workId: Long,
    ): WorkDetailEntity?

    /** The book of an item of the Continue row. */
    @Query("SELECT workId FROM continue_entries WHERE serverId = :serverId AND itemId = :itemId")
    abstract suspend fun continueWork(
        serverId: Long,
        itemId: Long,
    ): Long?

    @Query("SELECT * FROM works WHERE serverId = :serverId AND id IN (:ids)")
    abstract fun observeWorksByIds(
        serverId: Long,
        ids: List<Long>,
    ): Flow<List<WorkEntity>>

    @Upsert
    abstract suspend fun upsertDetail(detail: WorkDetailEntity)

    @Upsert
    abstract suspend fun upsertItems(items: List<ItemEntity>)

    @Query("DELETE FROM items WHERE serverId = :serverId AND workId = :workId")
    abstract suspend fun deleteItemsOf(
        serverId: Long,
        workId: Long,
    )

    @Query("DELETE FROM works WHERE serverId = :serverId AND id = :workId")
    abstract suspend fun deleteWork(
        serverId: Long,
        workId: Long,
    )

    @Query("DELETE FROM work_details WHERE serverId = :serverId AND workId = :workId")
    abstract suspend fun deleteDetail(
        serverId: Long,
        workId: Long,
    )

    @Query("DELETE FROM continue_entries WHERE serverId = :serverId AND workId = :workId")
    abstract suspend fun deleteContinueOf(
        serverId: Long,
        workId: Long,
    )

    /** Everything cached about one book. */
    @Transaction
    open suspend fun forgetWork(
        serverId: Long,
        workId: Long,
    ) {
        deleteWork(serverId, workId)
        deleteDetail(serverId, workId)
        deleteItemsOf(serverId, workId)
        deleteContinueOf(serverId, workId)
    }

    @Query("DELETE FROM items WHERE serverId = :serverId AND id = :itemId")
    abstract suspend fun deleteItem(
        serverId: Long,
        itemId: Long,
    )

    @Query("DELETE FROM continue_entries WHERE serverId = :serverId AND itemId = :itemId")
    abstract suspend fun deleteContinueItem(
        serverId: Long,
        itemId: Long,
    )

    @Query("SELECT id FROM items WHERE serverId = :serverId AND workId = :workId")
    abstract suspend fun itemIdsOf(
        serverId: Long,
        workId: Long,
    ): List<Long>

    @Query("SELECT id FROM items WHERE serverId = :serverId AND workId IN (:workIds)")
    abstract suspend fun itemIdsOfWorks(
        serverId: Long,
        workIds: List<Long>,
    ): List<Long>

    /** An item the server deleted leaves what is stored, and its book with it when it was the last (ADR 0030). */
    @Transaction
    open suspend fun forgetItem(
        serverId: Long,
        itemId: Long,
        workId: Long?,
    ) {
        val work = item(serverId, itemId)?.workId ?: workId
        deleteItem(serverId, itemId)
        deleteContinueItem(serverId, itemId)
        if (work != null && itemIdsOf(serverId, work).isEmpty()) forgetWork(serverId, work)
    }

    /** The other books of a book's series whose detail is kept here. */
    @Query(
        "SELECT w.id FROM works w JOIN work_details d ON d.serverId = w.serverId AND d.workId = w.id " +
            "WHERE w.serverId = :serverId AND w.id <> :workId " +
            "AND w.seriesId = (SELECT seriesId FROM works WHERE serverId = :serverId AND id = :workId)",
    )
    abstract suspend fun keptVolumesBeside(
        serverId: Long,
        workId: Long,
    ): List<Long>

    /** Saves a work with its detail and replaces its items (an item may have been removed). */
    @Transaction
    open suspend fun saveWorkDetail(
        work: WorkEntity,
        detail: WorkDetailEntity,
        items: List<ItemEntity>,
    ) {
        upsertWorks(listOf(work))
        upsertDetail(detail)
        deleteItemsOf(work.serverId, work.id)
        upsertItems(items)
    }

    @Query("SELECT * FROM continue_entries WHERE serverId = :serverId ORDER BY ord")
    abstract fun observeContinue(serverId: Long): Flow<List<ContinueEntity>>

    @Upsert
    abstract suspend fun upsertContinue(entries: List<ContinueEntity>)

    @Query("DELETE FROM continue_entries WHERE serverId = :serverId")
    abstract suspend fun deleteContinue(serverId: Long)

    @Transaction
    open suspend fun replaceContinue(
        serverId: Long,
        entries: List<ContinueEntity>,
    ) {
        deleteContinue(serverId)
        upsertContinue(entries)
    }

    @Query("DELETE FROM works WHERE serverId = :serverId")
    abstract suspend fun deleteWorks(serverId: Long)

    @Query("DELETE FROM work_details WHERE serverId = :serverId")
    abstract suspend fun deleteDetails(serverId: Long)

    @Query("DELETE FROM items WHERE serverId = :serverId")
    abstract suspend fun deleteItems(serverId: Long)

    /** Everything cached for one server (sign-out). */
    @Transaction
    open suspend fun wipeServer(serverId: Long) {
        deleteWorks(serverId)
        deleteDetails(serverId)
        deleteItems(serverId)
        deleteContinue(serverId)
    }

    companion object {
        /** SQLite takes at most 999 values in one query on older Androids. */
        const val QUERY_PART = 500
    }
}

@Dao
abstract class OutboxDao {
    @Insert
    abstract suspend fun insert(row: OutboxEntity): Long

    /** Queues [row] in place of the one it replaces. One transaction: cut short in between, the older one still waits. */
    @Transaction
    open suspend fun put(
        row: OutboxEntity,
        keep: Int,
    ) {
        row.dedupeKey?.let { deleteByDedupe(row.serverId, row.userId, it) }
        insert(row)
        trim(row.kind, keep)
    }

    @Query("SELECT payload_json FROM outbox WHERE server_id = :serverId AND user_id = :userId AND dedupe_key = :dedupeKey LIMIT 1")
    abstract suspend fun waiting(
        serverId: Long,
        userId: Long,
        dedupeKey: String,
    ): String?

    /** How many changes of these kinds still wait, for as long as it is watched. */
    @Query("SELECT COUNT(*) FROM outbox WHERE server_id = :serverId AND user_id = :userId AND kind IN (:kinds)")
    abstract fun observeWaitingKind(
        serverId: Long,
        userId: Long,
        kinds: Set<String>,
    ): Flow<Int>

    @Query("SELECT EXISTS(SELECT 1 FROM outbox WHERE server_id = :serverId AND user_id = :userId AND kind IN (:kinds))")
    abstract suspend fun waitingKind(
        serverId: Long,
        userId: Long,
        kinds: Set<String>,
    ): Boolean

    /** The rows of one login, oldest first, after [afterId]: the drain walks them in order (backoff is the caller's rule). */
    @Query("SELECT * FROM outbox WHERE server_id = :serverId AND user_id = :userId AND id > :afterId ORDER BY id LIMIT :limit")
    abstract suspend fun rows(
        serverId: Long,
        userId: Long,
        afterId: Long,
        limit: Int,
    ): List<OutboxEntity>

    /** The rows of one login that may be sent at [now] (the backoff is over), oldest first. [now] = Long.MAX_VALUE ignores the backoff. */
    @Query(
        "SELECT * FROM outbox WHERE server_id = :serverId AND user_id = :userId AND next_attempt_at <= :now " +
            "AND id > :afterId ORDER BY id LIMIT :limit",
    )
    abstract suspend fun due(
        serverId: Long,
        userId: Long,
        now: Long,
        afterId: Long,
        limit: Int,
    ): List<OutboxEntity>

    /** Rows of a login that a newer one with the same [dedupeKey] replaces. */
    @Query("DELETE FROM outbox WHERE server_id = :serverId AND user_id = :userId AND dedupe_key = :dedupeKey")
    abstract suspend fun deleteByDedupe(
        serverId: Long,
        userId: Long,
        dedupeKey: String,
    )

    @Query("UPDATE outbox SET payload_json = :payload WHERE id = :id")
    abstract suspend fun updatePayload(
        id: Long,
        payload: String,
    )

    @Query("SELECT * FROM outbox WHERE server_id = :serverId AND user_id = :userId ORDER BY id")
    abstract suspend fun all(
        serverId: Long,
        userId: Long,
    ): List<OutboxEntity>

    @Query("DELETE FROM outbox WHERE id = :id")
    abstract suspend fun delete(id: Long)

    @Query("UPDATE outbox SET attempts = :attempts, next_attempt_at = :nextAttemptAt, first_failed_at = :firstFailedAt WHERE id = :id")
    abstract suspend fun reschedule(
        id: Long,
        attempts: Int,
        nextAttemptAt: Long,
        firstFailedAt: Long?,
    )

    @Query("SELECT COUNT(*) FROM outbox WHERE server_id = :serverId")
    abstract suspend fun count(serverId: Long): Int

    @Query("SELECT COUNT(*) FROM outbox")
    abstract suspend fun countAll(): Int

    /** Keeps the newest [keep] rows of [kind] (a phone offline for weeks must not grow the table without end). */
    @Query(
        "DELETE FROM outbox WHERE kind = :kind AND id NOT IN " +
            "(SELECT id FROM outbox WHERE kind = :kind ORDER BY id DESC LIMIT :keep)",
    )
    abstract suspend fun trim(
        kind: String,
        keep: Int,
    )

    @Query(
        "DELETE FROM outbox WHERE server_id = :serverId AND user_id = :userId AND dedupe_key = :dedupeKey " +
            "AND payload_json = :payloadJson",
    )
    abstract suspend fun deleteExactly(
        serverId: Long,
        userId: Long,
        dedupeKey: String,
        payloadJson: String,
    )

    /** Sign-out and a revoked session: what was not sent is not sent with another account's token later. */
    @Query("DELETE FROM outbox")
    abstract suspend fun deleteAll()
}

/**
 * The mirrors of the user's own data (ADR 0015). Merges are last-write-wins by `updatedAt`. A row that is as it was is not
 * written: the server's answers overlap by a few seconds, and every write runs all the queries over its table again.
 */
@Dao
abstract class PersonalDao {
    // ---- progress ----
    @Query("SELECT * FROM progress WHERE serverId = :serverId AND itemId = :itemId")
    abstract suspend fun progress(
        serverId: Long,
        itemId: Long,
    ): ProgressEntity?

    @Query("SELECT itemId FROM progress WHERE serverId = :serverId")
    abstract fun observePositionedItems(serverId: Long): Flow<List<Long>>

    @Query("SELECT * FROM progress WHERE serverId = :serverId AND itemId = :itemId")
    abstract fun observeProgress(
        serverId: Long,
        itemId: Long,
    ): Flow<ProgressEntity?>

    @Upsert
    abstract suspend fun upsertProgress(row: ProgressEntity)

    /** A row from the server: kept unless the local one is newer (a position that has not been sent yet). */
    @Transaction
    open suspend fun mergeProgress(row: ProgressEntity): Boolean {
        val current = progress(row.serverId, row.itemId)
        if (current != null && (current == row || current.updatedAt > row.updatedAt)) return false
        upsertProgress(row)
        return true
    }

    // ---- reads ----
    @Query("SELECT * FROM reads WHERE serverId = :serverId AND workId = :workId AND deleted = 0 ORDER BY updatedAt DESC, id DESC")
    abstract fun observeReads(
        serverId: Long,
        workId: Long,
    ): Flow<List<ReadEntity>>

    /** Every read, removed ones too: the filter needs to know whether the device has a say on a book's status. */
    @Query("SELECT * FROM reads WHERE serverId = :serverId")
    abstract suspend fun allReadsWithRemoved(serverId: Long): List<ReadEntity>

    @Query("SELECT * FROM reads WHERE serverId = :serverId")
    abstract fun observeReadsWithRemoved(serverId: Long): Flow<List<ReadEntity>>

    /** Every read of the server's signed-in user (the Downloads screen: which books are finished). */
    @Query("SELECT * FROM reads WHERE serverId = :serverId AND deleted = 0")
    abstract fun observeAllReads(serverId: Long): Flow<List<ReadEntity>>

    @Query("SELECT * FROM reads WHERE serverId = :serverId AND id = :id")
    abstract suspend fun read(
        serverId: Long,
        id: Long,
    ): ReadEntity?

    @Query("SELECT * FROM reads WHERE serverId = :serverId AND workId = :workId AND deleted = 0 ORDER BY updatedAt DESC, id DESC")
    abstract suspend fun readsOf(
        serverId: Long,
        workId: Long,
    ): List<ReadEntity>

    @Query("SELECT MIN(id) FROM reads WHERE serverId = :serverId")
    abstract suspend fun minReadId(serverId: Long): Long?

    @Upsert
    abstract suspend fun upsertRead(row: ReadEntity)

    @Query("DELETE FROM reads WHERE serverId = :serverId AND id = :id")
    abstract suspend fun deleteRead(
        serverId: Long,
        id: Long,
    )

    @Query("UPDATE reads SET id = :newId WHERE serverId = :serverId AND id = :oldId")
    abstract suspend fun renameRead(
        serverId: Long,
        oldId: Long,
        newId: Long,
    )

    @Transaction
    open suspend fun mergeRead(row: ReadEntity): Boolean {
        val current = read(row.serverId, row.id)
        if (current != null && (current == row || current.updatedAt > row.updatedAt)) return false
        upsertRead(row)
        return true
    }

    /** The server gave a read made offline its real id: the local row (and what refers to it) takes it over. */
    @Transaction
    open suspend fun remapRead(
        serverId: Long,
        oldId: Long,
        real: ReadEntity,
    ) {
        deleteRead(serverId, oldId)
        mergeRead(real)
    }

    // ---- reviews ----
    @Query("SELECT * FROM reviews WHERE serverId = :serverId AND workId = :workId")
    abstract fun observeReview(
        serverId: Long,
        workId: Long,
    ): Flow<ReviewEntity?>

    @Query("SELECT * FROM reviews WHERE serverId = :serverId AND workId = :workId")
    abstract suspend fun review(
        serverId: Long,
        workId: Long,
    ): ReviewEntity?

    @Upsert
    abstract suspend fun upsertReview(row: ReviewEntity)

    @Transaction
    open suspend fun mergeReview(row: ReviewEntity): Boolean {
        val current = review(row.serverId, row.workId)
        if (current != null && (current == row || current.updatedAt > row.updatedAt)) return false
        upsertReview(row)
        return true
    }

    // ---- hidden works ----
    @Query("SELECT workId FROM hidden_works WHERE serverId = :serverId AND deleted = 0")
    abstract fun observeHiddenIds(serverId: Long): Flow<List<Long>>

    @Query("SELECT workId FROM hidden_works WHERE serverId = :serverId AND deleted = 0")
    abstract suspend fun hiddenIds(serverId: Long): List<Long>

    @Query("SELECT * FROM hidden_works WHERE serverId = :serverId AND workId = :workId")
    abstract suspend fun hidden(
        serverId: Long,
        workId: Long,
    ): HiddenWorkEntity?

    @Upsert
    abstract suspend fun upsertHidden(row: HiddenWorkEntity)

    /** Every row, the unhidden ones too. */
    @Query("SELECT * FROM hidden_works WHERE serverId = :serverId")
    abstract suspend fun hiddenRows(serverId: Long): List<HiddenWorkEntity>

    @Upsert
    abstract suspend fun upsertHiddenRows(rows: List<HiddenWorkEntity>)

    @Query(
        "SELECT DISTINCT seriesId FROM works WHERE serverId = :serverId AND seriesId IS NOT NULL AND id IN " +
            "(SELECT workId FROM hidden_works WHERE serverId = :serverId AND deleted = 0)",
    )
    abstract fun observeSeriesWithHidden(serverId: Long): Flow<List<Long>>

    @Query(
        "SELECT DISTINCT seriesId FROM works WHERE serverId = :serverId AND seriesId IS NOT NULL AND id NOT IN " +
            "(SELECT workId FROM hidden_works WHERE serverId = :serverId AND deleted = 0)",
    )
    abstract fun observeSeriesWithVisible(serverId: Long): Flow<List<Long>>

    @Transaction
    open suspend fun mergeHidden(row: HiddenWorkEntity): Boolean {
        val current = hidden(row.serverId, row.workId)
        if (current != null && (current == row || current.updatedAt > row.updatedAt)) return false
        upsertHidden(row)
        return true
    }

    // ---- folders ----
    @Query("SELECT * FROM collections WHERE serverId = :serverId AND deleted = 0 ORDER BY position, name COLLATE NOCASE, id")
    abstract fun observeCollections(serverId: Long): Flow<List<CollectionEntity>>

    @Query("SELECT * FROM collections WHERE serverId = :serverId AND deleted = 0")
    abstract suspend fun collections(serverId: Long): List<CollectionEntity>

    @Query("SELECT * FROM collections WHERE serverId = :serverId AND id = :id")
    abstract suspend fun collection(
        serverId: Long,
        id: Long,
    ): CollectionEntity?

    @Query("SELECT MIN(id) FROM collections WHERE serverId = :serverId")
    abstract suspend fun minCollectionId(serverId: Long): Long?

    @Upsert
    abstract suspend fun upsertCollection(row: CollectionEntity)

    @Transaction
    open suspend fun mergeCollection(row: CollectionEntity): Boolean {
        val current = collection(row.serverId, row.id)
        if (current != null && (current == row || current.updatedAt > row.updatedAt)) return false
        upsertCollection(row)
        return true
    }

    @Query(
        "SELECT * FROM collection_works WHERE serverId = :serverId AND collectionId = :collectionId AND deleted = 0 ORDER BY position, addedAt, workId",
    )
    abstract fun observeCollectionWorks(
        serverId: Long,
        collectionId: Long,
    ): Flow<List<CollectionWorkEntity>>

    @Query(
        "SELECT * FROM collection_works WHERE serverId = :serverId AND collectionId = :collectionId AND deleted = 0 ORDER BY position, addedAt, workId",
    )
    abstract suspend fun collectionWorks(
        serverId: Long,
        collectionId: Long,
    ): List<CollectionWorkEntity>

    /** Every membership (the Library's Folders view counts what its chips leave in each folder). */
    @Query("SELECT * FROM collection_works WHERE serverId = :serverId AND deleted = 0")
    abstract fun observeAllCollectionWorks(serverId: Long): Flow<List<CollectionWorkEntity>>

    @Query("SELECT collectionId FROM collection_works WHERE serverId = :serverId AND workId = :workId AND deleted = 0")
    abstract fun observeCollectionsOfWork(
        serverId: Long,
        workId: Long,
    ): Flow<List<Long>>

    @Query("SELECT * FROM collection_works WHERE serverId = :serverId AND collectionId = :collectionId AND workId = :workId")
    abstract suspend fun collectionWork(
        serverId: Long,
        collectionId: Long,
        workId: Long,
    ): CollectionWorkEntity?

    @Upsert
    abstract suspend fun upsertCollectionWork(row: CollectionWorkEntity)

    @Upsert
    abstract suspend fun upsertCollectionWorkRows(rows: List<CollectionWorkEntity>)

    @Transaction
    open suspend fun mergeCollectionWork(row: CollectionWorkEntity): Boolean {
        val current = collectionWork(row.serverId, row.collectionId, row.workId)
        if (current != null && (current == row || current.updatedAt > row.updatedAt)) return false
        upsertCollectionWork(row)
        return true
    }

    /** How many books each folder that has any holds. */
    @Query(
        "SELECT collectionId, COUNT(*) AS works FROM collection_works WHERE serverId = :serverId AND deleted = 0 GROUP BY collectionId",
    )
    abstract suspend fun collectionSizes(serverId: Long): List<CollectionSize>

    @Query("UPDATE collections SET id = :newId WHERE serverId = :serverId AND id = :oldId")
    abstract suspend fun renameCollection(
        serverId: Long,
        oldId: Long,
        newId: Long,
    )

    @Query("UPDATE collections SET parentId = :newId WHERE serverId = :serverId AND parentId = :oldId")
    abstract suspend fun renameParent(
        serverId: Long,
        oldId: Long,
        newId: Long,
    )

    @Query("UPDATE collection_works SET collectionId = :newId WHERE serverId = :serverId AND collectionId = :oldId")
    abstract suspend fun renameCollectionOfWorks(
        serverId: Long,
        oldId: Long,
        newId: Long,
    )

    /** The server gave a folder made offline its real id: the row, its children and its works follow. */
    @Transaction
    open suspend fun remapCollection(
        serverId: Long,
        oldId: Long,
        real: CollectionEntity,
    ) {
        val current = collection(serverId, oldId)
        // The row may meanwhile have been changed locally (renamed, moved): keep the local fields, take the id.
        if (current != null) {
            upsertCollection(current.copy(id = real.id))
            deleteCollectionRow(serverId, oldId)
        } else {
            upsertCollection(real)
        }
        renameParent(serverId, oldId, real.id)
        renameCollectionOfWorks(serverId, oldId, real.id)
    }

    @Query("DELETE FROM collections WHERE serverId = :serverId AND id = :id")
    abstract suspend fun deleteCollectionRow(
        serverId: Long,
        id: Long,
    )

    // ---- bookmarks ----
    @Query(
        "SELECT * FROM annotations WHERE serverId = :serverId AND itemId = :itemId AND kind = 'bookmark' AND deleted = 0 ORDER BY page, createdAt",
    )
    abstract fun observeBookmarks(
        serverId: Long,
        itemId: Long,
    ): Flow<List<AnnotationEntity>>

    @Query(
        "SELECT * FROM annotations WHERE serverId = :serverId AND itemId = :itemId AND kind = 'bookmark' AND deleted = 0 ORDER BY page, createdAt",
    )
    abstract suspend fun bookmarks(
        serverId: Long,
        itemId: Long,
    ): List<AnnotationEntity>

    /** Everything the user marked in one item: highlights and bookmarks of any kind, oldest first. */
    @Query("SELECT * FROM annotations WHERE serverId = :serverId AND itemId = :itemId AND deleted = 0 ORDER BY createdAt, id")
    abstract fun observeAnnotations(
        serverId: Long,
        itemId: Long,
    ): Flow<List<AnnotationEntity>>

    @Query("SELECT * FROM annotations WHERE serverId = :serverId AND itemId = :itemId AND deleted = 0 ORDER BY createdAt, id")
    abstract suspend fun annotations(
        serverId: Long,
        itemId: Long,
    ): List<AnnotationEntity>

    /** With the removed ones: a book that changes sides takes those along (ADR 0030). */
    @Query("SELECT * FROM annotations WHERE serverId = :serverId AND itemId = :itemId")
    abstract suspend fun allAnnotations(
        serverId: Long,
        itemId: Long,
    ): List<AnnotationEntity>

    @Query("SELECT * FROM annotations WHERE serverId = :serverId AND id = :id")
    abstract suspend fun annotation(
        serverId: Long,
        id: String,
    ): AnnotationEntity?

    @Upsert
    abstract suspend fun upsertAnnotation(row: AnnotationEntity)

    @Transaction
    open suspend fun mergeAnnotation(row: AnnotationEntity): Boolean {
        val current = annotation(row.serverId, row.id)
        if (current != null && (current == row || current.updatedAt > row.updatedAt)) return false
        upsertAnnotation(row)
        return true
    }

    // ---- sync state ----
    @Query("SELECT * FROM sync_state WHERE serverId = :serverId AND userId = :userId")
    abstract suspend fun syncState(
        serverId: Long,
        userId: Long,
    ): SyncStateEntity?

    @Upsert
    abstract suspend fun upsertSyncState(row: SyncStateEntity)

    /** Whose changes were pulled from [serverId]: the mirrors of a server are one user's, and do not say whose. */
    @Query("SELECT userId FROM sync_state WHERE serverId = :serverId")
    abstract suspend fun syncedUsers(serverId: Long): List<Long>

    // ---- everything of a server, deletions included (ADR 0038) ----
    @Query("SELECT * FROM progress WHERE serverId = :serverId")
    abstract suspend fun allProgress(serverId: Long): List<ProgressEntity>

    @Query("SELECT * FROM collections WHERE serverId = :serverId ORDER BY id")
    abstract suspend fun allCollections(serverId: Long): List<CollectionEntity>

    @Query("SELECT * FROM collection_works WHERE serverId = :serverId ORDER BY collectionId, position")
    abstract suspend fun allCollectionWorks(serverId: Long): List<CollectionWorkEntity>

    @Query("SELECT * FROM annotations WHERE serverId = :serverId ORDER BY createdAt, id")
    abstract suspend fun allMarks(serverId: Long): List<AnnotationEntity>

    // ---- wiping ----
    @Query("DELETE FROM progress WHERE serverId = :serverId")
    abstract suspend fun deleteProgress(serverId: Long)

    /** Whether anything (deletions included) is known about the work's reads: then the cached summary is not asked. */
    @Query("SELECT COUNT(*) > 0 FROM reads WHERE serverId = :serverId AND workId = :workId")
    abstract fun observeHasReadRows(
        serverId: Long,
        workId: Long,
    ): Flow<Boolean>

    @Query("DELETE FROM reads WHERE serverId = :serverId")
    abstract suspend fun deleteReads(serverId: Long)

    @Query("DELETE FROM reviews WHERE serverId = :serverId")
    abstract suspend fun deleteReviews(serverId: Long)

    @Query("DELETE FROM hidden_works WHERE serverId = :serverId")
    abstract suspend fun deleteHidden(serverId: Long)

    @Query("DELETE FROM collections WHERE serverId = :serverId")
    abstract suspend fun deleteCollections(serverId: Long)

    @Query("DELETE FROM collection_works WHERE serverId = :serverId")
    abstract suspend fun deleteCollectionWorksOf(serverId: Long)

    @Query("DELETE FROM annotations WHERE serverId = :serverId")
    abstract suspend fun deleteAnnotations(serverId: Long)

    @Query("DELETE FROM sync_state WHERE serverId = :serverId")
    abstract suspend fun deleteSyncState(serverId: Long)

    /**
     * The server says what this user may see changed (`resync`): everything cached from the server is dropped, the
     * cursors start over, and the next pull fetches it all again. The outbox and the downloaded files stay (the files
     * are re-checked against the server after the pull).
     */
    @Transaction
    open suspend fun wipeMirrors(serverId: Long) {
        deleteProgress(serverId)
        deleteReads(serverId)
        deleteReviews(serverId)
        deleteHidden(serverId)
        deleteCollections(serverId)
        deleteCollectionWorksOf(serverId)
        deleteAnnotations(serverId)
        deleteClippings(serverId)
        deleteJournalWorks(serverId)
        deleteJournalCache(serverId)
        deleteSyncState(serverId)
    }

    /** Tombstones older than [before] (unix seconds): the outbox keeps rows for 30 days, so nothing waits on them. */
    @Transaction
    open suspend fun purgeTombstones(before: Long) {
        purgeReads(before)
        purgeReviews(before)
        purgeHidden(before)
        purgeCollections(before)
        purgeCollectionWorks(before)
        purgeAnnotations(before)
        purgeClippings(before)
    }

    // ---- wiping what the Journal keeps (its queries are in [JournalDao]) ----
    @Query("DELETE FROM clippings WHERE serverId = :serverId")
    abstract suspend fun deleteClippings(serverId: Long)

    @Query("DELETE FROM journal_works WHERE serverId = :serverId")
    abstract suspend fun deleteJournalWorks(serverId: Long)

    /**
     * What was cached from the server. What the user is typing (the drafts), has not been told yet ("given_up") or has not
     * answered ("restored") stays, and what the server can do ("library_entries", "shelves"): without that the Library is the
     * one of an older server.
     */
    @Query(
        "DELETE FROM journal_cache WHERE serverId = :serverId AND `key` NOT LIKE 'draft:%' " +
            "AND `key` NOT IN ('given_up', 'restored', 'library_entries', 'shelves')",
    )
    abstract suspend fun deleteJournalCache(serverId: Long)

    @Query("DELETE FROM clippings WHERE deleted = 1 AND updatedAt < :before")
    abstract suspend fun purgeClippings(before: Long)

    @Query("DELETE FROM reads WHERE deleted = 1 AND updatedAt < :before")
    abstract suspend fun purgeReads(before: Long)

    @Query("DELETE FROM reviews WHERE deleted = 1 AND updatedAt < :before")
    abstract suspend fun purgeReviews(before: Long)

    @Query("DELETE FROM hidden_works WHERE deleted = 1 AND updatedAt < :before")
    abstract suspend fun purgeHidden(before: Long)

    @Query("DELETE FROM collections WHERE deleted = 1 AND updatedAt < :before")
    abstract suspend fun purgeCollections(before: Long)

    @Query("DELETE FROM collection_works WHERE deleted = 1 AND updatedAt < :before")
    abstract suspend fun purgeCollectionWorks(before: Long)

    @Query("DELETE FROM annotations WHERE deleted = 1 AND updatedAt < :before")
    abstract suspend fun purgeAnnotations(before: Long)
}

@Dao
abstract class DownloadDao {
    @Query("SELECT * FROM downloads WHERE serverId = :serverId AND userId = :userId ORDER BY createdAt DESC, itemId")
    abstract fun observeAll(
        serverId: Long,
        userId: Long,
    ): Flow<List<DownloadEntity>>

    @Query("SELECT * FROM downloads WHERE serverId = :serverId AND userId = :userId ORDER BY createdAt DESC, itemId")
    abstract suspend fun all(
        serverId: Long,
        userId: Long,
    ): List<DownloadEntity>

    @Query("SELECT * FROM downloads WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId")
    abstract suspend fun get(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ): DownloadEntity?

    @Query("SELECT * FROM downloads WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId")
    abstract fun observe(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ): Flow<DownloadEntity?>

    @Upsert
    abstract suspend fun upsert(row: DownloadEntity)

    /** A request for several items is written whole or not at all. */
    @Upsert
    abstract suspend fun upsertAll(rows: List<DownloadEntity>)

    // What changes after a row is made goes by column: a whole row written back from an earlier read would undo what
    // happened meanwhile, and would bring back a row that was deleted. They answer with the number of rows changed.

    @Query(
        "UPDATE downloads SET state = :state, error = :error WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId",
    )
    abstract suspend fun setState(
        serverId: Long,
        userId: Long,
        itemId: Long,
        state: String,
        error: String?,
    ): Int

    /** An unfinished one goes back to the queue, for the reason given. */
    @Query(
        "UPDATE downloads SET state = 'queued', error = :error WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId AND state IN ('queued','running')",
    )
    abstract suspend fun queueAgain(
        serverId: Long,
        userId: Long,
        itemId: Long,
        error: String?,
    ): Int

    @Query(
        "UPDATE downloads SET state = 'queued' WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId AND state = 'running'",
    )
    abstract suspend fun requeueStopped(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ): Int

    @Query(
        "UPDATE downloads SET state = 'failed' WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId AND state != 'complete'",
    )
    abstract suspend fun giveUp(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ): Int

    @Query(
        "UPDATE downloads SET state = 'complete', bytes = :bytes, totalBytes = :bytes, error = NULL, completedAt = :completedAt WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId",
    )
    abstract suspend fun complete(
        serverId: Long,
        userId: Long,
        itemId: Long,
        bytes: Long,
        completedAt: Long,
    ): Int

    @Query(
        "UPDATE downloads SET runner = :runner WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId",
    )
    abstract suspend fun setRunner(
        serverId: Long,
        userId: Long,
        itemId: Long,
        runner: String,
    ): Int

    /** Queued as a request of its own, with a WorkManager job. */
    @Query(
        "UPDATE downloads SET state = 'queued', error = NULL, batchId = 0, queuePos = 0, runner = 'work' WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId",
    )
    abstract suspend fun queueAlone(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ): Int

    /** A complete one whose files are gone is fetched from the start. */
    @Query(
        "UPDATE downloads SET state = 'queued', error = NULL, batchId = 0, queuePos = 0, runner = 'work', bytes = 0 WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId AND state = 'complete'",
    )
    abstract suspend fun fetchAnew(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ): Int

    @Query(
        "UPDATE downloads SET error = NULL WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId AND error = :error",
    )
    abstract suspend fun clearError(
        serverId: Long,
        userId: Long,
        itemId: Long,
        error: String,
    ): Int

    @Query(
        "UPDATE downloads SET runner = :runner WHERE serverId = :serverId AND userId = :userId AND batchId = :batchId AND state IN ('queued','running')",
    )
    abstract suspend fun setBatchRunner(
        serverId: Long,
        userId: Long,
        batchId: Long,
        runner: String,
    ): Int

    /** What the user-initiated job of a request still owns waits its turn again. */
    @Query(
        "UPDATE downloads SET state = 'queued', error = NULL, runner = '' WHERE serverId = :serverId AND userId = :userId AND batchId = :batchId AND runner = 'job' AND state IN ('queued','running')",
    )
    abstract suspend fun releaseJob(
        serverId: Long,
        userId: Long,
        batchId: Long,
    ): Int

    // One column each: they are set while a transfer may be writing the rest of the row.
    @Query("UPDATE downloads SET openedAt = :openedAt WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId")
    abstract suspend fun setOpened(
        serverId: Long,
        userId: Long,
        itemId: Long,
        openedAt: Long,
    )

    @Query("UPDATE downloads SET removeWhenClosed = :remove WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId")
    abstract suspend fun setRemoveWhenClosed(
        serverId: Long,
        userId: Long,
        itemId: Long,
        remove: Boolean,
    )

    @Query("DELETE FROM downloads WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId")
    abstract suspend fun delete(
        serverId: Long,
        userId: Long,
        itemId: Long,
    )

    @Query(
        "UPDATE downloads SET bytes = :bytes, totalBytes = CASE WHEN :total > 0 THEN :total ELSE totalBytes END WHERE serverId = :serverId AND userId = :userId AND itemId = :itemId",
    )
    abstract suspend fun progress(
        serverId: Long,
        userId: Long,
        itemId: Long,
        bytes: Long,
        total: Long,
    )

    /** Bytes the downloads of this user hold (finished ones and what a running one has so far). */
    @Query("SELECT COALESCE(SUM(bytes), 0) FROM downloads WHERE serverId = :serverId AND userId = :userId")
    abstract suspend fun usedBytes(
        serverId: Long,
        userId: Long,
    ): Long

    @Query(
        "SELECT COALESCE(SUM(totalBytes - bytes), 0) FROM downloads WHERE serverId = :serverId AND userId = :userId AND state IN ('queued','running') AND totalBytes > bytes",
    )
    abstract suspend fun pendingBytes(
        serverId: Long,
        userId: Long,
    ): Long

    /** A download that was running when the process died is queued again at start-up. */
    @Query("UPDATE downloads SET state = 'queued' WHERE state = 'running'")
    abstract suspend fun requeueRunning()

    @Query("DELETE FROM downloads")
    abstract suspend fun deleteAll()
}

/**
 * True for a row of `works` that is only in libraries the user unticked: every id in its `libraryIds` (there is one
 * comma more than ids) is among the unticked ones. A work whose libraries are not known is never one of them.
 */
private const val ONLY_UNTICKED =
    "libraryIds != '' AND length(libraryIds) - length(replace(libraryIds, ',', '')) - 1 = " +
        "(SELECT COUNT(*) FROM hidden_libraries h WHERE h.serverId = :serverId " +
        "AND instr(works.libraryIds, ',' || h.libraryId || ',') > 0)"

/** The works that are only in libraries the user unticked, from what is cached. */
const val EXCLUDED_WORKS_SQL = "SELECT id FROM works WHERE serverId = :serverId AND " + ONLY_UNTICKED

/** The libraries the user chose not to see, and what is needed to apply that offline (database version 5). */
@Dao
abstract class VisibilityDao {
    @Query("SELECT libraryId FROM hidden_libraries WHERE serverId = :serverId ORDER BY libraryId")
    abstract fun observeHiddenLibraries(serverId: Long): Flow<List<Long>>

    @Query("SELECT libraryId FROM hidden_libraries WHERE serverId = :serverId ORDER BY libraryId")
    abstract suspend fun hiddenLibraries(serverId: Long): List<Long>

    @Query("SELECT * FROM libraries WHERE serverId = :serverId ORDER BY name COLLATE NOCASE, id")
    abstract fun observeLibraries(serverId: Long): Flow<List<LibraryEntity>>

    @Query("SELECT * FROM libraries WHERE serverId = :serverId ORDER BY name COLLATE NOCASE, id")
    abstract suspend fun libraries(serverId: Long): List<LibraryEntity>

    @Query(EXCLUDED_WORKS_SQL)
    abstract fun observeExcludedWorks(serverId: Long): Flow<List<Long>>

    @Query(EXCLUDED_WORKS_SQL)
    abstract suspend fun excludedWorks(serverId: Long): List<Long>

    @Query("DELETE FROM hidden_libraries WHERE serverId = :serverId")
    abstract suspend fun deleteHiddenLibraries(serverId: Long)

    @Upsert
    abstract suspend fun upsertHiddenLibraries(rows: List<HiddenLibraryEntity>)

    @Transaction
    open suspend fun replaceHiddenLibraries(
        serverId: Long,
        ids: List<Long>,
    ) {
        deleteHiddenLibraries(serverId)
        upsertHiddenLibraries(ids.map { HiddenLibraryEntity(serverId, it) })
    }

    @Query("DELETE FROM libraries WHERE serverId = :serverId")
    abstract suspend fun deleteLibraries(serverId: Long)

    @Upsert
    abstract suspend fun upsertLibraries(rows: List<LibraryEntity>)

    @Transaction
    open suspend fun replaceLibraries(
        serverId: Long,
        rows: List<LibraryEntity>,
    ) {
        deleteLibraries(serverId)
        upsertLibraries(rows)
    }

    /** What is cached from the server (a resync). The user's choice stays: the next pull brings the server's. */
    @Transaction
    open suspend fun wipeCache(serverId: Long) {
        deleteLibraries(serverId)
    }

    /** Everything (sign-out). */
    @Transaction
    open suspend fun wipeServer(serverId: Long) {
        wipeCache(serverId)
        deleteHiddenLibraries(serverId)
    }
}

/** Clippings and the Journal's caches (database version 10). */
@Dao
abstract class JournalDao {
    @Query("SELECT * FROM clippings WHERE serverId = :serverId AND deleted = 0 ORDER BY createdAt DESC, id")
    abstract fun observeClippings(serverId: Long): Flow<List<ClippingEntity>>

    @Query("SELECT COUNT(*) FROM clippings WHERE serverId = :serverId AND workId = :workId AND deleted = 0")
    abstract fun observeWorkClippingCount(
        serverId: Long,
        workId: Long,
    ): Flow<Int>

    @Query("SELECT * FROM clippings WHERE serverId = :serverId AND itemId = :itemId AND deleted = 0 ORDER BY createdAt, id")
    abstract fun observeItemClippings(
        serverId: Long,
        itemId: Long,
    ): Flow<List<ClippingEntity>>

    @Query("SELECT * FROM clippings WHERE serverId = :serverId AND id = :id")
    abstract suspend fun clipping(
        serverId: Long,
        id: String,
    ): ClippingEntity?

    @Query(
        "SELECT * FROM clippings WHERE serverId = :serverId AND itemId = :itemId AND sourceHighlightId = :highlightId " +
            "AND deleted = 0 LIMIT 1",
    )
    abstract suspend fun clippingOfHighlight(
        serverId: Long,
        itemId: Long,
        highlightId: String,
    ): ClippingEntity?

    @Query("SELECT * FROM clippings WHERE serverId = :serverId AND itemId = :itemId")
    abstract suspend fun clippingsOfItem(
        serverId: Long,
        itemId: Long,
    ): List<ClippingEntity>

    @Query("SELECT COUNT(*) FROM clippings WHERE serverId = :serverId AND itemId = :itemId AND deleted = 0")
    abstract suspend fun countItemClippings(
        serverId: Long,
        itemId: Long,
    ): Int

    @Query("SELECT * FROM clippings WHERE serverId = :serverId ORDER BY createdAt, id")
    abstract suspend fun allClippings(serverId: Long): List<ClippingEntity>

    @Upsert
    abstract suspend fun upsertClipping(row: ClippingEntity)

    /** A row from the server: kept unless the local one is newer (a change not sent yet). */
    @Transaction
    open suspend fun mergeClipping(row: ClippingEntity): Boolean {
        val current = clipping(row.serverId, row.id)
        if (current != null && (current == row || current.updatedAt > row.updatedAt)) return false
        upsertClipping(row)
        return true
    }

    @Query("SELECT * FROM journal_works WHERE serverId = :serverId")
    abstract fun observeJournalWorks(serverId: Long): Flow<List<JournalWorkEntity>>

    @Query("SELECT * FROM journal_works WHERE serverId = :serverId AND workId = :workId")
    abstract suspend fun journalWork(
        serverId: Long,
        workId: Long,
    ): JournalWorkEntity?

    @Upsert
    abstract suspend fun upsertJournalWorks(rows: List<JournalWorkEntity>)

    /** The books the Journal mentions that are in the library cache (their titles and covers, offline). */
    @Query(
        "SELECT * FROM works WHERE serverId = :serverId AND id IN " +
            "(SELECT workId FROM reads WHERE serverId = :serverId AND deleted = 0 " +
            "UNION SELECT workId FROM reviews WHERE serverId = :serverId AND deleted = 0 " +
            "UNION SELECT workId FROM clippings WHERE serverId = :serverId AND deleted = 0)",
    )
    abstract fun observeCachedJournalWorks(serverId: Long): Flow<List<WorkEntity>>

    /** Every review, removed ones too: a rating taken away here counts before the server knows. */
    @Query("SELECT * FROM reviews WHERE serverId = :serverId")
    abstract fun observeReviewsWithRemoved(serverId: Long): Flow<List<ReviewEntity>>

    @Query("SELECT * FROM reviews WHERE serverId = :serverId")
    abstract suspend fun reviewsWithRemoved(serverId: Long): List<ReviewEntity>

    /** Every review of the user (the timeline joins them to the reads). */
    @Query("SELECT * FROM reviews WHERE serverId = :serverId AND deleted = 0")
    abstract fun observeReviews(serverId: Long): Flow<List<ReviewEntity>>

    /** Every position of the server's signed-in user, with the item it belongs to (for "Reading now"). */
    @Query(
        "SELECT p.*, i.workId AS workId, i.kind AS itemKind FROM progress p " +
            "JOIN items i ON i.serverId = p.serverId AND i.id = p.itemId WHERE p.serverId = :serverId",
    )
    abstract fun observeWorkProgress(serverId: Long): Flow<List<WorkProgressRow>>

    @Query(
        "SELECT p.*, i.workId AS workId, i.kind AS itemKind FROM progress p " +
            "JOIN items i ON i.serverId = p.serverId AND i.id = p.itemId WHERE p.serverId = :serverId",
    )
    abstract suspend fun workProgress(serverId: Long): List<WorkProgressRow>

    /** The tags of the books whose page was opened, for the filter without the server (ADR 0036). */
    @Query("SELECT workId, tagsJson, cachedAt FROM work_details WHERE serverId = :serverId AND tagsJson != '[]'")
    abstract suspend fun detailTags(serverId: Long): List<DetailTagsRow>

    /** When each book's page was last asked for, to tell whether it is newer than an answer about a tag. */
    @Query("SELECT workId FROM work_details WHERE serverId = :serverId AND cachedAt > :since")
    abstract suspend fun detailsSince(
        serverId: Long,
        since: Long,
    ): List<Long>

    @Query("SELECT * FROM journal_cache WHERE serverId = :serverId AND `key` = :key")
    abstract fun observeCache(
        serverId: Long,
        key: String,
    ): Flow<JournalCacheEntity?>

    @Query("SELECT * FROM journal_cache WHERE serverId = :serverId AND `key` = :key")
    abstract suspend fun cache(
        serverId: Long,
        key: String,
    ): JournalCacheEntity?

    @Upsert
    abstract suspend fun upsertCache(row: JournalCacheEntity)

    /** [upsertCache], unless the same text is stored: every write to this table runs all the queries over it again. */
    @Transaction
    open suspend fun putCache(row: JournalCacheEntity) {
        if (cache(row.serverId, row.key)?.json != row.json) upsertCache(row)
    }

    /** [putCache] for rows that belong together. */
    @Transaction
    open suspend fun putCaches(rows: List<JournalCacheEntity>) = rows.forEach { putCache(it) }

    @Query("DELETE FROM journal_cache WHERE serverId = :serverId AND `key` IN (:keys)")
    abstract suspend fun deleteCaches(
        serverId: Long,
        keys: List<String>,
    )

    @Query("SELECT * FROM journal_cache WHERE serverId = :serverId AND `key` IN (:keys)")
    abstract suspend fun caches(
        serverId: Long,
        keys: List<String>,
    ): List<JournalCacheEntity>

    @Query("DELETE FROM journal_cache WHERE serverId = :serverId AND `key` = :key")
    abstract suspend fun deleteCache(
        serverId: Long,
        key: String,
    )

    /** Keeps the [keep] newest rows whose key is like [pattern]. */
    @Query(
        "DELETE FROM journal_cache WHERE serverId = :serverId AND `key` LIKE :pattern AND `key` NOT IN (" +
            "SELECT `key` FROM journal_cache WHERE serverId = :serverId AND `key` LIKE :pattern " +
            "ORDER BY fetchedAt DESC LIMIT :keep)",
    )
    abstract suspend fun trimCache(
        serverId: Long,
        pattern: String,
        keep: Int,
    )

    /** The kept suggestions of a user (ADR 0027): "similar:<user>:<book>". */
    @Query("DELETE FROM journal_cache WHERE serverId = :serverId AND `key` LIKE 'similar:' || :userId || ':%'")
    abstract suspend fun deleteSimilar(
        serverId: Long,
        userId: Long,
    )

    /** A resync: the series lists and pages are fetched again (the user may see less than before). */
    @Query("DELETE FROM journal_cache WHERE serverId = :serverId AND `key` LIKE 'series:%'")
    abstract suspend fun deleteSeriesCache(serverId: Long)

    /** Sign-out: nothing typed stays for the next user. */
    @Query("DELETE FROM journal_cache WHERE serverId = :serverId")
    abstract suspend fun deleteAllCache(serverId: Long)
}

/** A saved position with the book it belongs to. */
data class WorkProgressRow(
    val serverId: Long,
    val itemId: Long,
    val locatorJson: String,
    val percent: Double,
    val positionS: Double?,
    val updatedAt: Long,
    val changedAt: Long,
    val deviceId: Long?,
    val workId: Long,
    val itemKind: String,
)

@Dao
abstract class PhoneDao {
    @Query("SELECT * FROM phone_books ORDER BY addedAt DESC, id DESC")
    abstract fun observeAll(): Flow<List<PhoneBookEntity>>

    @Query("SELECT * FROM phone_books ORDER BY addedAt DESC, id DESC")
    abstract suspend fun all(): List<PhoneBookEntity>

    @Query("SELECT * FROM phone_books WHERE id = :id")
    abstract suspend fun get(id: Long): PhoneBookEntity?

    @Query("SELECT * FROM phone_books WHERE id = :id")
    abstract fun observe(id: Long): Flow<PhoneBookEntity?>

    @Query("UPDATE phone_books SET linkedServerId = :serverId, linkedItemId = :itemId WHERE id = :id")
    abstract suspend fun setLinked(
        id: Long,
        serverId: Long,
        itemId: Long,
    )

    @Query(
        "UPDATE phone_books SET ownerServerId = :serverId, ownerUserId = :userId, originItemId = :itemId, " +
            "linkedServerId = :serverId, linkedItemId = :itemId WHERE id = :id",
    )
    abstract suspend fun setOrigin(
        id: Long,
        serverId: Long,
        userId: Long,
        itemId: Long,
    )

    /**
     * The server was restored from an older copy (ADR 0038): an item after [known] may be another book now. These books
     * still came from this server, but from an item nobody can ask for: its id with a minus.
     */
    @Query(
        "UPDATE phone_books SET originItemId = -originItemId, linkedServerId = 0, linkedItemId = 0 " +
            "WHERE ownerServerId = :serverId AND ownerUserId = :userId AND originItemId > :known",
    )
    abstract suspend fun loseOrigins(
        serverId: Long,
        userId: Long,
        known: Long,
    )

    /** The lost item [from] (its id with a minus) is the server's [to] now. */
    @Query(
        "UPDATE phone_books SET originItemId = :to " +
            "WHERE ownerServerId = :serverId AND ownerUserId = :userId AND originItemId = :from",
    )
    abstract suspend fun foundOrigin(
        serverId: Long,
        userId: Long,
        from: Long,
        to: Long,
    )

    /** The works of this account's complete downloads, as cached: the Library's "On this phone" reads them. */
    @Query(
        "SELECT * FROM works WHERE serverId = :serverId AND id IN " +
            "(SELECT workId FROM downloads WHERE serverId = :serverId AND userId = :userId AND state = 'complete')",
    )
    abstract fun observeDownloadedWorks(
        serverId: Long,
        userId: Long,
    ): Flow<List<WorkEntity>>

    @Query("SELECT COALESCE(SUM(bytes), 0) FROM phone_books")
    abstract suspend fun usedBytes(): Long

    @Insert
    abstract suspend fun insert(row: PhoneBookEntity): Long

    @Query("UPDATE phone_books SET openedAt = :at WHERE id = :id")
    abstract suspend fun setOpened(
        id: Long,
        at: Long,
    )

    @Query(
        "UPDATE phone_books SET finished = :finished, finishedAt = :at, removeWhenClosed = removeWhenClosed AND :finished WHERE id = :id",
    )
    abstract suspend fun setFinished(
        id: Long,
        finished: Boolean,
        at: Long,
    )

    @Query("UPDATE phone_books SET removeWhenClosed = :value WHERE id = :id")
    abstract suspend fun setRemoveWhenClosed(
        id: Long,
        value: Boolean,
    )

    @Query("UPDATE phone_books SET checkServer = :value WHERE id = :id")
    abstract suspend fun setCheckServer(
        id: Long,
        value: Boolean,
    )

    @Query("DELETE FROM phone_books WHERE id = :id")
    abstract suspend fun delete(id: Long)

    @Query("DELETE FROM progress WHERE serverId = :serverId AND itemId = :itemId")
    abstract suspend fun deleteProgress(
        serverId: Long,
        itemId: Long,
    )

    @Query("DELETE FROM annotations WHERE serverId = :serverId AND itemId = :itemId")
    abstract suspend fun deleteAnnotations(
        serverId: Long,
        itemId: Long,
    )

    @Query("DELETE FROM clippings WHERE serverId = :serverId AND itemId = :itemId")
    abstract suspend fun deleteClippings(
        serverId: Long,
        itemId: Long,
    )
}

/** What a stored list is filtered and sorted by, without the rest of a row of `works` and with no JSON to parse. */
data class WorkKeys(
    val id: Long,
    val title: String,
    val kinds: String,
    val ratingHalfStars: Int?,
    val readStatus: String?,
    val seriesId: Long?,
    val seriesName: String?,
    val seriesIndex: Double?,
    val volumeNumber: Double?,
    val chapterNumber: Double?,
    val libraryIds: String,
    val genres: String?,
    val language: String?,
    val needsReview: Boolean,
    val addedAt: Long?,
    val lastReadAt: Long?,
    val publishedYear: Int?,
    val authorSort: String?,
    /** Only for a list by author, and only of a book whose filing name is not known. */
    val contributorsJson: String?,
)

/** See [PersonalDao.collectionSizes]. */
data class CollectionSize(
    val collectionId: Long,
    val works: Int,
)

/** See [LibraryDao.seriesNames]. */
data class SeriesNameRow(
    val id: Long,
    val name: String?,
)

/** See [LibraryDao.seriesSizes]. */
data class SeriesSizeRow(
    val id: Long,
    val books: Int,
)

/** See [LibraryDao.seriesDates]. */
data class SeriesDates(
    val seriesId: Long,
    val addedAt: Long?,
    val lastReadAt: Long?,
)

/** A cached work and the series it is in, if any. */
data class WorkSeriesRow(
    val workId: Long,
    val seriesId: Long?,
)
