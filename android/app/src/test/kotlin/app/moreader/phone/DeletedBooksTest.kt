package app.moreader.phone

import app.moreader.data.api.ApiJson
import app.moreader.data.api.ChapterDto
import app.moreader.data.api.ContributorDto
import app.moreader.data.api.ItemDetailDto
import app.moreader.data.api.PageInfoDto
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.api.WorkDetailDto
import app.moreader.data.db.AnnotationEntity
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.PhoneBookEntity
import app.moreader.data.download.AdoptResult
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadManifest
import app.moreader.data.download.DownloadState
import app.moreader.data.download.ManifestFile
import app.moreader.data.download.RunResult
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadingDirection
import app.moreader.data.phone.DownloadKeeper
import app.moreader.data.phone.Fingerprint
import app.moreader.data.phone.KeepStep
import app.moreader.data.phone.LinkResult
import app.moreader.data.phone.PhoneIds
import app.moreader.data.phone.PhoneLinker
import app.moreader.data.repo.BookCache
import app.moreader.data.sync.SyncWriter
import app.moreader.support.AccountFixture
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import app.moreader.support.expectThrows
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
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
import org.robolectric.annotation.Config
import java.io.File
import java.io.IOException

/** Downloads of books the server deleted (ADR 0030): which stay, as what, and how they come back. */
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class DeletedBooksTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private var sourceCount = 0

    /** Saved with the server away: it waits in the outbox. */
    private suspend fun position(body: PutProgressRequestDto) {
        fake.broken = Broken.BadGateway
        a.progress.put(41, body)
        fake.broken = null
    }

    private fun deleted(vararg ids: Long) =
        fake.json("POST", "/api/v1/items/deleted", """{"item_ids":[${ids.joinToString(",")}]}""")

    private fun asked() = fake.requests.filter { it.url.encodedPath == "/api/v1/items/deleted" }

    private val books get() = runBlocking { a.phone.all() }

    private val PhoneBookEntity.itemId get() = PhoneIds.itemId(id)

    private fun bytes(seed: Int) = ByteArray(2_000) { (it * 7 + seed).toByte() }

    private fun detail(
        item: Long,
        kind: ItemKind,
        files: Int,
    ) = ItemDetailDto(
        item,
        5,
        "Dune",
        listOf(ContributorDto(1, "Frank Herbert", ContributorRole.Author)),
        1,
        kind,
        files.toLong(),
        false,
    )

    private val work =
        WorkDetailDto(5, "Dune", emptyList(), emptyList(), emptyList(), 1, 1, readingDirection = ReadingDirection.Rtl)

    /** A complete download of [item]: an ebook, or an audiobook of [tracks] files. */
    private suspend fun download(
        item: Long = 41,
        tracks: Int = 1,
    ) {
        val kind = if (tracks > 1) ItemKind.Audio else ItemKind.Epub
        val extension = if (tracks > 1) "m4b" else "epub"
        val files = mutableListOf<ManifestFile>()
        val sources =
            (1..tracks).map { n ->
                val id = item * 10 + n
                val source = folder.newFile("src-$id-${++sourceCount}").apply { writeBytes(bytes(n)) }
                files += ManifestFile(id, "Books/Part $n.$extension", "f$id.$extension", source.length(), "x")
                source to "f$id.$extension"
            }
        val chapters = if (tracks > 1) listOf(ChapterDto(0, "One", startS = 0.0)) else emptyList()
        val manifest =
            DownloadManifest(item, 5, kind.wire, detail(item, kind, tracks), work, files, chapters)
        assertEquals(AdoptResult.Adopted, a.downloads.adopt(manifest, sources, "Dune", null, null, null))
    }

    private suspend fun comic(item: Long = 41) {
        val sources = (0..1).map { folder.newFile("page-$item-$it").apply { writeBytes(bytes(it)) } to "p$it" }
        val pages = listOf(PageInfoDto(0, "0.jpg"), PageInfoDto(1, "1.jpg"))
        val manifest = DownloadManifest(item, 5, "comic", detail(item, ItemKind.Comic, 1), work, pages = pages)
        assertEquals(AdoptResult.Adopted, a.downloads.adopt(manifest, sources, "Dune", null, null, null))
    }

    private suspend fun queued(item: Long) =
        a.db.downloads().upsert(
            DownloadEntity(1, 7, item, 5, "epub", "Dune", null, null, DownloadState.QUEUED, 0, 0, 0, null, 0, 0),
        )

    private fun locator(file: Long? = null): JsonObject =
        buildJsonObject {
            put("href", "c1.xhtml")
            put("type", "application/xhtml+xml")
            if (file != null) put("file_id", file)
        }

    // ---- which stay ----

    @Test fun `only a deleted, complete download becomes a phone book`() =
        runBlocking {
            download(41)
            download(42)
            queued(43)
            deleted(41, 43)
            // 41 deleted, 42 access lost, 43 deleted but unfinished.
            assertEquals(listOf(42L), a.downloads.verifyAccess())
            assertEquals(listOf("Dune"), books.map { it.title })
            assertEquals(41L, books.single().originItemId)
            assertNull(a.downloads.row(41))
            assertNull(a.downloads.row(42))
            assertNull(a.downloads.row(43))
            assertEquals(1, asked().size)
        }

    @Test fun `a server without the route, old or not, removes as before`() =
        runBlocking {
            download(41)
            assertEquals(listOf(41L), a.downloads.verifyAccess()) // 404
            download(42)
            fake.json("POST", "/api/v1/items/deleted", """{"error":"method_not_allowed","message":"no"}""", 405)
            assertEquals(listOf(42L), a.downloads.verifyAccess())
            assertTrue(books.isEmpty())
        }

    @Test fun `without an answer nothing changes`() =
        runBlocking {
            download(41)
            fake.json("POST", "/api/v1/items/deleted", """{"error":"internal","message":"no"}""", 503)
            assertEquals(emptyList<Long>(), a.downloads.verifyAccess())
            a.downloads.onWorkGone(5)
            a.downloads.checkDeleted()
            fake.broken = Broken.Closed
            a.downloads.onItemGone(41)
            a.downloads.checkDeleted()
            assertEquals(DownloadState.COMPLETE, a.downloads.row(41)!!.state)
            assertTrue(books.isEmpty())
        }

    @Test fun `the check at a sync takes the deleted ones and leaves the rest, lost access too`() =
        runBlocking {
            download(41)
            download(42)
            deleted(41)
            a.downloads.checkDeleted()
            assertEquals(listOf(41L), books.map { it.originItemId })
            assertNotNull(a.downloads.row(42))
        }

    @Test fun `only the items asked about are dealt with after a delete`() =
        runBlocking {
            download(41)
            download(42)
            deleted(41)
            a.downloads.checkDeleted(listOf(41))
            assertEquals("""{"item_ids":[41]}""", asked().single().body!!.utf8())
            assertNotNull(a.downloads.row(42))
        }

    @Test fun `a failing download asks first`() =
        runBlocking {
            queued(41)
            fake.json("POST", "/api/v1/items/deleted", """{"error":"internal","message":"no"}""", 500)
            assertTrue(a.downloads.run(41) is RunResult.Retry)
            assertNotNull(a.downloads.row(41))
            deleted(41)
            assertEquals(RunResult.AccessLost, a.downloads.run(41))
            assertNull(a.downloads.row(41))
            assertTrue(books.isEmpty())
        }

    @Test fun `the copy left from opening a deleted book goes`() =
        runBlocking {
            val dir = BookCache.dirFor(a.context.cacheDir, 1).apply { mkdirs() }
            val gone = File(dir, "41-1-5.epub").apply { writeText("gone!") }
            val stays = File(dir, "42-2-5.epub").apply { writeText("stays") }
            deleted(41)
            a.downloads.checkDeleted()
            assertTrue(!gone.exists())
            assertTrue(stays.exists())
            assertTrue(books.isEmpty())
        }

    // ---- what goes along ----

    @Test fun `an ebook takes its position and marks, and what waited for the server is dropped`() =
        runBlocking {
            download()
            position(PutProgressRequestDto(locator(), 40.0, 500))
            a.annotations.highlight(41, locator(), "yellow", "mine")
            val removed = a.annotations.highlight(41, locator(), "green", "removed") as app.moreader.data.sync.MarkResult.Added
            a.annotations.remove(removed.id)
            assertTrue(
                a.db
                    .outbox()
                    .all(1, 7)
                    .isNotEmpty(),
            )
            deleted(41)

            a.downloads.checkDeleted()

            val book = books.single()
            assertEquals("Frank Herbert", book.author)
            assertEquals(1L to 7L, book.ownerServerId to book.ownerUserId)
            assertArrayEquals(
                bytes(1),
                a.phone
                    .bookFile(book.itemId)!!
                    .file
                    .readBytes(),
            )
            assertEquals(
                40.0,
                a.db
                    .personal()
                    .progress(PhoneIds.SERVER_ID, book.itemId)!!
                    .percent,
                0.0,
            )
            assertEquals(
                listOf("mine"),
                a.db
                    .personal()
                    .annotations(PhoneIds.SERVER_ID, book.itemId)
                    .map { it.note },
            )
            assertEquals(
                2,
                a.db
                    .personal()
                    .allAnnotations(PhoneIds.SERVER_ID, book.itemId)
                    .size,
            )
            assertTrue(
                a.db
                    .outbox()
                    .all(1, 7)
                    .isEmpty(),
            )
            assertEquals(Fingerprint.of(a.phone.bookFile(book.itemId)!!.file, "Part 1.epub"), book.fingerprints)
        }

    @Test fun `an audiobook keeps its files, chapters and the place in them`() =
        runBlocking {
            download(tracks = 2)
            position(PutProgressRequestDto(locator(file = 412), 10.0, 500, positionS = 33.0))
            deleted(41)
            a.downloads.checkDeleted()
            val book = books.single()
            val manifest = a.phone.manifest(book.itemId)!!
            assertEquals(listOf(1L, 2L), manifest.files.map { it.fileId })
            assertEquals(listOf("One"), manifest.chapters.map { it.title })
            assertEquals(2, book.fingerprints.lines().size)
            assertTrue(manifest.files.all { File(a.phone.dirOf(book.itemId), it.name).length() == it.size })
            val row = a.db.personal().progress(PhoneIds.SERVER_ID, book.itemId)!!
            assertEquals(JsonPrimitive(2), (ApiJson.parseToJsonElement(row.locatorJson) as JsonObject)["file_id"])
            assertEquals(33.0, row.positionS!!, 0.0)
        }

    @Test fun `a comic keeps its pages and reading direction`() =
        runBlocking {
            comic()
            deleted(41)
            a.downloads.checkDeleted()
            val book = books.single()
            val manifest = a.phone.manifest(book.itemId)!!
            assertEquals("comic", manifest.kind)
            assertEquals(2, manifest.pages.size)
            assertEquals(ReadingDirection.Rtl, manifest.work!!.readingDirection)
            assertArrayEquals(bytes(1), File(a.phone.dirOf(book.itemId), "p1").readBytes())
        }

    // ---- cut short ----

    private fun manager(
        keeper: DownloadKeeper = DownloadKeeper(a.phone, a.db, 1, 7),
    ) = DownloadManager(
        a.filesDir,
        a.db,
        a.api,
        a.fetcher,
        1,
        7,
        a.scheduler,
        { a.settings },
        isOpen = a.openBooks::isOpen,
        deletedCopies = keeper,
    )

    @Test fun `a run cut short at any step leaves a book, and the next one finishes`() =
        runBlocking {
            deleted(41)
            for (step in KeepStep.entries) {
                download()
                a.annotations.highlight(41, locator(), "yellow", "mine $step")
                val dies = DownloadKeeper(a.phone, a.db, 1, 7, checkpoint = { if (it == step) throw IOException("killed") })
                expectThrows<IOException> { manager(dies).checkDeleted() }
                // The download is whole, and nothing else is listed beside it.
                assertArrayEquals(
                    "$step",
                    bytes(1),
                    a.downloads
                        .bookFile(41)!!
                        .file
                        .readBytes(),
                )
                assertTrue("$step", books.all { it.linkedItemId == 41L })

                manager().checkDeleted()

                val book = books.single()
                assertNull("$step", a.downloads.row(41))
                assertArrayEquals(
                    "$step",
                    bytes(1),
                    a.phone
                        .bookFile(book.itemId)!!
                        .file
                        .readBytes(),
                )
                assertEquals(
                    "mine $step",
                    a.db
                        .personal()
                        .annotations(PhoneIds.SERVER_ID, book.itemId)
                        .single()
                        .note,
                )
                a.phone.erase(book.itemId)
                a.db.personal().deleteAnnotations(1)
            }
        }

    @Test fun `with no room the download stays as it is`() =
        runBlocking {
            download()
            deleted(41)
            val full =
                DownloadKeeper(a.phone, a.db, 1, 7, usableSpace = { 0 }, hardLink = { _, _ -> throw IOException("no links") })
            manager(full).checkDeleted()
            assertNotNull(a.downloads.bookFile(41))
            assertTrue(books.isEmpty())
        }

    @Test fun `an open book waits until it is closed`() =
        runBlocking {
            download()
            deleted(41)
            val close = a.openBooks.hold(41)
            a.downloads.checkDeleted()
            assertNotNull(a.downloads.row(41))
            assertTrue(books.isEmpty())
            close()
            a.downloads.checkDeleted()
            assertNull(a.downloads.row(41))
            assertEquals(1, books.size)
        }

    // ---- back again ----

    private fun linker() =
        PhoneLinker(a.api, a.phone, a.downloads, a.db, SyncWriter(a.outbox, 1, 7), a.fetcher, folder.newFolder(), a.openBooks::isOpen)

    private val itemJson =
        """{"id":41,"work_id":5,"work_title":"Dune","authors":[],"library_id":1,"kind":"epub","files_count":1,"missing":false}"""

    private fun restored(
        fingerprint: String?,
        vararg annotations: AnnotationEntity,
    ) {
        if (fingerprint != null) {
            fake.json(
                "GET",
                "/api/v1/items/by-fingerprint/$fingerprint",
                """{"file_id":411,"file_size":2000,"item":$itemJson}""",
            )
        }
        fake.json(
            "GET",
            "/api/v1/items/41/files",
            """[{"id":411,"path":"Books/Part 1.epub","size":2000,"missing":false,"content_type":"x","content_url":"/x"}]""",
        )
        fake.json(
            "GET",
            "/api/v1/items/41/annotations",
            annotations.joinToString(",", "[", "]") {
                """{"id":"${it.id}","item_id":41,"kind":"${it.kind}","locator":${it.locatorJson},"note":"${it.note}",""" +
                    """"color":"${it.color}","created_at":${it.createdAt},"updated_at":${it.updatedAt}}"""
            },
        )
    }

    private suspend fun waiting() =
        a.db
            .outbox()
            .all(1, 7)
            .map { it.kind }
            .sorted()

    @Test fun `a restored book is linked back without doubling its marks`() =
        runBlocking {
            download()
            a.annotations.highlight(41, locator(), "yellow", "same")
            a.annotations.highlight(41, locator(), "green", "edit me")
            a.annotations.highlight(41, locator(), "blue", "remove me")
            val server = a.db.personal().annotations(1, 41)
            deleted(41)
            a.downloads.checkDeleted()
            val book = books.single()
            val mine = a.db
                .personal()
                .annotations(PhoneIds.SERVER_ID, book.itemId)
                .associateBy { it.note }
            a.annotations.edit(mine.getValue("edit me").id, null, "edited")
            a.annotations.remove(mine.getValue("remove me").id)
            a.annotations.highlight(book.itemId, locator(), "pink", "new")
            restored(book.fingerprints, *server.toTypedArray())

            // Whatever the setting about new books says.
            linker().checkPending { false }

            assertTrue(books.isEmpty())
            assertNotNull(a.downloads.row(41))
            assertEquals(listOf("annotation_create", "annotation_delete", "annotation_update"), waiting())
            assertEquals(
                listOf("edited", "new", "same"),
                a.db
                    .personal()
                    .annotations(1, 41)
                    .map { it.note!! }
                    .sorted(),
            )
        }

    @Test fun `a restored comic is found by the item it was`() =
        runBlocking {
            comic()
            deleted(41)
            a.downloads.checkDeleted()
            val book = books.single()
            linker().checkPending { false } // still deleted
            assertEquals(1, books.size)

            restored(null)
            fake.json("GET", "/api/v1/items/41", itemJson.replace("epub", "comic"))
            fake.json("GET", "/api/v1/items/41/pages", """{"count":2,"pages":[{"index":0,"name":"0.jpg"},{"index":1,"name":"1.jpg"}]}""")
            assertEquals(LinkResult.Linked("Dune", 41), linker().link(book.itemId))
            assertTrue(books.isEmpty())
            assertNotNull(a.downloads.directory(41))
        }

    @Test fun `a book imported from this phone is not listed a second time`() =
        runBlocking {
            download()
            deleted(41)
            a.downloads.checkDeleted()
            val first = books.single()
            download()
            a.downloads.checkDeleted()
            assertEquals(listOf(first.id), books.map { it.id })
            assertNull(a.downloads.row(41))
            assertEquals(
                1,
                a.phone
                    .observe()
                    .first()
                    .size,
            )
        }
}
