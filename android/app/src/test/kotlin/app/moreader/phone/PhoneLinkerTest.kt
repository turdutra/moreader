package app.moreader.phone

import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadState
import app.moreader.data.phone.ImportSource
import app.moreader.data.phone.ImportState
import app.moreader.data.phone.LinkResult
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneIds
import app.moreader.data.phone.PhoneImporter
import app.moreader.data.phone.PhoneLinker
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.PhoneFixtures
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

/** Linking a book from the phone to the server's copy (ADR 0024), against a scripted server. */
@RunWith(RobolectricTestRunner::class)
class PhoneLinkerTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private lateinit var books: PhoneBooks
    private lateinit var linker: PhoneLinker

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        books = PhoneBooks(a.filesDir, a.db, Media3AudioTags(a.context), isOpen = a.openBooks::isOpen, pdfCover = { null })
        linker =
            PhoneLinker(
                a.api,
                books,
                a.downloads,
                a.db.personal(),
                a.writer,
                a.fetcher,
                folder.newFolder("scratch"),
                a.openBooks::isOpen,
            )
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private fun add(vararg sources: ImportSource): PhoneBookEntity =
        runBlocking { books.import(sources.toList(), 0, 0, checkServer = true).added.single() }

    private val PhoneBookEntity.itemId get() = PhoneIds.itemId(id)

    private fun itemJson(
        kind: String,
        files: Int,
    ) = """{"id":41,"work_id":9,"work_title":"Server title","authors":[],"library_id":1,"kind":"$kind",""" +
        """"files_count":$files,"missing":false}"""

    private fun match(
        row: PhoneBookEntity,
        line: Int,
        fileId: Long,
        size: Long,
        item: String,
    ) = fake.json(
        "GET",
        "/api/v1/items/by-fingerprint/${row.fingerprints.lines()[line]}",
        """{"file_id":$fileId,"file_size":$size,"item":$item}""",
    )

    private fun files(vararg files: Triple<Long, String, Long>) =
        fake.json(
            "GET",
            "/api/v1/items/41/files",
            files.joinToString(",", "[", "]") { (id, path, size) ->
                """{"id":$id,"path":"$path","size":$size,"missing":false,"content_type":"x","content_url":"/api/v1/files/$id/content"}"""
            },
        )

    private fun outboxKinds() = runBlocking {
        a.db
            .outbox()
            .all(a.serverId, a.userId)
            .map { it.kind }
    }

    private val locator =
        buildJsonObject {
            put("href", "OPS/text/c1.xhtml")
            put("type", "application/xhtml+xml")
        }

    @Test fun `a book the server has becomes its download, with what was read and marked here`() =
        runBlocking {
            val row = add(PhoneFixtures.source("book.epub"))
            a.progress.put(
                row.itemId,
                app.moreader.data.api
                    .PutProgressRequestDto(locator, 40.0, 500),
            )
            a.annotations.highlight(row.itemId, locator, "yellow", "mine")
            assertTrue("nothing about a phone book is sent", fake.requests.isEmpty() && outboxKinds().isEmpty())
            val size = PhoneFixtures.file("book.epub").length()
            match(row, 0, 11, size, itemJson("epub", 1))
            files(Triple(11L, "Books/Real Name.epub", size))

            assertEquals(LinkResult.Linked("Server title", 41), linker.link(row.itemId))

            val download = a.downloads.row(41)!!
            assertEquals(DownloadState.COMPLETE, download.state)
            assertEquals("Server title", download.title)
            val book = a.downloads.bookFile(41)!!
            assertEquals("Real Name.epub", book.sourceName)
            assertArrayEquals(PhoneFixtures.file("book.epub").readBytes(), book.file.readBytes())
            assertNull(books.get(row.itemId))
            assertTrue(!books.dirOf(row.itemId).exists())
            assertEquals(
                40.0,
                a.db
                    .personal()
                    .progress(a.serverId, 41)!!
                    .percent,
                0.0,
            )
            assertNull(a.db.personal().progress(PhoneIds.SERVER_ID, row.itemId))
            assertEquals(
                "mine",
                a.db
                    .personal()
                    .annotations(a.serverId, 41)
                    .single()
                    .note,
            )
            assertTrue(
                a.db
                    .personal()
                    .annotations(PhoneIds.SERVER_ID, row.itemId)
                    .isEmpty(),
            )
            assertEquals(listOf("progress_put", "annotation_create"), outboxKinds())
        }

    @Test fun `without a match only the fingerprint was sent and the book stays`() =
        runBlocking {
            val row = add(PhoneFixtures.source("book.epub"))

            assertEquals(LinkResult.NotFound, linker.link(row.itemId))

            assertEquals(
                listOf("/api/v1/items/by-fingerprint/${row.fingerprints}"),
                fake.requests.map { it.url.encodedPath },
            )
            assertEquals(false, books.get(row.itemId)!!.checkServer)
            assertNotNull(books.bookFile(row.itemId))
        }

    @Test fun `with the server away it is asked again later`() =
        runBlocking {
            val row = add(PhoneFixtures.source("book.epub"))
            fake.stop()

            assertEquals(LinkResult.Offline, linker.link(row.itemId))
            assertEquals(true, books.get(row.itemId)!!.checkServer)
        }

    @Test fun `an open book is not moved under the reader`() =
        runBlocking {
            val row = add(PhoneFixtures.source("book.epub"))
            val release = a.openBooks.hold(row.itemId)
            assertEquals(LinkResult.Busy, linker.link(row.itemId))
            release()
            assertTrue(fake.requests.isEmpty())
        }

    @Test fun `an MP3 with other tags links, and is not fetched again for its size`() =
        runBlocking {
            val row = add(PhoneFixtures.source("track1-retagged.mp3"))
            val server = PhoneFixtures.file("track1.mp3").length()
            match(row, 0, 11, server, itemJson("audio", 1))
            files(Triple(11L, "a/01.mp3", server))
            a.progress.put(
                row.itemId,
                app.moreader.data.api.PutProgressRequestDto(
                    buildJsonObject {
                        put("type", "audio")
                        put("position_s", 12.0)
                        put("file_id", 1)
                    },
                    10.0,
                    500,
                    positionS = 12.0,
                ),
            )

            assertEquals(LinkResult.Linked("Server title", 41), linker.link(row.itemId))

            val file = a.downloads
                .manifest(41)!!
                .files
                .single()
            assertEquals(PhoneFixtures.file("track1-retagged.mp3").length(), file.size)
            assertEquals(server, file.serverSize)
            assertTrue(a.downloads.checkForUpdates().isEmpty())
            assertTrue(
                "the position names the server's file",
                "\"file_id\":11" in a.db
                    .personal()
                    .progress(1, 41)!!
                    .locatorJson,
            )
        }

    @Test fun `an audiobook with other tracks than the server's stays on the phone`() =
        runBlocking {
            val row = add(PhoneFixtures.source("track1.mp3"), PhoneFixtures.source("track2.mp3"))
            match(row, 0, 11, 1, itemJson("audio", 3))
            match(row, 1, 12, 1, itemJson("audio", 3))
            files(Triple(11L, "a/1.mp3", 1L), Triple(12L, "a/2.mp3", 1L), Triple(13L, "a/3.mp3", 1L))

            assertEquals(LinkResult.Different, linker.link(row.itemId))
            assertEquals(2, books.manifest(row.itemId)!!.files.size)
            assertNull(a.downloads.row(41))
        }

    @Test fun `a comic links page by page`() =
        runBlocking {
            val row = add(PhoneFixtures.source("comic.cbz"))
            match(row, 0, 11, PhoneFixtures.file("comic.cbz").length(), itemJson("comic", 1))
            files(Triple(11L, "c/comic.cbz", PhoneFixtures.file("comic.cbz").length()))
            fake.json(
                "GET",
                "/api/v1/items/41/pages",
                """{"count":3,"pages":[{"index":0,"name":"1.png"},{"index":1,"name":"2.png"},{"index":2,"name":"10.png"}]}""",
            )
            a.bookmarks.toggle(row.itemId, 2, 3)

            assertEquals(LinkResult.Linked("Server title", 41), linker.link(row.itemId))

            val dir: File = a.downloads.directory(41)!!
            assertTrue((0..2).all { File(dir, "p$it").length() > 0 })
            assertEquals(listOf("bookmark_create"), outboxKinds())
        }

    @Test fun `a new book is looked up only while the setting is on`() =
        runBlocking {
            var settings = DownloadSettings(checkPhoneBooks = false)
            val scope = CoroutineScope(SupervisorJob())
            val importer = PhoneImporter(scope, books, { settings }, { 0 }, { linker })
            try {
                importer.start { listOf(PhoneFixtures.source("book.epub")) }.join()
                assertTrue("off: nothing is sent", fake.requests.isEmpty())
                assertEquals(false, books.all().single().checkServer)

                settings = DownloadSettings()
                importer.start { listOf(PhoneFixtures.source("doc.pdf")) }.join()

                val added = (importer.state.value as ImportState.Done).summary.added.single()
                assertEquals(
                    "on: the new book's fingerprint and nothing else",
                    listOf("GET /api/v1/items/by-fingerprint/${added.fingerprints}"),
                    fake.requests.map { "${it.method} ${it.url.encodedPath}" },
                )
            } finally {
                scope.cancel()
            }
        }
}
