package app.moreader.data.db

import android.content.Context
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.migration.Migration
import androidx.sqlite.db.SupportSQLiteDatabase

/** The tables version 4 adds, as Room created them (copied from the exported schema 4.json). */
private val MIGRATION_3_4_TABLES: List<String> =
    listOf(
        "CREATE TABLE IF NOT EXISTS `progress` (`serverId` INTEGER NOT NULL, `itemId` INTEGER NOT NULL, `locatorJson` TEXT NOT NULL, `percent` REAL NOT NULL, `positionS` REAL, `updatedAt` INTEGER NOT NULL, `changedAt` INTEGER NOT NULL, `deviceId` INTEGER, PRIMARY KEY(`serverId`, `itemId`))",
        "CREATE TABLE IF NOT EXISTS `reads` (`serverId` INTEGER NOT NULL, `id` INTEGER NOT NULL, `workId` INTEGER NOT NULL, `status` TEXT NOT NULL, `startedOn` TEXT, `finishedOn` TEXT, `formatHint` TEXT, `createdAt` INTEGER NOT NULL, `updatedAt` INTEGER NOT NULL, `deleted` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `id`))",
        "CREATE INDEX IF NOT EXISTS `index_reads_serverId_workId` ON `reads` (`serverId`, `workId`)",
        "CREATE TABLE IF NOT EXISTS `reviews` (`serverId` INTEGER NOT NULL, `workId` INTEGER NOT NULL, `ratingHalfStars` INTEGER, `body` TEXT NOT NULL, `isPrivate` INTEGER NOT NULL, `createdAt` INTEGER NOT NULL, `updatedAt` INTEGER NOT NULL, `deleted` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `workId`))",
        "CREATE TABLE IF NOT EXISTS `collections` (`serverId` INTEGER NOT NULL, `id` INTEGER NOT NULL, `parentId` INTEGER, `name` TEXT NOT NULL, `description` TEXT, `kind` TEXT NOT NULL, `ordered` INTEGER NOT NULL, `visibility` TEXT NOT NULL, `filterJson` TEXT, `coverWorkId` INTEGER, `position` INTEGER NOT NULL, `createdAt` INTEGER NOT NULL, `updatedAt` INTEGER NOT NULL, `deleted` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `id`))",
        "CREATE TABLE IF NOT EXISTS `collection_works` (`serverId` INTEGER NOT NULL, `collectionId` INTEGER NOT NULL, `workId` INTEGER NOT NULL, `position` INTEGER NOT NULL, `addedAt` INTEGER NOT NULL, `updatedAt` INTEGER NOT NULL, `deleted` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `collectionId`, `workId`))",
        "CREATE INDEX IF NOT EXISTS `index_collection_works_serverId_workId` ON `collection_works` (`serverId`, `workId`)",
        "CREATE TABLE IF NOT EXISTS `hidden_works` (`serverId` INTEGER NOT NULL, `workId` INTEGER NOT NULL, `createdAt` INTEGER NOT NULL, `updatedAt` INTEGER NOT NULL, `deleted` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `workId`))",
        "CREATE TABLE IF NOT EXISTS `annotations` (`serverId` INTEGER NOT NULL, `id` TEXT NOT NULL, `itemId` INTEGER NOT NULL, `kind` TEXT NOT NULL, `locatorJson` TEXT NOT NULL, `page` INTEGER, `note` TEXT, `color` TEXT, `createdAt` INTEGER NOT NULL, `updatedAt` INTEGER NOT NULL, `deleted` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `id`))",
        "CREATE INDEX IF NOT EXISTS `index_annotations_serverId_itemId` ON `annotations` (`serverId`, `itemId`)",
        "CREATE TABLE IF NOT EXISTS `sync_state` (`serverId` INTEGER NOT NULL, `userId` INTEGER NOT NULL, `changesSince` INTEGER NOT NULL, `progressSince` INTEGER NOT NULL, `lastSyncAt` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `userId`))",
        "CREATE TABLE IF NOT EXISTS `downloads` (`serverId` INTEGER NOT NULL, `userId` INTEGER NOT NULL, `itemId` INTEGER NOT NULL, `workId` INTEGER NOT NULL, `kind` TEXT NOT NULL, `title` TEXT NOT NULL, `subtitle` TEXT, `coverPath` TEXT, `state` TEXT NOT NULL, `bytes` INTEGER NOT NULL, `totalBytes` INTEGER NOT NULL, `pageWidth` INTEGER NOT NULL, `error` TEXT, `createdAt` INTEGER NOT NULL, `completedAt` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `userId`, `itemId`))",
        "CREATE INDEX IF NOT EXISTS `index_downloads_serverId_userId_state` ON `downloads` (`serverId`, `userId`, `state`)",
    )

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
        ProgressEntity::class,
        ReadEntity::class,
        ReviewEntity::class,
        CollectionEntity::class,
        CollectionWorkEntity::class,
        HiddenWorkEntity::class,
        AnnotationEntity::class,
        SyncStateEntity::class,
        DownloadEntity::class,
        HiddenLibraryEntity::class,
        LibraryEntity::class,
        PhoneBookEntity::class,
        ClippingEntity::class,
        JournalWorkEntity::class,
        JournalCacheEntity::class,
        PlayerBookEntity::class,
        PlayMarkEntity::class,
    ],
    version = 17,
    exportSchema = true,
)
abstract class MoreaderDatabase : RoomDatabase() {
    abstract fun servers(): ServerDao

    abstract fun sessions(): SessionDao

    abstract fun library(): LibraryDao

    abstract fun outbox(): OutboxDao

    abstract fun personal(): PersonalDao

    abstract fun downloads(): DownloadDao

    abstract fun visibility(): VisibilityDao

    abstract fun phone(): PhoneDao

    abstract fun journal(): JournalDao

    abstract fun player(): PlayerDao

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

        /** Offline mirrors, sync cursors and downloads (phase 7, ADR 0015); the outbox learns to replace rows. */
        val MIGRATION_3_4 =
            object : Migration(3, 4) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `outbox` ADD COLUMN `dedupe_key` TEXT")
                    MIGRATION_3_4_TABLES.forEach { db.execSQL(it) }
                }
            }

        /** The libraries the user chose not to see, and the metadata match state of a work. */
        val MIGRATION_4_5 =
            object : Migration(4, 5) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `work_details` ADD COLUMN `matchState` TEXT")
                    db.execSQL(
                        "CREATE TABLE IF NOT EXISTS `hidden_libraries` (`serverId` INTEGER NOT NULL, `libraryId` INTEGER NOT NULL, " +
                            "PRIMARY KEY(`serverId`, `libraryId`))",
                    )
                    db.execSQL(
                        "CREATE TABLE IF NOT EXISTS `libraries` (`serverId` INTEGER NOT NULL, `id` INTEGER NOT NULL, " +
                            "`name` TEXT NOT NULL, `workCount` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `id`))",
                    )
                    db.execSQL(
                        "CREATE TABLE IF NOT EXISTS `work_libraries` (`serverId` INTEGER NOT NULL, `workId` INTEGER NOT NULL, " +
                            "`libraryId` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `workId`, `libraryId`))",
                    )
                }
            }

        /** A work row says which libraries it is in (the server sends it), replacing the table of memberships. */
        val MIGRATION_5_6 =
            object : Migration(5, 6) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `works` ADD COLUMN `libraryIds` TEXT NOT NULL DEFAULT ''")
                    // What was known stays known: the memberships and the items of the works that were opened.
                    db.execSQL(
                        "INSERT OR IGNORE INTO work_libraries (serverId, workId, libraryId) SELECT serverId, workId, libraryId FROM items",
                    )
                    db.execSQL(
                        "UPDATE works SET libraryIds = COALESCE((SELECT ',' || group_concat(m.libraryId) || ',' FROM work_libraries m " +
                            "WHERE m.serverId = works.serverId AND m.workId = works.id), '')",
                    )
                    db.execSQL("DROP TABLE work_libraries")
                }
            }

        /** Downloads learn the order of a bulk request, who runs them, when they were opened (ADR 0015, amendment 2). */
        val MIGRATION_6_7 =
            object : Migration(6, 7) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `downloads` ADD COLUMN `batchId` INTEGER NOT NULL DEFAULT 0")
                    db.execSQL("ALTER TABLE `downloads` ADD COLUMN `queuePos` INTEGER NOT NULL DEFAULT 0")
                    // What was already queued has a WorkManager job of its own.
                    db.execSQL("ALTER TABLE `downloads` ADD COLUMN `runner` TEXT NOT NULL DEFAULT 'work'")
                    db.execSQL("ALTER TABLE `downloads` ADD COLUMN `openedAt` INTEGER NOT NULL DEFAULT 0")
                    db.execSQL("ALTER TABLE `downloads` ADD COLUMN `removeWhenClosed` INTEGER NOT NULL DEFAULT 0")
                }
            }

        /** Identify (ADR 0022): whether the user may, and who last did. */
        val MIGRATION_7_8 =
            object : Migration(7, 8) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `work_details` ADD COLUMN `canIdentify` INTEGER NOT NULL DEFAULT 0")
                    db.execSQL("ALTER TABLE `work_details` ADD COLUMN `identifiedBy` TEXT")
                    db.execSQL("ALTER TABLE `work_details` ADD COLUMN `identifiedAt` INTEGER")
                }
            }

        /** Books added from this phone (ADR 0024). */
        val MIGRATION_8_9 =
            object : Migration(8, 9) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL(
                        "CREATE TABLE IF NOT EXISTS `phone_books` (`id` INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, " +
                            "`kind` TEXT NOT NULL, `title` TEXT NOT NULL, `author` TEXT NOT NULL, `bytes` INTEGER NOT NULL, " +
                            "`fingerprints` TEXT NOT NULL, `addedAt` INTEGER NOT NULL, `openedAt` INTEGER NOT NULL DEFAULT 0, " +
                            "`finished` INTEGER NOT NULL DEFAULT 0, `removeWhenClosed` INTEGER NOT NULL DEFAULT 0, " +
                            "`checkServer` INTEGER NOT NULL DEFAULT 0, `ownerServerId` INTEGER NOT NULL DEFAULT 0, " +
                            "`ownerUserId` INTEGER NOT NULL DEFAULT 0, `finishedAt` INTEGER NOT NULL DEFAULT 0)",
                    )
                }
            }

        /**
         * The Journal and clippings (ADR 0023). The changes cursor starts over: what a newer server already had (the
         * precision of a read's date, clippings made on the web) was skipped by the app that did not know it.
         */
        val MIGRATION_9_10 =
            object : Migration(9, 10) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `reads` ADD COLUMN `datePrecision` TEXT")
                    db.execSQL(
                        "CREATE TABLE IF NOT EXISTS `clippings` (`serverId` INTEGER NOT NULL, `id` TEXT NOT NULL, " +
                            "`workId` INTEGER NOT NULL, `itemId` INTEGER, `itemKind` TEXT, `kind` TEXT NOT NULL, `quote` TEXT, " +
                            "`note` TEXT, `locatorJson` TEXT, `pageIndex` INTEGER, `rectX` REAL, `rectY` REAL, `rectW` REAL, " +
                            "`rectH` REAL, `positionS` REAL, `spanS` REAL, `sourceHighlightId` TEXT, `createdAt` INTEGER NOT NULL, " +
                            "`updatedAt` INTEGER NOT NULL, `deleted` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `id`))",
                    )
                    db.execSQL("CREATE INDEX IF NOT EXISTS `index_clippings_serverId_workId` ON `clippings` (`serverId`, `workId`)")
                    db.execSQL(
                        "CREATE TABLE IF NOT EXISTS `journal_works` (`serverId` INTEGER NOT NULL, `workId` INTEGER NOT NULL, " +
                            "`title` TEXT NOT NULL, `authorsJson` TEXT NOT NULL, `coverPath` TEXT, `gone` INTEGER NOT NULL DEFAULT 0, " +
                            "PRIMARY KEY(`serverId`, `workId`))",
                    )
                    db.execSQL(
                        "CREATE TABLE IF NOT EXISTS `journal_cache` (`serverId` INTEGER NOT NULL, `key` TEXT NOT NULL, " +
                            "`json` TEXT NOT NULL, `fetchedAt` INTEGER NOT NULL, PRIMARY KEY(`serverId`, `key`))",
                    )
                    db.execSQL("UPDATE sync_state SET changesSince = 0")
                }
            }

        /** A phone book remembers which server item its link has already made a download of (ADR 0024). */
        val MIGRATION_10_11 =
            object : Migration(10, 11) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `phone_books` ADD COLUMN `linkedServerId` INTEGER NOT NULL DEFAULT 0")
                    db.execSQL("ALTER TABLE `phone_books` ADD COLUMN `linkedItemId` INTEGER NOT NULL DEFAULT 0")
                }
            }

        /** What the Library filters by, so that it filters offline too (ADR 0023 amendment). */
        val MIGRATION_11_12 =
            object : Migration(11, 12) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `works` ADD COLUMN `genres` TEXT")
                    db.execSQL("ALTER TABLE `works` ADD COLUMN `language` TEXT")
                    db.execSQL("ALTER TABLE `works` ADD COLUMN `needsReview` INTEGER NOT NULL DEFAULT 0")
                    db.execSQL("ALTER TABLE `works` ADD COLUMN `addedAt` INTEGER")
                    db.execSQL("ALTER TABLE `works` ADD COLUMN `lastReadAt` INTEGER")
                    db.execSQL("ALTER TABLE `works` ADD COLUMN `publishedYear` INTEGER")
                    db.execSQL("ALTER TABLE `works` ADD COLUMN `authorSort` TEXT")
                    // What the opened books already said. Genres are a JSON array of plain words.
                    val detail = "FROM work_details d WHERE d.serverId = works.serverId AND d.workId = works.id"
                    db.execSQL(
                        "UPDATE works SET language = (SELECT d.language $detail), publishedYear = (SELECT d.publishedYear $detail), " +
                            "needsReview = COALESCE((SELECT d.matchState = 'needs_review' $detail), 0), " +
                            "genres = (SELECT CASE WHEN d.genresJson = '[]' THEN '' " +
                            "ELSE ',' || replace(replace(replace(d.genresJson, '[\"', ''), '\"]', ''), '\",\"', ',') || ',' END $detail)",
                    )
                }
            }

        /** The series of the books the Journal names (ADR 0023). They are filled when the Journal is next fetched. */
        val MIGRATION_12_13 =
            object : Migration(12, 13) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    listOf(
                        "`seriesId` INTEGER",
                        "`seriesName` TEXT",
                        "`seriesIndex` REAL",
                        "`volumeNumber` REAL",
                        "`chapterNumber` REAL",
                        "`comic` INTEGER",
                    ).forEach { db.execSQL("ALTER TABLE `journal_works` ADD COLUMN $it") }
                }
            }

        /** A download of a deleted book becomes a phone book and remembers which item it was (ADR 0030). */
        val MIGRATION_13_14 =
            object : Migration(13, 14) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `phone_books` ADD COLUMN `originItemId` INTEGER NOT NULL DEFAULT 0")
                }
            }

        /** Since when the server fails on a waiting row: only that gives it up, not its age (ADR 0015, amendment 4). */
        val MIGRATION_14_15 =
            object : Migration(14, 15) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `outbox` ADD COLUMN `first_failed_at` INTEGER")
                }
            }

        /** What the player keeps per book, and "Where I was" (ADR 0039, slice 1). */
        val MIGRATION_15_16 =
            object : Migration(15, 16) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL(
                        "CREATE TABLE IF NOT EXISTS `player_books` (`serverId` INTEGER NOT NULL, `itemId` INTEGER NOT NULL, " +
                            "`speed` REAL NOT NULL, `skipSilence` INTEGER NOT NULL, `louder` INTEGER NOT NULL, " +
                            "PRIMARY KEY(`serverId`, `itemId`))",
                    )
                    db.execSQL(
                        "CREATE TABLE IF NOT EXISTS `play_marks` (`id` INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, " +
                            "`serverId` INTEGER NOT NULL, `itemId` INTEGER NOT NULL, `kind` TEXT NOT NULL, " +
                            "`positionS` REAL NOT NULL, `backS` REAL NOT NULL, `at` INTEGER NOT NULL)",
                    )
                    db.execSQL("CREATE INDEX IF NOT EXISTS `index_play_marks_serverId_itemId` ON `play_marks` (`serverId`, `itemId`)")
                }
            }

        /** The Continue row: the next volume of a series, and the other format of a book. */
        val MIGRATION_16_17 =
            object : Migration(16, 17) {
                override fun migrate(db: SupportSQLiteDatabase) {
                    db.execSQL("ALTER TABLE `continue_entries` ADD COLUMN `isNext` INTEGER NOT NULL DEFAULT 0")
                    db.execSQL("ALTER TABLE `continue_entries` ADD COLUMN `otherItemId` INTEGER")
                    db.execSQL("ALTER TABLE `continue_entries` ADD COLUMN `otherKind` TEXT")
                }
            }

        fun create(context: Context): MoreaderDatabase =
            Room
                .databaseBuilder(context.applicationContext, MoreaderDatabase::class.java, "moreader.db")
                .addMigrations(
                    MIGRATION_1_2,
                    MIGRATION_2_3,
                    MIGRATION_3_4,
                    MIGRATION_4_5,
                    MIGRATION_5_6,
                    MIGRATION_6_7,
                    MIGRATION_7_8,
                    MIGRATION_8_9,
                    MIGRATION_9_10,
                    MIGRATION_10_11,
                    MIGRATION_11_12,
                    MIGRATION_12_13,
                    MIGRATION_13_14,
                    MIGRATION_14_15,
                    MIGRATION_15_16,
                    MIGRATION_16_17,
                ).build()

        fun inMemory(context: Context): MoreaderDatabase =
            Room
                .inMemoryDatabaseBuilder(context.applicationContext, MoreaderDatabase::class.java)
                .allowMainThreadQueries()
                .build()
    }
}
