package app.moreader.db

import android.content.Context
import android.database.sqlite.SQLiteDatabase
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.MoreaderDatabase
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

    private fun createVersion1(file: File) {
        val schema =
            Json
                .parseToJsonElement(File("schemas/app.moreader.data.db.MoreaderDatabase/1.json").readText())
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
        db.version = 1
        db.close()
    }

    @Test fun `version 1 migrates to the current version and keeps the cached works, with the comic fields empty`() {
        val file = folder.newFile("moreader.db").also { it.delete() }
        createVersion1(file)

        val context = ApplicationProvider.getApplicationContext<Context>()
        val db =
            Room
                .databaseBuilder(context, MoreaderDatabase::class.java, file.path)
                .addMigrations(MoreaderDatabase.MIGRATION_1_2)
                .allowMainThreadQueries()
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
}
