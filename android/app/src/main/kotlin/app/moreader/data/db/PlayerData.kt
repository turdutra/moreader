package app.moreader.data.db

import androidx.room.Dao
import androidx.room.Entity
import androidx.room.Index
import androidx.room.Insert
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Transaction
import androidx.room.Upsert

// ---- Database version 16: what the player keeps on the device (ADR 0039, slice 1). ----

/**
 * How one audiobook sounds: speed, skip silence, louder. [serverId] is the phone's ([app.moreader.data.phone.PhoneIds])
 * for a book from the phone. Never sent to a server.
 */
@Entity(tableName = "player_books", primaryKeys = ["serverId", "itemId"])
data class PlayerBookEntity(
    val serverId: Long,
    val itemId: Long,
    val speed: Float,
    val skipSilence: Boolean,
    val louder: Boolean,
)

/** "Where I was": a place the listener left, by a jump or a pause. */
@Entity(tableName = "play_marks", indices = [Index("serverId", "itemId")])
data class PlayMarkEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    val serverId: Long,
    val itemId: Long,
    /** `jump` or `pause`. */
    val kind: String,
    /** Seconds on the book's timeline. */
    val positionS: Double,
    /** How far the place was already taken back when it was left (the sleep timer). */
    val backS: Double,
    /** Unix milliseconds. */
    val at: Long,
)

@Dao
abstract class PlayerDao {
    @Query("SELECT * FROM player_books WHERE serverId = :serverId AND itemId = :itemId")
    abstract suspend fun book(
        serverId: Long,
        itemId: Long,
    ): PlayerBookEntity?

    @Upsert
    abstract suspend fun putBook(book: PlayerBookEntity)

    /** Newest first. */
    @Query("SELECT * FROM play_marks WHERE serverId = :serverId AND itemId = :itemId ORDER BY at DESC, id DESC")
    abstract suspend fun marks(
        serverId: Long,
        itemId: Long,
    ): List<PlayMarkEntity>

    @Insert
    protected abstract suspend fun insertMark(mark: PlayMarkEntity)

    @Query("DELETE FROM play_marks WHERE id = :id")
    protected abstract suspend fun deleteMark(id: Long)

    /** Adds [mark]; one at nearly the same place as the newest replaces it, and only [keep] stay per book. */
    @Transaction
    open suspend fun addMark(
        mark: PlayMarkEntity,
        keep: Int,
        sameWithinS: Double,
    ) {
        val stored = marks(mark.serverId, mark.itemId)
        val newest = stored.firstOrNull()
        if (newest != null && kotlin.math.abs(newest.positionS - mark.positionS) < sameWithinS) deleteMark(newest.id)
        insertMark(mark)
        marks(mark.serverId, mark.itemId).drop(keep).forEach { deleteMark(it.id) }
    }

    /** Where the user has listened or read and is not done, newest first (for the car's "Reading now"). */
    @Query(
        "SELECT * FROM progress WHERE serverId = :serverId AND percent > 0 AND percent < 99 " +
            "ORDER BY updatedAt DESC LIMIT 100",
    )
    abstract suspend fun started(serverId: Long): List<ProgressEntity>

    @Query("DELETE FROM player_books WHERE serverId = :serverId")
    protected abstract suspend fun deleteBooks(serverId: Long)

    @Query("DELETE FROM play_marks WHERE serverId = :serverId")
    protected abstract suspend fun deleteMarks(serverId: Long)

    /** Sign-out: the history is the account's. */
    @Transaction
    open suspend fun wipeServer(serverId: Long) {
        deleteBooks(serverId)
        deleteMarks(serverId)
    }
}
