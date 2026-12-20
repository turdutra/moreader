package app.moreader.data.db

import android.content.Context
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.migration.Migration
import androidx.sqlite.db.SupportSQLiteDatabase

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
    version = 2,
    exportSchema = true,
)
abstract class MoreaderDatabase : RoomDatabase() {
    abstract fun servers(): ServerDao

    abstract fun sessions(): SessionDao

    abstract fun library(): LibraryDao

    companion object {
        /** Comics (ADR 0012): volume and chapter numbers on works, reading direction, age rating, genres and tags on details. */
        val MIGRATION_1_2 =
            object : Migration(1, 2) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE works ADD COLUMN volumeNumber REAL")
                    db.execSQL("ALTER TABLE works ADD COLUMN chapterNumber REAL")
                    db.execSQL("ALTER TABLE work_details ADD COLUMN readingDirection TEXT")
                    db.execSQL("ALTER TABLE work_details ADD COLUMN ageRating TEXT")
                    db.execSQL("ALTER TABLE work_details ADD COLUMN genresJson TEXT NOT NULL DEFAULT '[]'")
                    db.execSQL("ALTER TABLE work_details ADD COLUMN tagsJson TEXT NOT NULL DEFAULT '[]'")
                }
            }

        fun create(context: Context): MoreaderDatabase =
            Room
                .databaseBuilder(context.applicationContext, MoreaderDatabase::class.java, "moreader.db")
                .addMigrations(MIGRATION_1_2)
                .build()

        fun inMemory(context: Context): MoreaderDatabase =
            Room
                .inMemoryDatabaseBuilder(context.applicationContext, MoreaderDatabase::class.java)
                .allowMainThreadQueries()
                .build()
    }
}
