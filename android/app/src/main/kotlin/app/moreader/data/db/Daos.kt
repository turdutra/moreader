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
    @Upsert
    abstract suspend fun upsertWorks(works: List<WorkEntity>)

    /** The caller builds the SQL (see [app.moreader.data.repo.WorkQueries]): search words and kind vary. */
    @RawQuery
    abstract suspend fun rawWorks(query: SupportSQLiteQuery): List<WorkEntity>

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

    @Query("SELECT * FROM items WHERE serverId = :serverId AND workId = :workId ORDER BY id")
    abstract fun observeItems(
        serverId: Long,
        workId: Long,
    ): Flow<List<ItemEntity>>

    @Upsert
    abstract suspend fun upsertDetail(detail: WorkDetailEntity)

    @Upsert
    abstract suspend fun upsertItems(items: List<ItemEntity>)

    @Query("DELETE FROM items WHERE serverId = :serverId AND workId = :workId")
    abstract suspend fun deleteItemsOf(
        serverId: Long,
        workId: Long,
    )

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
}

@Dao
abstract class OutboxDao {
    @Insert
    abstract suspend fun insert(row: OutboxEntity): Long

    /** The rows of one login to send, oldest first. [now] = Long.MAX_VALUE ignores the backoff. */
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

    @Query("DELETE FROM outbox WHERE id = :id")
    abstract suspend fun delete(id: Long)

    @Query("UPDATE outbox SET attempts = :attempts, next_attempt_at = :nextAttemptAt WHERE id = :id")
    abstract suspend fun reschedule(
        id: Long,
        attempts: Int,
        nextAttemptAt: Long,
    )

    @Query("SELECT COUNT(*) FROM outbox WHERE server_id = :serverId")
    abstract suspend fun count(serverId: Long): Int

    @Query("SELECT COUNT(*) FROM outbox")
    abstract suspend fun countAll(): Int

    /** When the earliest waiting row of this login may be sent, or null with nothing waiting. */
    @Query("SELECT MIN(next_attempt_at) FROM outbox WHERE server_id = :serverId AND user_id = :userId")
    abstract suspend fun earliestAttempt(
        serverId: Long,
        userId: Long,
    ): Long?

    /** Keeps the newest [keep] rows of [kind] (a phone offline for weeks must not grow the table without end). */
    @Query(
        "DELETE FROM outbox WHERE kind = :kind AND id NOT IN " +
            "(SELECT id FROM outbox WHERE kind = :kind ORDER BY id DESC LIMIT :keep)",
    )
    abstract suspend fun trim(
        kind: String,
        keep: Int,
    )

    @Query("DELETE FROM outbox WHERE created_at < :before")
    abstract suspend fun deleteOlderThan(before: Long)

    /** Sign-out and a revoked session: what was not sent is not sent with another account's token later. */
    @Query("DELETE FROM outbox")
    abstract suspend fun deleteAll()
}
