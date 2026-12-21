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
        OutboxEntity::class,
    ],
    version = 3,
    exportSchema = true,
)
abstract class MoreaderDatabase : RoomDatabase() {
    abstract fun servers(): ServerDao

    abstract fun sessions(): SessionDao

    abstract fun library(): LibraryDao

    abstract fun outbox(): OutboxDao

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

        /** The outbox (phase 7): requests that must survive a restart and a missing network, first user: listening time. */
        val MIGRATION_2_3 =
            object : Migration(2, 3) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL(
                        "CREATE TABLE IF NOT EXISTS `outbox` (`id` INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, " +
                            "`server_id` INTEGER NOT NULL, `user_id` INTEGER NOT NULL, `kind` TEXT NOT NULL, " +
                            "`payload_json` TEXT NOT NULL, `created_at` INTEGER NOT NULL, `attempts` INTEGER NOT NULL, " +
                            "`next_attempt_at` INTEGER NOT NULL)",
                    )
                    db.execSQL(
                        "CREATE INDEX IF NOT EXISTS `index_outbox_server_id_next_attempt_at` ON `outbox` (`server_id`, `next_attempt_at`)",
                    )
                }
            }

        fun create(context: Context): MoreaderDatabase =
            Room
                .databaseBuilder(context.applicationContext, MoreaderDatabase::class.java, "moreader.db")
                .addMigrations(MIGRATION_1_2, MIGRATION_2_3)
                .build()

        fun inMemory(context: Context): MoreaderDatabase =
            Room
                .inMemoryDatabaseBuilder(context.applicationContext, MoreaderDatabase::class.java)
                .allowMainThreadQueries()
                .build()
    }
}
