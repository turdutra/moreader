package app.moreader.phone

import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadState
import app.moreader.data.download.ManifestFile
import app.moreader.data.phone.ImportSource
import app.moreader.data.phone.ImportState
import app.moreader.data.phone.LinkResult
import app.moreader.data.phone.LinkStep
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneIds
import app.moreader.data.phone.PhoneImporter
import app.moreader.data.phone.PhoneLinker
import app.moreader.data.phone.PhoneOwner
import app.moreader.data.sync.SyncWriter
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.PhoneFixtures
import app.moreader.support.expectThrows
import app.moreader.support.services
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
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
        linker = linker()
    }

    private val scratch by lazy { folder.newFolder("scratch") }

    private fun linker(
        downloads: DownloadManager = a.downloads,
        userId: Long = a.userId,
        stillSignedIn: () -> Boolean = { true },
        checkpoint: suspend (LinkStep) -> Unit = {},
    ) = PhoneLinker(
        a.api,
        books,
        downloads,
        a.db,
        SyncWriter(a.outbox, a.serverId, userId),
        a.fetcher,
        scratch,
        a.openBooks::isOpen,
        stillSignedIn = stillSignedIn,
        checkpoint = checkpoint,
    )

    private fun downloadsLinking(
        hardLink: (File, File) -> Unit,
        usableSpace: Long = Long.MAX_VALUE / 2,
    ) = DownloadManager(
        a.filesDir,
        a.db,
        a.api,
        a.fetcher,
        a.serverId,
        a.userId,
        a.scheduler,
        { a.settings },
        usableSpace = { usableSpace },
        isOpen = a.openBooks::isOpen,
        hardLink = hardLink,
    )

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private val me get() = PhoneOwner(a.serverId, a.userId)

    private fun add(
        vararg sources: ImportSource,
        owner: PhoneOwner? = me,
    ): PhoneBookEntity = runBlocking { books.import(sources.toList(), 0, 0, checkServer = true, owner).added.single() }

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

    private val quote =
        kotlinx.serialization.json.buildJsonObject {
            put("href", "OPS/text/c1.xhtml")
            put("type", "application/xhtml+xml")
            put("text", buildJsonObject { put("highlight", "a line worth keeping") })
        }

    /** A quote taken from a highlight, a page and a note edited afterwards, on a book that exists only on the phone. */
    private suspend fun clipped(row: PhoneBookEntity): String {
        val mark = (a.annotations.highlight(row.itemId, quote, "yellow") as app.moreader.data.sync.MarkResult.Added).id
        val kept = (a.clippings.saveQuote(row.itemId, quote, mark) as app.moreader.data.journal.ClipResult.Saved).id
        a.clippings.savePage(row.itemId, 3)
        a.clippings.setNote(kept, "later")
        return mark
    }

    @Test fun `clippings of a phone book stay on the phone, named after the book`() =
        runBlocking {
            val row = add(PhoneFixtures.source("book.epub"))
            clipped(row)
            assertTrue("nothing about a phone book is sent", fake.requests.isEmpty() && outboxKinds().isEmpty())
            // In the book's own count, and in the Journal's clippings under the book's title.
            assertEquals(
                2,
                a.clippings
                    .observeItem(row.itemId)
                    .first()
                    .size,
            )
            val shown = a.journal.observe().first()
            assertEquals(2, shown.clippings.size)
            assertEquals(row.title, shown.book(row.itemId).title)
            // Another login on this phone does not send them either.
            assertTrue(
                a.db
                    .journal()
                    .clippingsOfItem(a.serverId, row.itemId)
                    .isEmpty(),
            )
            a.clippings.remove(
                a.clippings
                    .observeItem(row.itemId)
                    .first()
                    .last()
                    .id,
            )
            assertTrue(outboxKinds().isEmpty())
            assertEquals(
                1,
                a.clippings
                    .observeItem(row.itemId)
                    .first()
                    .size,
            )
        }

    @Test fun `linking moves the clippings with the notes, and a second run does not double them`() =
        runBlocking {
            val row = add(PhoneFixtures.source("book.epub"))
            val mark = clipped(row)
            val size = PhoneFixtures.file("book.epub").length()
            match(row, 0, 11, size, itemJson("epub", 1))
            files(Triple(11L, "Books/Real Name.epub", size))

            expectThrows<Killed> { dyingAt(LinkStep.Migrated).link(row.itemId) }
            assertEquals(LinkResult.Linked("Server title", 41), linker().link(row.itemId))

            val moved = a.db.journal().clippingsOfItem(a.serverId, 41)
            assertEquals(2, moved.size)
            assertTrue(moved.all { it.workId == 9L && it.serverId == a.serverId })
            val quoted = moved.single { it.kind == "quote" }
            assertEquals("later", quoted.note)
            val highlight = a.db
                .personal()
                .annotations(a.serverId, 41)
                .single()
            // The quote points at the highlight it was taken from, which has its new id.
            assertEquals(highlight.id, quoted.sourceHighlightId)
            assertTrue(mark != highlight.id)
            assertEquals(listOf("annotation_create", "clipping_create", "clipping_create"), outboxKinds())
            assertTrue(
                a.db
                    .journal()
                    .clippingsOfItem(PhoneIds.SERVER_ID, row.itemId)
                    .isEmpty(),
            )
            // And they go out like any other, for the server's item.
            fake.json(
                "POST",
                "/api/v1/items/41/annotations",
                """{"id":"x","item_id":41,"kind":"highlight","locator":{},"created_at":1,"updated_at":1}""",
            )
            fake.on("POST", "/api/v1/items/41/clippings") { FakeServer.jsonResponse("""{"error":"later"}""", 503) }
            a.drain()
            assertTrue(fake.requests.any { it.method == "POST" && it.url.encodedPath == "/api/v1/items/41/clippings" })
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

    @Test fun `an answer this app cannot read leaves the book as it is`() =
        runBlocking {
            val row = add(PhoneFixtures.source("book.epub"))
            fake.json("GET", "/api/v1/items/by-fingerprint/${row.fingerprints}", """{"of":"another version"}""")
            assertEquals(LinkResult.Failed, linker.link(row.itemId))
            linker.checkPending() // as every sync does
            assertNotNull(books.get(row.itemId))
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
                PutProgressRequestDto(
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
            val importer = PhoneImporter(scope, books, { settings }, { 0 }, { linker }, { me })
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

    // ---- a link that is cut short (a killed process) ----

    private class Killed : Error()

    private val tracks = listOf("track1.mp3", "track2.mp3")

    /** A finished two-track audiobook with a position and a bookmark, and a server that has it. */
    private fun listened(finishedReads: String = "[]"): PhoneBookEntity =
        runBlocking {
            val row = add(PhoneFixtures.source("track1.mp3"), PhoneFixtures.source("track2.mp3"))
            val sizes = tracks.map { PhoneFixtures.file(it).length() }
            sizes.forEachIndexed { i, size -> match(row, i, 11L + i, size, itemJson("audio", 2)) }
            files(Triple(11L, "a/1.mp3", sizes[0]), Triple(12L, "a/2.mp3", sizes[1]))
            fake.json("GET", "/api/v1/works/9/reads", finishedReads)
            val at =
                buildJsonObject {
                    put("type", "audio")
                    put("position_s", 3.0)
                    put("file_id", 2)
                }
            a.progress.put(row.itemId, PutProgressRequestDto(at, 40.0, 500, positionS = 3.0))
            a.annotations.bookmark(row.itemId, at, "keep me")
            books.setFinished(row.itemId, true)
            row
        }

    private suspend fun assertPhoneBookIntact(row: PhoneBookEntity) {
        assertNotNull(books.get(row.itemId))
        val files = books.manifest(row.itemId)!!.files
        assertEquals(tracks.size, files.size)
        files.zip(tracks).forEach { (file, fixture) ->
            assertArrayEquals(PhoneFixtures.file(fixture).readBytes(), File(books.dirOf(row.itemId), file.name).readBytes())
        }
        assertEquals(
            "keep me",
            a.db
                .personal()
                .annotations(PhoneIds.SERVER_ID, row.itemId)
                .single()
                .note,
        )
        assertEquals(
            40.0,
            a.db
                .personal()
                .progress(PhoneIds.SERVER_ID, row.itemId)!!
                .percent,
            0.0,
        )
    }

    private suspend fun assertLinked(row: PhoneBookEntity) {
        val download = a.downloads.directory(41)!!
        a.downloads.manifest(41)!!.files.zip(tracks).forEach { (file, fixture) ->
            assertArrayEquals(PhoneFixtures.file(fixture).readBytes(), File(download, file.name).readBytes())
        }
        assertEquals(
            "keep me",
            a.db
                .personal()
                .annotations(a.serverId, 41)
                .single()
                .note,
        )
        assertTrue(
            "\"file_id\":12" in a.db
                .personal()
                .progress(a.serverId, 41)!!
                .locatorJson,
        )
        assertEquals(
            "finished",
            a.db
                .personal()
                .readsOf(a.serverId, 9)
                .single()
                .status,
        )
        assertEquals(listOf("annotation_create", "progress_put", "read_create"), outboxKinds().sorted())
        assertNull(books.get(row.itemId))
        assertTrue(!books.dirOf(row.itemId).exists())
        assertTrue(
            a.db
                .personal()
                .annotations(PhoneIds.SERVER_ID, row.itemId)
                .isEmpty(),
        )
    }

    /** Runs [cutShort], which dies, then the next try: nothing is lost in between and nothing is doubled after. */
    private fun interrupted(
        downloadRemoved: Boolean = false,
        cutShort: () -> PhoneLinker,
    ) = runBlocking {
        val row = listened()
        val dying = cutShort()

        expectThrows<Killed> { dying.link(row.itemId) }

        assertPhoneBookIntact(row)
        // A sign-out or the server's "no" removes the download: the phone's copy is not part of it.
        if (downloadRemoved) {
            a.downloads.deleteAll()
            assertPhoneBookIntact(row)
        }
        assertEquals(LinkResult.Linked("Server title", 41), linker().link(row.itemId))
        assertLinked(row)
    }

    private fun dyingAt(file: Int): PhoneLinker {
        var placed = 0
        return linker(
            downloadsLinking({ from, to ->
                if (placed++ == file) throw Killed()
                from.copyTo(to)
            }),
        )
    }

    private fun dyingAt(step: LinkStep) = linker(checkpoint = { if (it == step) throw Killed() })

    @Test fun `killed before the first file is in place`() = interrupted { dyingAt(file = 0) }

    @Test fun `killed with one file of two in place`() = interrupted { dyingAt(file = 1) }

    @Test fun `killed once the download is complete`() = interrupted { dyingAt(LinkStep.Downloaded) }

    @Test fun `killed with the download complete, which is then removed`() =
        interrupted(downloadRemoved = true) { dyingAt(LinkStep.Downloaded) }

    @Test fun `killed after the notes moved`() = interrupted { dyingAt(LinkStep.Migrated) }

    @Test fun `killed after the notes moved, and the download removed`() =
        interrupted(downloadRemoved = true) { dyingAt(LinkStep.Migrated) }

    @Test fun `a second run keeps what was changed on the server's copy since the first`() =
        runBlocking {
            val row = listened()
            expectThrows<Killed> { dyingAt(LinkStep.Migrated).link(row.itemId) }
            val copy = a.db
                .personal()
                .annotations(a.serverId, 41)
                .single()
            a.seconds += 100
            a.annotations.edit(copy.id, null, "edited later")

            linker().link(row.itemId)

            assertEquals(
                "edited later",
                a.db
                    .personal()
                    .annotations(a.serverId, 41)
                    .single()
                    .note,
            )
        }

    @Test fun `without hard links the files are copied, and without room nothing changes`() =
        runBlocking {
            val row = listened()
            val refused: (File, File) -> Unit = { _, _ -> throw java.io.IOException("no hard links") }

            assertEquals(LinkResult.NoSpace, linker(downloadsLinking(refused, usableSpace = 0)).link(row.itemId))
            assertPhoneBookIntact(row)
            assertNull(a.downloads.row(41))

            assertEquals(LinkResult.Linked("Server title", 41), linker(downloadsLinking(refused)).link(row.itemId))
            assertLinked(row)
        }

    @Test fun `a download that does not verify leaves the phone book as it was`() =
        runBlocking {
            val row = listened()
            val broken = downloadsLinking({ _, to -> to.writeBytes(ByteArray(1)) })

            assertEquals(LinkResult.Failed, linker(broken).link(row.itemId))

            assertPhoneBookIntact(row)
            assertNull(a.downloads.row(41))
        }

    @Test fun `a book that is opened while it is being linked is not erased`() =
        runBlocking {
            val row = listened()
            var release: () -> Unit = {}
            val opening = linker(checkpoint = { if (it == LinkStep.Downloaded) release = a.openBooks.hold(row.itemId) })

            assertEquals(LinkResult.Busy, opening.link(row.itemId))
            assertPhoneBookIntact(row)

            release()
            assertEquals(LinkResult.Linked("Server title", 41), linker().link(row.itemId))
            assertLinked(row)
        }

    @Test fun `one track of a downloaded two-track audiobook does not become the whole book`() =
        runBlocking {
            val row = add(PhoneFixtures.source("track1.mp3"))
            val size = PhoneFixtures.file("track1.mp3").length()
            match(row, 0, 11, size, itemJson("audio", 2))
            files(Triple(11L, "a/1.mp3", size), Triple(12L, "a/2.mp3", 5L))
            // The server's book is on the phone already, both tracks.
            val one = folder.newFile().apply { writeBytes(ByteArray(3)) }
            val two = folder.newFile().apply { writeBytes(ByteArray(5)) }
            val manifest =
                DownloadManifest(
                    41,
                    9,
                    "audio",
                    files =
                        listOf(
                            ManifestFile(11, "a/1.mp3", "f11.mp3", 3, "audio/mpeg"),
                            ManifestFile(12, "a/2.mp3", "f12.mp3", 5, "audio/mpeg"),
                        ),
                )
            a.downloads.adopt(manifest, listOf(one to "f11.mp3", two to "f12.mp3"), "Server title", null, null, null)
            a.progress.put(row.itemId, PutProgressRequestDto(locator, 90.0, 500))

            assertEquals(LinkResult.Different, linker.link(row.itemId))

            assertNotNull(books.bookFile(row.itemId))
            assertNull(a.db.personal().progress(a.serverId, 41))
        }

    @Test fun `a finished book is not finished again when the work already is`() =
        runBlocking {
            val read = """[{"id":3,"work_id":9,"status":"finished","created_at":1,"updated_at":1,"finished_on":"2020-01-01"}]"""
            val row = listened(finishedReads = read)

            linker.link(row.itemId)

            assertTrue("read_create" !in outboxKinds())
        }

    @Test fun `the finished read carries the day the book was marked`() =
        runBlocking {
            val row = listened()
            val marked = books.get(row.itemId)!!.finishedAt

            linker.link(row.itemId)

            val day = java.time.Instant
                .ofEpochMilli(marked)
                .atZone(java.time.ZoneOffset.UTC)
                .toLocalDate()
                .toString()
            assertEquals(
                day,
                a.db
                    .personal()
                    .readsOf(a.serverId, 9)
                    .single()
                    .finishedOn,
            )
        }

    // ---- whose check it is ----

    @Test fun `a pending check is only made for the account that added the book`() =
        runBlocking {
            add(PhoneFixtures.source("book.epub"))
            add(PhoneFixtures.source("doc.pdf"), owner = null)

            linker(userId = 8).checkPending()
            linker(stillSignedIn = { false }).checkPending()
            assertTrue("another account, or signed out: nothing is sent", fake.requests.isEmpty())
            assertEquals(1, books.all().count { it.checkServer })

            // Another account may ask by hand; its answer does not settle the first account's check.
            val mine = PhoneIds.itemId(books.all().single { it.checkServer }.id)
            assertEquals(LinkResult.NotFound, linker(userId = 8).link(mine))
            assertEquals(1, books.all().count { it.checkServer })
            fake.requests.clear()

            linker.checkPending()
            assertEquals("only the book this account added", 1, fake.requests.size)
        }

    @Test fun `turning the check off while files are copied stops the look-up`() =
        runBlocking {
            var asked = 0
            val scope = CoroutineScope(SupervisorJob())
            // On when the import starts, off by the time the copy is done.
            val importer =
                PhoneImporter(
                    scope,
                    books,
                    { DownloadSettings(checkPhoneBooks = asked++ == 0) },
                    { 0 },
                    { linker },
                    { me },
                )
            try {
                importer.start { listOf(PhoneFixtures.source("book.epub")) }.join()

                assertTrue(fake.requests.isEmpty())
                assertEquals(false, books.all().single().checkServer)
            } finally {
                scope.cancel()
            }
        }

    @Test fun `a link cut short once the download exists shows the server's book, not both`() =
        runBlocking {
            val row = listened()
            val local = a.services(books).localBooks!!
            expectThrows<Killed> { dyingAt(LinkStep.Downloaded).link(row.itemId) }

            assertEquals(listOf("Server title"), local.onThisPhone().first().map { it.title })
            assertEquals(emptyList<String>(), local.phoneBooks().first().map { it.title })

            // The download goes (removed, or access lost): the phone's copy is the book again.
            a.downloads.deleteAll()
            assertEquals(listOf("The Phone Sessions"), local.onThisPhone().first().map { it.title })
        }
}
