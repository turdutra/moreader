package app.moreader.data.db

import android.content.Context
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase

/**
 * Servers and the signed-in session, plus a cache of what was loaded so the library can be browsed
 * offline. Phase 7 (downloads, outbox, sync) builds on this: add tables with a real [androidx.room.migration.Migration]
 * and commit the new schema JSON from `app/schemas`; never edit a released version.
 */
@Database(
    entities = [
        ServerEntity::class,
        SessionEntity::class,
        WorkEntity::class,
        WorkDetailEntity::class,
        ItemEntity::class,
        ContinueEntity::class,
    ],
    version = 1,
    exportSchema = true,
)
abstract class MoreaderDatabase : RoomDatabase() {
    abstract fun servers(): ServerDao

    abstract fun sessions(): SessionDao

    abstract fun library(): LibraryDao

    companion object {
        fun create(context: Context): MoreaderDatabase =
            Room.databaseBuilder(context.applicationContext, MoreaderDatabase::class.java, "moreader.db").build()

        fun inMemory(context: Context): MoreaderDatabase =
            Room
                .inMemoryDatabaseBuilder(context.applicationContext, MoreaderDatabase::class.java)
                .allowMainThreadQueries()
                .build()
    }
}
