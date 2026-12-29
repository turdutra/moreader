package app.moreader.download

import android.net.Uri
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.media3.datasource.DataSourceInputStream
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import app.moreader.audio.AudiobookLoader
import app.moreader.comic.ComicSettingsStore
import app.moreader.comic.LocalPageSource
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.download.DownloadLayout
import app.moreader.data.model.ItemKind
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.SaveOutcome
import app.moreader.data.repo.SeriesRepository
import app.moreader.data.sync.OutboxKinds
import app.moreader.feature.reader.BookFormat
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.stop
import app.moreader.ui.comic.ComicLoadState
import app.moreader.ui.comic.ComicViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.joinAll
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

/**
 * The offline path of the three readers (ADR 0015): everything is downloaded with the server up, then the server is
 * gone, and the book opens, the audiobook loads and plays from `file:` URIs, the comic shows its local pages. Nothing
 * may ask the network for what the download has.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class OfflineReadersTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private lateinit var filesDir: File
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    // The view models' writes (bookmarks, positions) run here, apart from the DataStore actor on
    // [scope]: tearDown waits for them before closing the database, so a write that is still
    // running cannot fail the next test ("attempt to re-open an already-closed object").
    private val saveJob = SupervisorJob()
    private val saveScope = CoroutineScope(saveJob + Dispatchers.Default)

    private val epub = ByteArray(2000) { (it * 11).toByte() }
    private val track = ByteArray(1500) { (it * 3).toByte() }

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        filesDir = folder.newFolder("files")
        a = AccountFixture(fake, filesDir)
        val work = { id: Long, item: Long, kind: String ->
            """{"id":$id,"title":"Work $id","authors":[],"items":[{"id":$item,"library_id":1,"kind":"$kind",""" +
                """"files_count":1,"missing":false,"added_at":1}],""" +
                """"locked_fields":[],"created_at":1,"updated_at":2,"reading_direction":"rtl"}"""
        }
        val item = { id: Long, w: Long, kind: String ->
            """{"id":$id,"work_id":$w,"work_title":"Work $w","authors":[{"id":2,"name":"Narrator","role":"author"}],""" +
                """"library_id":1,"kind":"$kind","files_count":1,"missing":false,"cover_url":"/api/v1/works/$w/cover"}"""
        }
        fake.json("GET", "/api/v1/works/6", work(6, 21, "epub"))
        fake.json("GET", "/api/v1/items/21", item(21, 6, "epub"))
        fake.json(
            "GET",
            "/api/v1/items/21/files",
            """[{"id":3,"path":"B/B.epub","size":${epub.size},"missing":false,"content_type":"application/epub+zip",""" +
                """"content_url":"/x"}]""",
        )
        fake.on("GET", "/api/v1/files/3/content") {
            MockResponse
                .Builder()
                .addHeader("ETag", "\"e\"")
                .body(Buffer().write(epub))
                .build()
        }
        fake.json("GET", "/api/v1/works/5", work(5, 20, "audio"))
        fake.json("GET", "/api/v1/items/20", item(20, 5, "audio"))
        fake.json(
            "GET",
            "/api/v1/items/20/files",
            """[{"id":1,"path":"A/01.mp3","size":${track.size},"missing":false,"content_type":"audio/mpeg",""" +
                """"content_url":"/x","duration_s":120.0}]""",
        )
        fake.json(
            "GET",
            "/api/v1/items/20/chapters",
            """[{"position":0,"title":"Start","start_s":0.0},{"position":1,"title":"Middle","start_s":60.0}]""",
        )
        fake.on("GET", "/api/v1/files/1/content") {
            MockResponse
                .Builder()
                .addHeader("ETag", "\"t\"")
                .body(Buffer().write(track))
                .build()
        }
        fake.json("GET", "/api/v1/works/7", work(7, 30, "comic"))
        fake.json("GET", "/api/v1/items/30", item(30, 7, "comic"))
        fake.json(
            "GET",
            "/api/v1/items/30/files",
            """[{"id":4,"path":"C/c.cbz","size":900,"missing":false,"content_type":"x","content_url":"/x"}]""",
        )
        fake.json("GET", "/api/v1/items/30/pages", """{"count":2,"pages":[{"index":0,"name":"a"},{"index":1,"name":"b"}]}""")
        fake.on("GET", "/api/v1/items/30/pages/0") { MockResponse.Builder().body(Buffer().write(ByteArray(40) { 1 })).build() }
        fake.on("GET", "/api/v1/items/30/pages/1") { MockResponse.Builder().body(Buffer().write(ByteArray(41) { 2 })).build() }
        for (w in listOf(5L, 6L, 7L)) {
            fake.on("GET", "/api/v1/works/$w/cover") {
                MockResponse.Builder().body(Buffer().write(byteArrayOf(1, 2, 3))).build()
            }
        }
        runBlocking {
            for (w in listOf(5L, 6L, 7L)) a.downloads.enqueue(a.downloads.plan(listOf(w)))
            for (i in listOf(20L, 21L, 30L)) assertEquals(app.moreader.data.download.RunResult.Complete, a.downloads.run(i))
        }
        fake.stop() // from here on there is no server
    }

    private val models = mutableListOf<ComicViewModel>()

    @After fun tearDown() {
        stop(models)
        Dispatchers.resetMain()
        runBlocking { saveJob.children.toList().joinAll() }
        saveScope.cancel()
        scope.cancel()
        a.close()
        fake.stop()
    }

    @Test fun `a downloaded book opens with no server and its position is read and saved offline`() =
        runBlocking {
            val before = fake.requests.size
            val repo = BookRepository(a.api, folder.newFolder("books"), {}, downloads = a.downloads, progress = a.progress)

            val local = repo.prepare(21, ItemKind.Epub)

            assertArrayEquals(epub, local.file.readBytes())
            assertEquals("B.epub", local.sourceName)
            assertTrue("inside the app's downloads, not the cache", local.file.path.startsWith(DownloadLayout.root(filesDir).path))
            assertEquals("no request was made", before, fake.requests.size)

            val saved = repo.save(
                21,
                app.moreader.feature.reader.locator
                    .BookPosition(href = "ch2.xhtml", progression = 0.5, totalProgression = 0.3),
                0,
            )
            assertTrue("offline a save is a save: it waits in the outbox", saved is SaveOutcome.Saved)
            assertEquals(
                listOf(OutboxKinds.PROGRESS_PUT),
                a.db
                    .outbox()
                    .all(1, 7)
                    .map { it.kind },
            )
            assertNotNull(repo.position(21, BookFormat.Epub))
        }

    @Test fun `a downloaded audiobook loads from its manifest and its tracks are local files`() =
        runBlocking {
            val book = AudiobookLoader(a.api, a.downloads, a.progress).load(20)

            assertEquals("Work 5", book.title)
            assertEquals(1, book.tracks.size)
            val uri = Uri.parse(book.tracks.single().url)
            assertEquals("file", uri.scheme)
            assertArrayEquals(track, File(uri.path!!).readBytes())
            assertEquals(120.0, book.timeline.totalS, 0.0)
            assertEquals(listOf("Start", "Middle"), book.chapters.map { it.title })
            assertTrue("the cover is the downloaded one", book.coverUrl!!.startsWith("file:"))
        }

    @Test fun `the player's data source reads a file URI from disk and still sends http through the client`() =
        runBlocking {
            val factory = DefaultDataSource.Factory(a.context, OkHttpDataSource.Factory(a.http.client))
            val file = File(a.downloads.directory(20)!!, "f1.mp3")
            val source = factory.createDataSource()
            val spec = DataSpec(Uri.fromFile(file))
            val read = DataSourceInputStream(source, spec).use { it.readBytes() }
            assertArrayEquals(track, read)
        }

    @Test fun `a downloaded comic opens from its page files, at the saved page, with no server`() {
        val settings =
            ComicSettingsStore(
                PreferenceDataStoreFactory.create(scope = scope) { folder.newFile("settings.preferences_pb").also { it.delete() } },
            )
        runBlocking {
            a.progress.put(
                30,
                PutProgressRequestDto(
                    JsonObject(
                        mapOf(
                            "type" to JsonPrimitive("comic"),
                            "page" to JsonPrimitive(2),
                            "pages" to JsonPrimitive(2),
                        ),
                    ),
                    50.0,
                    5,
                ),
            )
        }
        val vm =
            ComicViewModel(
                a.api,
                SeriesRepository(a.api) {},
                settings,
                saveScope,
                30,
                progress = a.progress,
                downloads = a.downloads,
                bookmarkStore = a.bookmarks,
            ).also { models += it }
        val end = System.currentTimeMillis() + 10_000
        var state = vm.state.value
        while (state !is ComicLoadState.Ready && System.currentTimeMillis() < end) {
            if (state is ComicLoadState.Failed) throw AssertionError("failed: ${state.error}")
            Thread.sleep(20)
            state = vm.state.value
        }
        val comic = (state as ComicLoadState.Ready).comic
        assertEquals("Work 7", comic.title)
        assertEquals(2, comic.startPage)
        assertTrue(comic.source is LocalPageSource)
        runBlocking {
            assertEquals(listOf(0, 1), comic.source.pages().map { it.index })
            val page = comic.source.imageRequest(1, 800) as File
            assertEquals(41L, page.length())
            assertEquals("the same arguments give an equal model", comic.source.imageRequest(1, 800), comic.source.imageRequest(1, 1200))
        }
        // bookmarks work offline too
        // Wait for the write itself (bookmark row and outbox entry), so nothing is left running when the
        // database closes in tearDown.
        runBlocking { vm.toggleBookmark(2, 2)?.join() }
        val bookmarks = runBlocking { vm.bookmarks.first() }
        assertEquals(listOf(2), bookmarks.map { it.page })
    }

    @Test fun `a book that is not downloaded still fails offline, as before`() =
        runBlocking {
            val repo = BookRepository(a.api, folder.newFolder("books2"), {}, downloads = a.downloads, progress = a.progress)
            val error = runCatching { repo.prepare(99, ItemKind.Epub) }.exceptionOrNull()
            assertTrue(error is java.io.IOException)
        }
}
