package app.moreader.download

import app.moreader.data.download.DownloadError
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadState
import app.moreader.data.download.EnqueueResult
import app.moreader.data.download.RunResult
import app.moreader.data.download.isNoSpace
import app.moreader.support.AccountFixture
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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

/** Downloads for offline use (ADR 0015): the plan, the limits, the job, resuming, integrity, access loss, isolation. */
@RunWith(RobolectricTestRunner::class)
class DownloadManagerTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private lateinit var filesDir: File

    private val track1 = ByteArray(3000) { (it * 3).toByte() }
    private val track2 = ByteArray(2000) { (it * 5).toByte() }
    private val epub = ByteArray(4000) { (it * 11).toByte() }

    @Before fun setUp() {
        fake.start()
        filesDir = folder.newFolder("files")
        a = AccountFixture(fake, filesDir)
        routes()
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private fun bytes(
        data: ByteArray,
        etag: String,
    ) = { _: mockwebserver3.RecordedRequest ->
        MockResponse
            .Builder()
            .code(200)
            .addHeader("ETag", etag)
            .body(Buffer().write(data))
            .build()
    }

    private fun workJson(
        id: Long,
        items: String,
    ) = """{"id":$id,"title":"Work $id","authors":[{"id":1,"name":"Someone","role":"author"}],"items":[$items],""" +
        """"locked_fields":[],"created_at":1,"updated_at":2,"cover_url":"/api/v1/works/$id/cover"}"""

    private fun itemJson(
        id: Long,
        work: Long,
        kind: String,
        files: Int,
    ) = """{"id":$id,"work_id":$work,"work_title":"Work $work","authors":[],"library_id":1,"kind":"$kind","files_count":$files,""" +
        """"missing":false,"cover_url":"/api/v1/works/$work/cover"}"""

    private fun fileJson(
        id: Long,
        path: String,
        size: Int,
        type: String,
    ) = """{"id":$id,"path":"$path","size":$size,"missing":false,"content_type":"$type","content_url":"/api/v1/files/$id/content"}"""

    private fun routes() {
        // an audiobook: work 5, item 20, two files
        fake.json(
            "GET",
            "/api/v1/works/5",
            workJson(5, """{"id":20,"library_id":1,"kind":"audio","files_count":2,"missing":false,"added_at":1}"""),
        )
        fake.json("GET", "/api/v1/items/20", itemJson(20, 5, "audio", 2))
        fake.json(
            "GET",
            "/api/v1/items/20/files",
            "[${fileJson(1, "Dune/01.mp3", track1.size, "audio/mpeg")},${fileJson(2, "Dune/02.mp3", track2.size, "audio/mpeg")}]",
        )
        fake.json("GET", "/api/v1/items/20/chapters", """[{"position":0,"title":"One","start_s":0.0}]""")
        fake.on("GET", "/api/v1/files/1/content", bytes(track1, "\"t1\""))
        fake.on("GET", "/api/v1/files/2/content", bytes(track2, "\"t2\""))
        fake.on("GET", "/api/v1/works/5/cover", bytes(byteArrayOf(1, 2, 3), "\"c\""))
        // an ebook: work 6, item 21
        fake.json(
            "GET",
            "/api/v1/works/6",
            workJson(6, """{"id":21,"library_id":1,"kind":"epub","files_count":1,"missing":false,"added_at":1}"""),
        )
        fake.json("GET", "/api/v1/items/21", itemJson(21, 6, "epub", 1))
        fake.json("GET", "/api/v1/items/21/files", "[${fileJson(3, "Dune/Dune.epub", epub.size, "application/epub+zip")}]")
        fake.on("GET", "/api/v1/files/3/content", bytes(epub, "\"e1\""))
        fake.on("GET", "/api/v1/works/6/cover", bytes(byteArrayOf(9), "\"c\""))
        // a comic: work 7, item 30, three pages
        fake.json(
            "GET",
            "/api/v1/works/7",
            workJson(7, """{"id":30,"library_id":1,"kind":"comic","files_count":1,"missing":false,"added_at":1}"""),
        )
        fake.json("GET", "/api/v1/items/30", itemJson(30, 7, "comic", 1))
        fake.json("GET", "/api/v1/items/30/files", "[${fileJson(4, "Manga/v1.cbz", 9000, "application/vnd.comicbook+zip")}]")
        comicPages()
        for (i in 0..2) fake.on("GET", "/api/v1/items/30/pages/$i", bytes(ByteArray(500 + i) { i.toByte() }, "\"p$i\""))
        fake.on("GET", "/api/v1/works/7/cover", bytes(byteArrayOf(7), "\"c\""))
    }

    private fun comicPages() =
        fake.json(
            "GET",
            "/api/v1/items/30/pages",
            """{"count":3,"pages":[{"index":0,"name":"a.jpg","width":800,"height":1200},{"index":1,"name":"b.jpg"},{"index":2,"name":"c.jpg"}]}""",
        )

    private suspend fun download(
        workId: Long,
        only: Long? = null,
    ): List<Long> {
        val plan = a.downloads.plan(listOf(workId), only)
        assertTrue(a.downloads.enqueue(plan) is EnqueueResult.Queued)
        return plan.items.map { it.itemId }
    }

    @Test fun `an audiobook is planned with its size, queued as urgent, downloaded and then plays from disk`() =
        runBlocking {
            val plan = a.downloads.plan(listOf(5))
            assertEquals(listOf(20L), plan.items.map { it.itemId })
            assertEquals((track1.size + track2.size).toLong(), plan.totalBytes)

            assertEquals(EnqueueResult.Queued(1), a.downloads.enqueue(plan))
            assertEquals(listOf(Triple(1L, 7L, 20L)), a.scheduler.scheduled)
            assertEquals(listOf(true), a.scheduler.expedited)
            assertEquals(
                DownloadState.QUEUED,
                a.db
                    .downloads()
                    .get(1, 7, 20)!!
                    .state,
            )

            val reported = mutableListOf<Long>()
            assertEquals(RunResult.Complete, a.downloads.run(20) { done, _ -> reported += done })

            val row = a.db.downloads().get(1, 7, 20)!!
            assertEquals(DownloadState.COMPLETE, row.state)
            assertTrue(row.bytes >= plan.totalBytes)
            assertEquals((track1.size + track2.size).toLong(), reported.last())
            val dir = DownloadLayout.itemDir(filesDir, 1, 7, 20)
            assertArrayEquals(track1, File(dir, "f1.mp3").readBytes())
            assertArrayEquals(track2, File(dir, "f2.mp3").readBytes())
            val manifest = a.downloads.manifest(20)!!
            assertEquals(listOf("f1.mp3", "f2.mp3"), manifest.files.map { it.name })
            assertEquals(listOf("\"t1\"", "\"t2\""), manifest.files.map { it.etag })
            assertEquals("One", manifest.chapters.single().title)
            assertEquals("Work 5", manifest.item!!.workTitle)
            assertNotNull(a.downloads.coverFile(20))
            assertEquals(dir, a.downloads.directory(20))
        }

    private suspend fun state(item: Long) = a.db
        .downloads()
        .get(1, 7, item)
        ?.state

    @Test fun `an answer this app cannot read is a failure like any other, not a download that runs for ever`() =
        runBlocking {
            download(6)
            fake.json("GET", "/api/v1/items/21", """{"of":"another version"}""")
            assertEquals(RunResult.Retry(DownloadError.UNREADABLE_ANSWER), a.downloads.run(21))
            assertEquals(DownloadState.QUEUED, state(21))
        }

    @Test fun `a complete download whose files are damaged is fetched again, only what is missing`() =
        runBlocking {
            download(5)
            a.downloads.run(20)
            val dir = DownloadLayout.itemDir(filesDir, 1, 7, 20)
            File(dir, "f2.mp3").writeBytes(ByteArray(0)) // what a phone that lost its power leaves
            a.scheduler.scheduled.clear()
            fake.requests.clear()

            assertNull(a.downloads.manifest(20))

            assertEquals(DownloadState.QUEUED, state(20))
            assertEquals(listOf(Triple(1L, 7L, 20L)), a.scheduler.scheduled)
            assertEquals(RunResult.Complete, a.downloads.run(20))
            assertArrayEquals(track2, File(dir, "f2.mp3").readBytes())
            assertEquals(0, fake.requests.count { it.url.encodedPath == "/api/v1/files/1/content" })
            assertNotNull(a.downloads.manifest(20))
        }

    @Test fun `files whose download is gone are cleared at the next start, the others stay`() =
        runBlocking {
            download(6)
            a.downloads.run(21)
            val left = DownloadLayout.itemDir(filesDir, 1, 7, 99).apply { mkdirs() }
            File(left, "f1.epub").writeText("a removal the app did not live to finish")
            val other = DownloadLayout.itemDir(filesDir, 1, 8, 99).apply { mkdirs() }

            a.downloads.repair()

            assertFalse(left.exists())
            assertTrue("another account's are its own", other.exists())
            assertNotNull(a.downloads.bookFile(21))
        }

    @Test fun `a full phone is told from a network that fails`() {
        val full = java.io.IOException("write failed", android.system.ErrnoException("write", android.system.OsConstants.ENOSPC))
        assertTrue(java.io.IOException("copy", full).isNoSpace())
        assertFalse(
            java.io.IOException("write failed", android.system.ErrnoException("write", android.system.OsConstants.EPIPE)).isNoSpace(),
        )
        assertFalse(java.net.SocketTimeoutException().isNoSpace())
    }

    @Test fun `progress is told by the clock, not for every piece that arrives`() =
        runBlocking {
            val large = ByteArray(8 * 1024 * 1024) { it.toByte() }
            fake.json("GET", "/api/v1/items/21/files", "[${fileJson(3, "Dune/Dune.epub", large.size, "application/epub+zip")}]")
            fake.on("GET", "/api/v1/files/3/content", bytes(large, "\"e2\""))
            download(6)
            val reported = mutableListOf<Long>()
            assertEquals(RunResult.Complete, a.downloads.run(21) { done, _ -> reported += done })

            // The clock of the test stands still: the first piece and the end.
            assertEquals(2, reported.size)
            assertEquals(large.size.toLong(), reported.last())
        }

    @Test fun `an ebook is the first file and a comic is its pages at the chosen width`() =
        runBlocking {
            a.settings = DownloadSettings(comicWidth = 1200)
            download(6)
            download(7)
            assertEquals(RunResult.Complete, a.downloads.run(21))
            assertEquals(RunResult.Complete, a.downloads.run(30))

            val book = a.downloads.bookFile(21)!!
            assertEquals("Dune.epub", book.sourceName)
            assertArrayEquals(epub, book.file.readBytes())

            val comic = a.downloads.manifest(30)!!
            assertEquals(1200, comic.pageWidth)
            assertEquals(3, comic.pages.size)
            val dir = a.downloads.directory(30)!!
            assertEquals(502, File(dir, "p2").length())
            val pageRequests = fake.requests.filter { it.url.encodedPath.startsWith("/api/v1/items/30/pages/") }
            assertEquals(listOf("1200", "1200", "1200"), pageRequests.map { it.url.queryParameter("width") })
        }

    // --- hidden pages (ADR 0039 slice 13) ---

    /** The server's list of comic 30 with page 1 hidden, at [revision]. */
    private fun hiddenList(
        revision: Int,
        pages: Int = 3,
    ) = fake.json(
        "GET",
        "/api/v1/items/30/pages",
        """{"count":$pages,"hidden_revision":$revision,"pages":[""" +
            (0 until pages).joinToString(",") { """{"index":$it,"name":"$it.jpg","hidden":${it == 1}}""" } + "]}",
    )

    private fun listRequests() = fake.requests.count { it.url.encodedPath == "/api/v1/items/30/pages" }

    private suspend fun downloadedComic() {
        download(7)
        assertEquals(RunResult.Complete, a.downloads.run(30))
        fake.requests.clear()
    }

    @Test fun `a downloaded comic takes the hidden pages and the revision at the next sync`() =
        runBlocking {
            downloadedComic()
            hiddenList(revision = 4)
            a.downloads.refreshHiddenPages(4)
            val manifest = a.downloads.manifest(30)!!
            assertEquals(listOf(false, true, false), manifest.pages.map { it.hidden })
            assertEquals(4L, manifest.hiddenRevision)
            // The files and their numbers are as they were.
            assertEquals(listOf(0, 1, 2), manifest.pages.map { it.index })
            assertEquals(800, manifest.pages.first().width)
            // The same revision again: nothing is asked.
            a.downloads.refreshHiddenPages(4)
            assertEquals(1, listRequests())
        }

    @Test fun `a list of another length leaves the manifest as it is`() =
        runBlocking {
            downloadedComic()
            val before = a.downloads.manifest(30)!!
            hiddenList(revision = 4, pages = 2)
            a.downloads.refreshHiddenPages(4)
            assertEquals(1, listRequests())
            assertEquals(before, a.downloads.manifest(30))
            // Every sync tells the revision: what came of it once is not asked for again.
            a.downloads.refreshHiddenPages(4)
            assertEquals(1, listRequests())
        }

    @Test fun `a revision that was dealt with costs nothing, until a comic comes whose list is older`() =
        runBlocking {
            hiddenList(revision = 4)
            a.downloads.refreshHiddenPages(4)
            assertEquals("there is no comic yet", 0, listRequests())
            // Its list is made without hidden pages, as if it had been asked for before they were hidden.
            comicPages()
            downloadedComic()
            hiddenList(revision = 4)
            a.downloads.refreshHiddenPages(4)
            assertEquals(1, listRequests())
            assertEquals(4L, a.downloads.manifest(30)!!.hiddenRevision)
            // The manifests are not even read: an older one that lies there is not noticed.
            a.downloads
                .manifest(30)!!
                .copy(hiddenRevision = 0)
                .write(a.downloads.directory(30)!!)
            a.downloads.refreshHiddenPages(4)
            assertEquals(1, listRequests())
            hiddenList(revision = 5)
            a.downloads.refreshHiddenPages(5)
            assertEquals(2, listRequests())
        }

    @Test fun `with the server away the manifest waits for the next sync`() =
        runBlocking {
            downloadedComic()
            val before = a.downloads.manifest(30)!!
            hiddenList(revision = 4)
            fake.broken = Broken.Closed
            a.downloads.refreshHiddenPages(4)
            assertEquals(before, a.downloads.manifest(30))
            fake.broken = null
            a.downloads.refreshHiddenPages(4)
            assertEquals(4L, a.downloads.manifest(30)!!.hiddenRevision)
        }

    @Test fun `a page that goes missing from the disk makes the download incomplete`() =
        runBlocking {
            download(7)
            a.downloads.run(30)
            assertTrue(a.downloads.verify(30))
            File(a.downloads.directory(30)!!, "p1").delete()
            assertFalse(a.downloads.verify(30))
            assertNull("readers do not get a broken copy", a.downloads.directory(30))
        }

    @Test fun `the storage limit and the free space are checked before anything is queued`() =
        runBlocking {
            val plan = a.downloads.plan(listOf(5))
            a.settings = DownloadSettings(limitBytes = 4000)
            val over = a.downloads.enqueue(plan) as EnqueueResult.OverLimit
            assertEquals(5000L, over.needed)
            assertEquals(4000L, over.limit)

            a.settings = DownloadSettings()
            a.usableSpace = 1000
            assertTrue(a.downloads.enqueue(plan) is EnqueueResult.NoSpace)
            assertTrue("nothing was queued", a.scheduler.scheduled.isEmpty())
            assertNull(a.db.downloads().get(1, 7, 20))

            a.usableSpace = Long.MAX_VALUE / 2
            assertEquals(EnqueueResult.Queued(1), a.downloads.enqueue(plan))
        }

    @Test fun `what is already downloaded is not planned again`() =
        runBlocking {
            download(6)
            a.downloads.run(21)
            val again = a.downloads.plan(listOf(6))
            assertTrue(again.items.isEmpty())
            assertEquals(1, again.alreadyThere)
            assertEquals(EnqueueResult.NothingToDo, a.downloads.enqueue(again))
        }

    @Test fun `an interrupted download continues with what is on disk`() =
        runBlocking {
            download(5)
            fake.json("GET", "/api/v1/files/2/content", """{"error":"busy","message":"later"}""", 503)

            val first = a.downloads.run(20)
            assertTrue(first is RunResult.Retry)
            assertEquals(
                DownloadState.QUEUED,
                a.db
                    .downloads()
                    .get(1, 7, 20)!!
                    .state,
            )
            val dir = DownloadLayout.itemDir(filesDir, 1, 7, 20)
            assertTrue("the first file is kept", File(dir, "f1.mp3").exists())

            fake.on("GET", "/api/v1/files/2/content", bytes(track2, "\"t2\""))
            fake.requests.clear()
            assertEquals(RunResult.Complete, a.downloads.run(20))
            assertFalse("the finished file is not fetched again", fake.requests.any { it.url.encodedPath == "/api/v1/files/1/content" })
            assertTrue(a.downloads.verify(20))
        }

    @Test fun `a download the server no longer allows is removed with its files`() =
        runBlocking {
            download(6)
            a.downloads.run(21)
            fake.json("GET", "/api/v1/items/21", """{"error":"not_found","message":"No such item"}""", 404)
            assertEquals(listOf(21L), a.downloads.verifyAccess())
            assertNull(a.db.downloads().get(1, 7, 21))
            assertFalse(DownloadLayout.itemDir(filesDir, 1, 7, 21).exists())
            assertNull(a.downloads.bookFile(21))
        }

    @Test fun `a 404 while downloading ends it and removes it`() =
        runBlocking {
            download(6)
            fake.json("GET", "/api/v1/items/21/files", """{"error":"not_found","message":"gone"}""", 404)
            assertEquals(RunResult.AccessLost, a.downloads.run(21))
            assertNull(a.db.downloads().get(1, 7, 21))
        }

    @Test fun `checking access offline removes nothing`() =
        runBlocking {
            download(6)
            a.downloads.run(21)
            fake.stop()
            assertEquals(emptyList<Long>(), a.downloads.verifyAccess())
            assertNotNull(a.downloads.bookFile(21))
        }

    @Test fun `another user of the same device does not see or reach the downloads`() =
        runBlocking {
            download(6)
            a.downloads.run(21)
            val other =
                DownloadManager(
                    filesDir,
                    a.db,
                    a.api,
                    a.fetcher,
                    1,
                    8,
                    a.scheduler,
                    { DownloadSettings() },
                    {},
                    { Long.MAX_VALUE / 2 },
                    { 1L },
                )
            assertNull(other.bookFile(21))
            assertNull(other.directory(21))
            assertEquals(
                0,
                a.db
                    .downloads()
                    .all(1, 8)
                    .size,
            )
            other.deleteAll()
            assertNotNull("deleting the other user's downloads leaves mine", a.downloads.bookFile(21))
        }

    @Test fun `delete one and delete all remove the files, the rows and the jobs`() =
        runBlocking {
            download(5)
            download(6)
            a.downloads.run(20)
            a.downloads.run(21)
            a.downloads.delete(20)
            assertNull(a.db.downloads().get(1, 7, 20))
            assertFalse(DownloadLayout.itemDir(filesDir, 1, 7, 20).exists())
            assertTrue(20L in a.scheduler.cancelled)

            a.downloads.deleteAll()
            assertEquals(
                0,
                a.db
                    .downloads()
                    .all(1, 7)
                    .size,
            )
            assertFalse(DownloadLayout.userDir(filesDir, 1, 7).exists())
        }

    @Test fun `a file that changed on the server is fetched again, an unchanged one is left alone`() =
        runBlocking {
            download(6)
            a.downloads.run(21)
            assertEquals("nothing changed", emptyList<Long>(), a.downloads.checkForUpdates())

            // same size, new etag: the content changed
            fake.on("GET", "/api/v1/files/3/content", bytes(epub, "\"e2\""))
            assertEquals(listOf(21L), a.downloads.checkForUpdates())
            assertEquals(
                DownloadState.QUEUED,
                a.db
                    .downloads()
                    .get(1, 7, 21)!!
                    .state,
            )
            assertEquals(RunResult.Complete, a.downloads.run(21))
            assertEquals(
                "\"e2\"",
                a.downloads
                    .manifest(21)!!
                    .files
                    .single()
                    .etag,
            )
        }

    @Test fun `sign-out clears every download of every server and user`() {
        runBlocking {
            download(6)
            a.downloads.run(21)
        }
        val stray = File(DownloadLayout.itemDir(filesDir, 9, 99, 1), "f1.epub").apply {
            parentFile!!.mkdirs()
            writeText("x")
        }
        DownloadLayout.clear(filesDir)
        assertFalse(DownloadLayout.root(filesDir).exists())
        assertFalse(stray.exists())
    }
}
