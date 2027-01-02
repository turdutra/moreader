package app.moreader.db

import android.content.Context
import android.database.sqlite.SQLiteDatabase
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.OutboxEntity
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.db.PlayMarkEntity
import app.moreader.data.db.PlayerBookEntity
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

/**
 * A released database version is never edited (README): a phone with version 1 must come to version 2 with its
 * cache intact. The version-1 file is built from the exported `schemas/.../1.json`, then opened with the current
 * database class: Room runs [MoreaderDatabase.MIGRATION_1_2] and checks the result against the schema it expects.
 */
@RunWith(RobolectricTestRunner::class)
class MigrationTest {
    @get:Rule val folder = TemporaryFolder()

    private fun createVersion(
        file: File,
        version: Int,
    ) {
        val schema =
            Json
                .parseToJsonElement(File("schemas/app.moreader.data.db.MoreaderDatabase/$version.json").readText())
                .jsonObject
                .getValue("database")
                .jsonObject
        val db = SQLiteDatabase.openOrCreateDatabase(file, null)
        for (entity in schema.getValue("entities").jsonArray) {
            val e = entity.jsonObject
            val table = e.getValue("tableName").jsonPrimitive.content
            db.execSQL(
                e
                    .getValue("createSql")
                    .jsonPrimitive.content
                    .replace("\${TABLE_NAME}", table),
            )
            for (index in e["indices"]?.jsonArray.orEmpty()) {
                db.execSQL(
                    index.jsonObject
                        .getValue("createSql")
                        .jsonPrimitive.content
                        .replace("\${TABLE_NAME}", table),
                )
            }
        }
        for (query in schema.getValue("setupQueries").jsonArray) db.execSQL(query.jsonPrimitive.content)
        db.execSQL(
            "INSERT INTO works (serverId, id, title, subtitle, contributorsJson, coverPath, kinds, missing, ratingHalfStars, readStatus, " +
                "seriesId, seriesName, seriesIndex, sortTitle, searchText, cachedAt) " +
                "VALUES (1, 5, 'Dune', NULL, '[]', NULL, ',epub,', 0, NULL, NULL, NULL, NULL, NULL, 'dune', 'dune', 100)",
        )
        db.execSQL(
            "INSERT INTO work_details (serverId, workId, description, isbn, asin, language, publishedYear, cachedAt) " +
                "VALUES (1, 5, 'A long story', NULL, NULL, 'en', 1965, 100)",
        )
        db.version = version
        db.close()
    }

    private fun createVersion1(file: File) = createVersion(file, 1)

    @Test fun `version 1 migrates to the current version and keeps the cached works, with the comic fields empty`() {
        val file = folder.newFile("moreader.db").also { it.delete() }
        createVersion1(file)

        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_1_2,
                    MoreaderDatabase.MIGRATION_2_3,
                    MoreaderDatabase.MIGRATION_3_4,
                    MoreaderDatabase.MIGRATION_4_5,
                    MoreaderDatabase.MIGRATION_5_6,
                    MoreaderDatabase.MIGRATION_6_7,
                    MoreaderDatabase.MIGRATION_7_8,
                    MoreaderDatabase.MIGRATION_8_9,
                    MoreaderDatabase.MIGRATION_9_10,
                    MoreaderDatabase.MIGRATION_10_11,
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            val work = runBlocking { db.library().observeWork(1, 5).first() }
            assertNotNull(work)
            assertEquals("Dune", work!!.title)
            assertNull(work.volumeNumber)
            assertNull(work.chapterNumber)
            val detail = runBlocking { db.library().observeDetail(1, 5).first() }!!
            assertEquals("A long story", detail.description)
            assertNull(detail.readingDirection)
            assertEquals("[]", detail.genresJson)
            assertEquals("[]", detail.tagsJson)
        } finally {
            db.close()
        }
    }

    @Test fun `version 2 migrates to the outbox version and keeps the cache, with an empty outbox that works`() {
        val file = folder.newFile("moreader2.db").also { it.delete() }
        createVersion(file, 2)
        // the version-2 cache holds a work with its comic fields
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL("UPDATE works SET volumeNumber = 2.0 WHERE id = 5")
        }

        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_2_3,
                    MoreaderDatabase.MIGRATION_3_4,
                    MoreaderDatabase.MIGRATION_4_5,
                    MoreaderDatabase.MIGRATION_5_6,
                    MoreaderDatabase.MIGRATION_6_7,
                    MoreaderDatabase.MIGRATION_7_8,
                    MoreaderDatabase.MIGRATION_8_9,
                    MoreaderDatabase.MIGRATION_9_10,
                    MoreaderDatabase.MIGRATION_10_11,
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            // Room checks the migrated tables against the exported version 3 schema as it opens
            val work = runBlocking { db.library().observeWork(1, 5).first() }!!
            assertEquals("Dune", work.title)
            assertEquals(2.0, work.volumeNumber!!, 0.0)

            assertEquals(0, runBlocking { db.outbox().countAll() })
            val id =
                runBlocking {
                    db.outbox().insert(
                        OutboxEntity(serverId = 1, userId = 7, kind = "listening", payloadJson = "{}", createdAt = 123),
                    )
                }
            val row = runBlocking { db.outbox().due(1, 7, Long.MAX_VALUE, 0, 10) }.single()
            assertEquals(id, row.id)
            assertEquals(0, row.attempts)
            assertEquals(0L, row.nextAttemptAt)
        } finally {
            db.close()
        }
    }

    @Test fun `version 3 migrates to the offline version, keeping the outbox and creating the mirrors and downloads`() {
        val file = folder.newFile("moreader3.db").also { it.delete() }
        createVersion(file, 3)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL(
                "INSERT INTO outbox (server_id, user_id, kind, payload_json, created_at, attempts, next_attempt_at) " +
                    "VALUES (1, 7, 'listening', '{\"seconds\":60}', 123, 2, 456)",
            )
        }

        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_3_4,
                    MoreaderDatabase.MIGRATION_4_5,
                    MoreaderDatabase.MIGRATION_5_6,
                    MoreaderDatabase.MIGRATION_6_7,
                    MoreaderDatabase.MIGRATION_7_8,
                    MoreaderDatabase.MIGRATION_8_9,
                    MoreaderDatabase.MIGRATION_9_10,
                    MoreaderDatabase.MIGRATION_10_11,
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            // Room checks every migrated and new table against the exported version 4 schema as it opens
            val row = runBlocking { db.outbox().due(1, 7, Long.MAX_VALUE, 0, 10) }.single()
            assertEquals("listening", row.kind)
            assertEquals(2, row.attempts)
            assertEquals(456L, row.nextAttemptAt)
            assertNull("the new column is empty for old rows", row.dedupeKey)

            val personal = db.personal()
            runBlocking {
                personal.upsertProgress(
                    app.moreader.data.db
                        .ProgressEntity(1, 5, "{}", 12.0, null, 100, 100, null),
                )
                personal.upsertHidden(
                    app.moreader.data.db
                        .HiddenWorkEntity(1, 5, 1, 1, false),
                )
                db.downloads().upsert(
                    app.moreader.data.db
                        .DownloadEntity(1, 7, 5, 5, "epub", "Dune", null, null, "queued", 0, 10, 0, null, 1, 0),
                )
            }
            assertEquals(12.0, runBlocking { personal.progress(1, 5) }!!.percent, 0.0)
            assertEquals(listOf(5L), runBlocking { personal.hiddenIds(1) })
            assertEquals(1, runBlocking { db.downloads().all(1, 7) }.size)
        } finally {
            db.close()
        }
    }

    @Test fun `version 4 gains the unticked libraries and the match state, keeping the cache`() {
        val file = folder.newFile("moreader4.db").also { it.delete() }
        createVersion(file, 4)

        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_4_5,
                    MoreaderDatabase.MIGRATION_5_6,
                    MoreaderDatabase.MIGRATION_6_7,
                    MoreaderDatabase.MIGRATION_7_8,
                    MoreaderDatabase.MIGRATION_8_9,
                    MoreaderDatabase.MIGRATION_9_10,
                    MoreaderDatabase.MIGRATION_10_11,
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            // Room checks every migrated and new table against the exported current schema as it opens
            assertNull(runBlocking { db.library().observeDetail(1, 5).first() }!!.matchState)
            runBlocking { db.visibility().replaceHiddenLibraries(1, listOf(2)) }
            assertEquals(listOf(2L), runBlocking { db.visibility().hiddenLibraries(1) })
            assertEquals(emptyList<Long>(), runBlocking { db.visibility().excludedWorks(1) })
        } finally {
            db.close()
        }
    }

    @Test fun `version 5 keeps what it knew of each work's libraries in the work rows`() {
        val file = folder.newFile("moreader5.db").also { it.delete() }
        createVersion(file, 5)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            // Work 5 from the per-library lists and from the items of its detail; work 6 is in no known library.
            raw.execSQL("INSERT INTO work_libraries (serverId, workId, libraryId) VALUES (1, 5, 1)")
            raw.execSQL(
                "INSERT INTO items (serverId, id, workId, libraryId, kind, filesCount, missing, addedAt, durationSeconds, pages) " +
                    "VALUES (1, 50, 5, 1, 'epub', 1, 0, 0, NULL, NULL), (1, 51, 5, 2, 'pdf', 1, 0, 0, NULL, NULL)",
            )
            raw.execSQL(
                "INSERT INTO works (serverId, id, title, subtitle, contributorsJson, coverPath, kinds, missing, ratingHalfStars, " +
                    "readStatus, seriesId, seriesName, seriesIndex, sortTitle, searchText, cachedAt) " +
                    "VALUES (1, 6, 'Emma', NULL, '[]', NULL, ',epub,', 0, NULL, NULL, NULL, NULL, NULL, 'emma', 'emma', 100)",
            )
        }

        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_5_6,
                    MoreaderDatabase.MIGRATION_6_7,
                    MoreaderDatabase.MIGRATION_7_8,
                    MoreaderDatabase.MIGRATION_8_9,
                    MoreaderDatabase.MIGRATION_9_10,
                    MoreaderDatabase.MIGRATION_10_11,
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            // Room checks the migrated tables against the exported version 6 schema as it opens
            val columns = runBlocking {
                listOf(5L, 6L).map {
                    db
                        .library()
                        .observeWork(1, it)
                        .first()!!
                        .libraryIds
                }
            }
            assertEquals(
                listOf(1L, 2L),
                columns[0]
                    .split(',')
                    .filter { it.isNotEmpty() }
                    .map { it.toLong() }
                    .sorted(),
            )
            assertEquals("", columns[1])
            runBlocking { db.visibility().replaceHiddenLibraries(1, listOf(1, 2)) }
            assertEquals(listOf(5L), runBlocking { db.visibility().excludedWorks(1) })
        } finally {
            db.close()
        }
    }

    @Test fun `version 6 downloads keep their WorkManager job as their owner`() {
        val file = folder.newFile("moreader6.db").also { it.delete() }
        createVersion(file, 6)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL(
                "INSERT INTO downloads (serverId, userId, itemId, workId, kind, title, subtitle, coverPath, state, bytes, " +
                    "totalBytes, pageWidth, error, createdAt, completedAt) " +
                    "VALUES (1, 7, 21, 6, 'epub', 'Emma', NULL, NULL, 'queued', 10, 100, 1600, NULL, 5, 0)",
            )
        }

        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_6_7,
                    MoreaderDatabase.MIGRATION_7_8,
                    MoreaderDatabase.MIGRATION_8_9,
                    MoreaderDatabase.MIGRATION_9_10,
                    MoreaderDatabase.MIGRATION_10_11,
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            val row = runBlocking { db.downloads().get(1, 7, 21) }!!
            assertEquals("queued", row.state)
            assertEquals(10L, row.bytes)
            assertEquals("work", row.runner)
            assertEquals(0L, row.batchId)
            assertEquals(0L, row.openedAt)
            assertEquals(false, row.removeWhenClosed)
        } finally {
            db.close()
        }
    }

    @Test fun `version 7 gains who may identify, off until the server says otherwise`() {
        val file = folder.newFile("moreader7.db").also { it.delete() }
        createVersion(file, 7)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL("UPDATE work_details SET matchState = 'needs_review' WHERE serverId = 1 AND workId = 5")
        }

        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_7_8,
                    MoreaderDatabase.MIGRATION_8_9,
                    MoreaderDatabase.MIGRATION_9_10,
                    MoreaderDatabase.MIGRATION_10_11,
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            val kept = runBlocking { db.library().observeDetail(1, 5).first() }!!
            assertEquals("A long story", kept.description)
            assertEquals("needs_review", kept.matchState)
            assertEquals(false, kept.canIdentify)
            assertNull(kept.identifiedBy)
            assertNull(kept.identifiedAt)
        } finally {
            db.close()
        }
    }

    @Test fun `a phone on version 1 reaches the current version through every migration`() {
        val file = folder.newFile("moreader1b.db").also { it.delete() }
        createVersion(file, 1)
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_1_2,
                    MoreaderDatabase.MIGRATION_2_3,
                    MoreaderDatabase.MIGRATION_3_4,
                    MoreaderDatabase.MIGRATION_4_5,
                    MoreaderDatabase.MIGRATION_5_6,
                    MoreaderDatabase.MIGRATION_6_7,
                    MoreaderDatabase.MIGRATION_7_8,
                    MoreaderDatabase.MIGRATION_8_9,
                    MoreaderDatabase.MIGRATION_9_10,
                    MoreaderDatabase.MIGRATION_10_11,
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            assertEquals("Dune", runBlocking { db.library().observeWork(1, 5).first() }!!.title)
            assertEquals(0, runBlocking { db.downloads().all(1, 7) }.size)
        } finally {
            db.close()
        }
    }

    @Test fun `version 8 gains the table of books from the phone and keeps what it had`() {
        val file = folder.newFile("moreader8.db").also { it.delete() }
        createVersion(file, 8)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL(
                "INSERT INTO progress (serverId, itemId, locatorJson, percent, updatedAt, changedAt) VALUES (1, 5, '{}', 40.0, 10, 10)",
            )
        }
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_8_9,
                    MoreaderDatabase.MIGRATION_9_10,
                    MoreaderDatabase.MIGRATION_10_11,
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            assertEquals(40.0, runBlocking { db.personal().progress(1, 5) }!!.percent, 0.0)
            val id = runBlocking { db.phone().insert(PhoneBookEntity(0, "epub", "Dune", "", 10, "v2:1-a", 1)) }
            assertEquals("Dune", runBlocking { db.phone().get(id) }!!.title)
        } finally {
            db.close()
        }
    }

    private fun journalFrom(
        version: Int,
        migrations: Array<androidx.room.migration.Migration>,
    ) {
        val file = folder.newFile("moreader$version-journal.db").also { it.delete() }
        createVersion(file, version)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL("INSERT INTO sync_state (serverId, userId, changesSince, progressSince, lastSyncAt) VALUES (1, 7, 500, 600, 1)")
            raw.execSQL(
                "INSERT INTO reads (serverId, id, workId, status, startedOn, finishedOn, formatHint, createdAt, updatedAt, deleted) " +
                    "VALUES (1, 3, 5, 'finished', NULL, '2025-01-02', NULL, 1, 2, 0)",
            )
        }
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(*migrations)
                .allowMainThreadQueries()
                .build()
        try {
            // Room checks the new tables against the exported version 10 schema as it opens.
            val read = runBlocking { db.personal().read(1, 3) }!!
            assertEquals("2025-01-02", read.finishedOn)
            assertNull(read.datePrecision)
            val state = runBlocking { db.personal().syncState(1, 7) }!!
            assertEquals(0L, state.changesSince)
            assertEquals(600L, state.progressSince)
            assertEquals(0, runBlocking { db.journal().observeClippings(1).first() }.size)
            assertEquals(0, runBlocking { db.journal().observeJournalWorks(1).first() }.size)
            // Both halves are there: the books from the phone as well.
            assertEquals(0, runBlocking { db.phone().all() }.size)
        } finally {
            db.close()
        }
    }

    @Test fun `version 9 gains the journal and clippings and pulls the changes again from the start`() {
        journalFrom(
            9,
            arrayOf(
                MoreaderDatabase.MIGRATION_9_10,
                MoreaderDatabase.MIGRATION_10_11,
                MoreaderDatabase.MIGRATION_11_12,
                MoreaderDatabase.MIGRATION_12_13,
                MoreaderDatabase.MIGRATION_13_14,
                MoreaderDatabase.MIGRATION_14_15,
                MoreaderDatabase.MIGRATION_15_16,
                MoreaderDatabase.MIGRATION_16_17,
            ),
        )
    }

    @Test fun `version 8 reaches the journal through the phone books`() {
        journalFrom(
            8,
            arrayOf(
                MoreaderDatabase.MIGRATION_8_9,
                MoreaderDatabase.MIGRATION_9_10,
                MoreaderDatabase.MIGRATION_10_11,
                MoreaderDatabase.MIGRATION_11_12,
                MoreaderDatabase.MIGRATION_12_13,
                MoreaderDatabase.MIGRATION_13_14,
                MoreaderDatabase.MIGRATION_14_15,
                MoreaderDatabase.MIGRATION_15_16,
                MoreaderDatabase.MIGRATION_16_17,
            ),
        )
    }

    @Test fun `version 10 gains the link marker of the phone books and keeps them`() {
        val file = folder.newFile("moreader10.db").also { it.delete() }
        createVersion(file, 10)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL(
                "INSERT INTO phone_books (kind, title, author, bytes, fingerprints, addedAt) VALUES ('epub', 'Dune', '', 10, 'v2:1-a', 1)",
            )
        }
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_10_11,
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            val book = runBlocking { db.phone().all() }.single()
            assertEquals("Dune", book.title)
            assertEquals(0L, book.linkedItemId)
            runBlocking { db.phone().setLinked(book.id, 1, 41) }
            assertEquals(41L, runBlocking { db.phone().get(book.id) }!!.linkedItemId)
        } finally {
            db.close()
        }
    }

    @Test fun `version 11 gains genres, language and needs review from the books that were opened`() {
        val file = folder.newFile("moreader11.db").also { it.delete() }
        createVersion(file, 11)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            val columns = "serverId, id, title, contributorsJson, kinds, missing, sortTitle, searchText, cachedAt"
            raw.execSQL("INSERT INTO works ($columns) VALUES (1, 1, 'Dune', '[]', ',epub,', 0, 'dune', 'dune', 1)")
            raw.execSQL("INSERT INTO works ($columns) VALUES (1, 2, 'Emma', '[]', ',epub,', 0, 'emma', 'emma', 1)")
            raw.execSQL(
                "INSERT INTO work_details (serverId, workId, language, publishedYear, cachedAt, genresJson, tagsJson, matchState) " +
                    "VALUES (1, 1, 'en', 1965, 1, '[\"science-fiction\",\"classics\"]', '[]', 'needs_review')",
            )
        }
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_11_12,
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            val opened = runBlocking { db.library().work(1, 1) }!!
            assertEquals(",science-fiction,classics,", opened.genres)
            assertEquals("en", opened.language)
            assertEquals(true, opened.needsReview)
            assertEquals(1965, opened.publishedYear)
            assertEquals(null, opened.addedAt)
            assertEquals(null, opened.authorSort)
            val listed = runBlocking { db.library().work(1, 2) }!!
            assertEquals(null, listed.genres)
            assertEquals(false, listed.needsReview)
        } finally {
            db.close()
        }
    }

    @Test fun `version 12 gains the series of the journal's books and keeps what was not sent`() {
        val file = folder.newFile("moreader12.db").also { it.delete() }
        createVersion(file, 12)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL("INSERT INTO journal_works (serverId, workId, title, authorsJson, gone) VALUES (1, 4, 'Akira', '[]', 1)")
            raw.execSQL(
                "INSERT INTO outbox (server_id, user_id, kind, payload_json, created_at, attempts, next_attempt_at) " +
                    "VALUES (1, 7, 'clipping_create', '{}', 1, 0, 0)",
            )
        }
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_12_13,
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            val work = runBlocking { db.journal().observeJournalWorks(1).first() }.single()
            assertEquals("Akira", work.title)
            assertEquals(true, work.gone)
            assertNull(work.seriesId)
            assertNull(work.comic)
            assertEquals(1, runBlocking { db.outbox().all(1, 7) }.size)
        } finally {
            db.close()
        }
    }

    @Test fun `version 13 gains the item a phone book was, and keeps the books`() {
        val file = folder.newFile("moreader13.db").also { it.delete() }
        createVersion(file, 13)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL(
                "INSERT INTO phone_books (id, kind, title, author, bytes, fingerprints, addedAt) VALUES (3, 'epub', 'Mine', '', 1, 'x', 5)",
            )
        }
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(
                    MoreaderDatabase.MIGRATION_13_14,
                    MoreaderDatabase.MIGRATION_14_15,
                    MoreaderDatabase.MIGRATION_15_16,
                    MoreaderDatabase.MIGRATION_16_17,
                ).allowMainThreadQueries()
                .build()
        try {
            val book = runBlocking { db.phone().all() }.single()
            assertEquals("Mine", book.title)
            assertEquals(0L, book.originItemId)
        } finally {
            db.close()
        }
    }

    @Test fun `version 14 gains the first failure of a waiting change, and keeps the changes`() {
        val file = folder.newFile("moreader14.db").also { it.delete() }
        createVersion(file, 14)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL(
                "INSERT INTO outbox (server_id, user_id, kind, payload_json, created_at, attempts, next_attempt_at) " +
                    "VALUES (1, 7, 'review_put', '{}', 1, 3, 9)",
            )
        }
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(MoreaderDatabase.MIGRATION_14_15, MoreaderDatabase.MIGRATION_15_16, MoreaderDatabase.MIGRATION_16_17)
                .allowMainThreadQueries()
                .build()
        try {
            val row = runBlocking { db.outbox().all(1, 7) }.single()
            assertEquals("review_put", row.kind)
            assertEquals(3, row.attempts)
            assertNull(row.firstFailedAt)
        } finally {
            db.close()
        }
    }

    @Test fun `version 15 gains how each book sounds and where the listener was, keeping the positions`() {
        val file = folder.newFile("moreader15.db").also { it.delete() }
        createVersion(file, 15)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL(
                "INSERT INTO progress (serverId, itemId, locatorJson, percent, positionS, updatedAt, changedAt) " +
                    "VALUES (1, 5, '{}', 40.0, 120.0, 10, 10)",
            )
        }
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(MoreaderDatabase.MIGRATION_15_16, MoreaderDatabase.MIGRATION_16_17)
                .allowMainThreadQueries()
                .build()
        try {
            // Room checks the new tables against the exported version 16 schema as it opens.
            val player = db.player()
            assertEquals(120.0, runBlocking { player.started(1) }.single().positionS!!, 0.0)
            assertNull(runBlocking { player.book(1, 5) })
            runBlocking { player.putBook(PlayerBookEntity(1, 5, 1.5f, true, false)) }
            assertEquals(1.5f, runBlocking { player.book(1, 5) }!!.speed, 0f)
            runBlocking { player.addMark(PlayMarkEntity(0, 1, 5, "jump", 30.0, 0.0, 1), 100, 5.0) }
            assertEquals(30.0, runBlocking { player.marks(1, 5) }.single().positionS, 0.0)
        } finally {
            db.close()
        }
    }

    @Test fun `version 16 gains the next volume and the other format in the continue row, keeping the row`() {
        val file = folder.newFile("moreader16.db").also { it.delete() }
        createVersion(file, 16)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { raw ->
            raw.execSQL(
                "INSERT INTO continue_entries (serverId, itemId, workId, kind, title, contributorsJson, percent, updatedAt, ord) " +
                    "VALUES (1, 5, 6, 'epub', 'Dune', '[]', 40.0, 10, 0)",
            )
        }
        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(MoreaderDatabase.MIGRATION_16_17)
                .allowMainThreadQueries()
                .build()
        try {
            val row = runBlocking { db.library().observeContinue(1).first() }.single()
            assertEquals("Dune", row.title)
            assertEquals(false, row.isNext)
            assertNull(row.otherItemId)
        } finally {
            db.close()
        }
    }
}
