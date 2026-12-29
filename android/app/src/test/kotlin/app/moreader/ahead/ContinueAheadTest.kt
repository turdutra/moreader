package app.moreader.ahead

import android.database.sqlite.SQLiteFullException
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import app.moreader.comic.ApiPageSource
import app.moreader.comic.ComicSettingsStore
import app.moreader.comic.KnownComic
import app.moreader.comic.KnownComics
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.api.WorkDetailDto
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ItemKind
import app.moreader.data.net.forImages
import app.moreader.data.net.forTransfers
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.RecentFiles
import app.moreader.data.repo.SeriesCache
import app.moreader.data.repo.SeriesRepository
import app.moreader.data.sync.toEntity
import app.moreader.feature.comic.ComicReader
import app.moreader.feature.comic.ComicWindow
import app.moreader.imagesFrom
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.await
import app.moreader.support.picture
import app.moreader.ui.comic.ComicLoadState
import app.moreader.ui.comic.ComicViewModel
import coil3.EventListener
import coil3.ImageLoader
import coil3.disk.DiskCache
import coil3.request.ErrorResult
import coil3.request.ImageRequest
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import mockwebserver3.MockResponse
import okio.Buffer
import okio.Path.Companion.toOkioPath
import org.junit.After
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
import org.robolectric.annotation.GraphicsMode
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.TimeUnit

/** The books that are read at the moment are ready before they are tapped, within every limit of ADR 0035. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE) // real pictures
class ContinueAheadTest {
    @get:Rule val folder = TemporaryFolder()

    @get:Rule val rule = createComposeRule()
    private val fake = FakeServer()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val row = MutableStateFlow(emptyList<ContinueItem>())
    private val changes = MutableStateFlow(0)
    private val onPhone = mutableSetOf<Long>()
    private val recent = RecentFiles()

    @Volatile
    private var allowed = true

    @Volatile
    private var busy = false

    @Volatile
    private var synced = true

    @Volatile
    private var page = picture()
    private lateinit var a: AccountFixture
    private lateinit var settings: ComicSettingsStore
    private lateinit var prepared: PreparedPages
    private lateinit var readers: ImageLoader

    /** Why the reader could not show an image. */
    private val notShown = CopyOnWriteArrayList<Throwable>()
    private lateinit var line: AheadLine
    private lateinit var ahead: ContinueAhead

    private fun store(name: String) =
        PreferenceDataStoreFactory.create(scope = scope) { folder.root.resolve("$name.preferences_pb") }

    @Before fun setUp() {
        for (id in 1L..4L) {
            fake.json(
                "GET",
                "/api/v1/works/$id",
                """{"id":$id,"title":"Vol. $id","authors":[],"items":[{"id":${id * 10},"library_id":1,"kind":"comic","files_count":1,""" +
                    """"missing":false,"added_at":1,"pages":180}],"locked_fields":[],"created_at":1,"updated_at":1}""",
            )
            fake.json("GET", "/api/v1/items/${id * 10}/progress", place(id * 10, 37))
            for (n in 0 until 180) fake.on("GET", "/api/v1/items/${id * 10}/pages/$n") { answer(page) }
        }
        fake.start()
        a = AccountFixture(fake, folder.newFolder())
        settings = ComicSettingsStore(store("comics"))
        prepared = PreparedPages(store("prepared"))
        val cache =
            DiskCache
                .Builder()
                .directory(folder.newFolder().toOkioPath())
                .maxSizeBytes(50_000_000)
                .build()
        readers =
            ImageLoader
                .Builder(a.context)
                .components {
                    add(
                        imagesFrom {
                            a.http.client
                                .forTransfers()
                                .forImages()
                        },
                    )
                }.diskCache(cache)
                .eventListener(
                    object : EventListener() {
                        override fun onError(
                            request: ImageRequest,
                            result: ErrorResult,
                        ) {
                            notShown += result.throwable
                        }
                    },
                ).build()
        start()
    }

    @After fun tearDown() {
        runBlocking { jobs.forEach { it.cancelAndJoin() } }
        scope.cancel()
        fake.stop()
    }

    private val jobs = mutableListOf<Job>()

    /** The app was started: what an earlier run fetched is only in the cache. */
    private fun start(
        requests: Int = AheadLine.MOST_REQUESTS,
        bytes: Long = AheadLine.MOST_BYTES,
    ) {
        line = AheadLine(
            a.http.client
                .forTransfers()
                .forImages(),
            requests,
            bytes,
        )
        ahead =
            ContinueAhead(
                a.context,
                a.api,
                a.progress,
                settings,
                recent,
                prepared,
                line,
                { readers },
                { id, _ -> id in onPhone },
                AheadConditions({ allowed }, changes.map { }, { busy }, { synced }),
                clock = { NOW * 1000 },
                lookEveryMs = 10,
            )
    }

    private fun answer(bytes: ByteArray) =
        MockResponse
            .Builder()
            .addHeader("Content-Type", "image/png")
            .body(Buffer().write(bytes))
            .build()

    private fun place(
        item: Long,
        page: Int,
    ) = """{"item_id":$item,"locator":{"type":"comic","page":$page,"pages":180},"percent":${page / 1.8},""" +
        """"updated_at":1000,"changed_at":1000}"""

    private fun library() = LibraryRepository(a.session(), a.api, a.db, {}, a.progress)

    /** What the sync brought: the user is at [page], on whatever device. */
    private fun at(
        item: Long,
        page: Int,
        percent: Double = page / 1.8,
    ) = runBlocking {
        val locator = JsonObject(mapOf("type" to JsonPrimitive("comic"), "page" to JsonPrimitive(page), "pages" to JsonPrimitive(180)))
        a.db.personal().upsertProgress(ProgressInfoDto(item, locator, percent, 1_000, 1_000, deviceId = 3).toEntity(1))
    }

    private fun entry(
        item: Long,
        daysAgo: Long = 1,
        kind: ItemKind = ItemKind.Comic,
    ) = ContinueItem(item, item / 10, kind, "Vol", null, emptyList(), null, 20.0, null, null, NOW - daysAgo * 86_400)

    /** The Library is shown; returns when nothing has been asked for a while. */
    private fun look(vararg entries: ContinueItem) {
        row.value = entries.toList()
        val job = shown()
        settle()
        runBlocking { job.cancelAndJoin() }
    }

    private fun shown(window: ComicWindow = WINDOW) = scope.launch { ahead.run(row, window, library()) }.also { jobs += it }

    private fun settle() {
        var before = -1
        while (before != fake.requests.size) {
            before = fake.requests.size
            Thread.sleep(400)
        }
    }

    private fun asked() = fake.requests.map { it.url.encodedPath }

    private fun pages() = asked().filter { "/pages/" in it }.map { it.removePrefix("/api/v1/items/") }

    private fun url(
        item: Long,
        page: Int,
    ) = ApiPageSource(a.api, item).imageRequest(page - 1, 1280).toString()

    private fun isHere(
        item: Long,
        page: Int,
    ) = readers.diskCache!!.openSnapshot(url(item, page))?.also { it.close() } != null

    @Test fun `the page each of the first three is at comes first, then the two after it, and nothing of the fourth`() {
        for (id in listOf(10L, 20, 30, 40)) at(id, 37)
        look(entry(10), entry(20), entry(30), entry(40))
        assertEquals(
            listOf("10/pages/36", "20/pages/36", "30/pages/36", "10/pages/37", "20/pages/37", "30/pages/37") +
                listOf("10/pages/38", "20/pages/38", "30/pages/38"),
            pages(),
        )
        assertEquals("at the width the reader asks for", setOf("1280"), fake.requests.mapNotNull { it.url.queryParameter("width") }.toSet())
        assertTrue(isHere(10, 37))
    }

    @Test fun `it is not reading - nothing is sent, saved or put into the outbox`() {
        at(10, 37)
        val before = runBlocking { a.progress.local(10) }
        look(entry(10))
        assertEquals(3, pages().size)
        assertEquals(setOf("GET"), fake.requests.map { it.method }.toSet())
        assertFalse("not even asked where the user is", asked().any { it.endsWith("/progress") })
        assertEquals(before, runBlocking { a.progress.local(10) })
        assertEquals(emptyList<Any>(), runBlocking { a.db.outbox().all(1, 7) })
        assertEquals(0, a.kicks.size)
    }

    @Test fun `what was not read for two weeks, cannot be prepared or is on the phone is left alone, and no other takes its place`() {
        for (id in listOf(10L, 20, 30, 40)) at(id, 37)
        onPhone += 20
        look(entry(10, daysAgo = 15), entry(20), entry(30, kind = ItemKind.Audio), entry(40))
        look(entry(30, kind = ItemKind.Pdf), entry(-5), entry(30, kind = ItemKind.Mobi), entry(40))
        assertEquals(emptyList<String>(), asked())
    }

    @Test fun `an EPUB has its files listed and nothing more`() {
        fake.json(
            "GET",
            "/api/v1/items/10/files",
            """[{"id":5,"path":"a.epub","size":9,"missing":false,"content_type":"application/epub+zip","content_url":"/x"}]""",
        )
        look(entry(10, kind = ItemKind.Epub))
        look(entry(10, kind = ItemKind.Epub))
        assertEquals(listOf("/api/v1/items/10/files"), asked())
        assertEquals(5L, recent.get(10)!!.single().id)
    }

    @Test fun `nothing happens where it is not allowed, and it begins when that changes`() {
        at(10, 37)
        allowed = false
        row.value = listOf(entry(10))
        shown()
        settle()
        assertEquals(emptyList<String>(), asked())
        allowed = true
        changes.value++
        settle()
        assertEquals(3, pages().size)
    }

    @Test fun `it waits for the line to be free, before the first page and before each one`() {
        at(10, 37)
        busy = true
        fake.on("GET", "/api/v1/items/10/pages/36") {
            busy = true // the user scrolls: covers
            answer(page)
        }
        row.value = listOf(entry(10))
        shown()
        settle()
        assertEquals("the Library is still loading", emptyList<String>(), asked())
        busy = false
        settle()
        assertEquals(listOf("10/pages/36"), pages())
        busy = false
        settle()
        assertEquals(3, pages().size)
    }

    @Test fun `without the server's news nothing is prepared, the place could be an old one`() {
        at(10, 37)
        synced = false
        look(entry(10))
        assertEquals(emptyList<String>(), asked())
    }

    @Test fun `a tap stops it at once, also in the middle of a page`() {
        at(10, 37)
        fake.on("GET", "/api/v1/items/10/pages/36") {
            answer(picture(bytes = 2_000_000)).newBuilder().throttleBody(20_000, 200, TimeUnit.MILLISECONDS).build()
        }
        row.value = listOf(entry(10))
        val job = shown()
        while (pages().isEmpty()) Thread.sleep(10)
        Thread.sleep(300)
        val began = System.nanoTime()
        runBlocking { withTimeout(10_000) { job.cancelAndJoin() } }
        val took = (System.nanoTime() - began) / 1_000_000
        assertTrue("the rest of the page would take 20 s; it took $took ms", took < 2_000)
        assertFalse("half a page is none", isHere(10, 37))
        settle()
        assertEquals(1, pages().size)
    }

    @Test fun `no more than nine pages and so many bytes in one start of the app`() {
        for (id in listOf(10L, 20, 30, 40)) at(id, 37)
        look(entry(10), entry(20), entry(30))
        look(entry(40))
        assertEquals(9, pages().size)

        fake.requests.clear()
        page = picture(bytes = 300_000)
        start(bytes = 700_000)
        look(entry(40))
        assertEquals("the third is larger than what is left: it is not read, and is the last", 3, pages().size)
        assertTrue(isHere(40, 38))
        assertFalse(isHere(40, 39))
        look(entry(30))
        assertEquals(3, pages().size)
    }

    @Test fun `a page is asked for once, whether it came or not`() {
        at(10, 37)
        at(20, 37)
        for (n in 0 until 180) fake.on("GET", "/api/v1/items/20/pages/$n") { FakeServer.jsonResponse(GONE, 404) }
        look(entry(10), entry(20))
        assertEquals("one no is enough", listOf("10/pages/36", "20/pages/36", "10/pages/37", "10/pages/38"), pages())
        look(entry(10), entry(20))
        assertEquals(4, pages().size)
        // The next start of the app finds them in the cache.
        start()
        look(entry(10))
        assertEquals(4, pages().size)
    }

    @Test fun `what was not opened goes with its book, what was opened stays`() {
        at(10, 37)
        at(20, 37)
        look(entry(10), entry(20))
        assertTrue(isHere(10, 37) && isHere(20, 39))
        runBlocking { ahead.opened(setOf(20)) }

        start()
        look(entry(30, kind = ItemKind.Audio))
        assertFalse("not opened, and not in the row any more", isHere(10, 37) || isHere(10, 38) || isHere(10, 39))
        assertTrue("the reader's own by now", isHere(20, 37))
        assertEquals(emptyMap<Long, Set<String>>(), runBlocking { prepared.all() })
    }

    @Test fun `two weeks later it goes too, and also where nothing may be fetched`() {
        at(10, 37)
        look(entry(10))
        start()
        allowed = false
        look(entry(10, daysAgo = 15))
        assertFalse(isHere(10, 37))
    }

    @Test fun `read on somewhere else, the pages before go and the new ones come`() {
        at(10, 37)
        look(entry(10))
        at(10, 38)
        start()
        look(entry(10))
        assertEquals(listOf("10/pages/36", "10/pages/37", "10/pages/38", "10/pages/39"), pages())
        assertFalse(isHere(10, 37))
        assertTrue((38..40).all { isHere(10, it) })
        assertEquals((38..40).map { url(10, it) }.toSet(), runBlocking { prepared.of(10) })
    }

    @Test fun `after signing out nothing comes any more`() {
        at(10, 37)
        fake.on("GET", "/api/v1/items/10/pages/36") {
            answer(picture(bytes = 2_000_000)).newBuilder().throttleBody(20_000, 200, TimeUnit.MILLISECONDS).build()
        }
        row.value = listOf(entry(10))
        shown()
        while (pages().isEmpty()) Thread.sleep(10)
        runBlocking { withTimeout(5_000) { ahead.close() } }
        assertFalse(isHere(10, 37))
        look(entry(10))
        assertEquals(1, pages().size)
    }

    @Test fun `signing out waits for all that still runs, also what a turned window left behind`() {
        at(10, 37)
        row.value = listOf(entry(10))
        val began = CompletableDeferred<Unit>()
        var ended = false
        val slow =
            object : KnownComics by library() {
                override suspend fun find(itemId: Long): KnownComic? {
                    began.complete(Unit)
                    withContext(NonCancellable) { delay(600) }
                    ended = true
                    return null
                }
            }
        jobs += scope.launch { ahead.run(row, WINDOW, slow) }
        runBlocking {
            withTimeout(5_000) { began.await() }
            shown(ComicWindow(800f, 400f, 2f))
            delay(100)
            withTimeout(5_000) { ahead.close() }
        }
        assertTrue("the first had not ended", ended)
    }

    @Test fun `a phone too full to write anything down shows its Library all the same`() {
        at(10, 37)
        row.value = listOf(entry(10))
        var tried = false
        val full =
            object : KnownComics by library() {
                override suspend fun keep(work: WorkDetailDto) {
                    tried = true
                    throw SQLiteFullException("database or disk is full")
                }
            }
        val run = scope.async { runCatching { ahead.run(row, WINDOW, full) } }
        settle()
        assertTrue(tried)
        assertTrue("it goes on, and nobody hears of it", run.isActive)
        runBlocking { run.cancelAndJoin() }
    }

    @Test fun `a book without a place, or with one beyond its pages, is not guessed at`() {
        at(20, 200, percent = 90.0)
        look(entry(10), entry(20))
        assertEquals(emptyList<String>(), pages())
    }

    @Test fun `a prepared comic is drawn before the server has answered anything, though it was read on another device`() {
        at(10, 37)
        var window: ComicWindow? = null
        var opened by mutableStateOf<ComicLoadState.Ready?>(null)
        var drawn: List<String>? = null
        lateinit var model: ComicViewModel
        rule.setContent {
            val size = LocalWindowInfo.current.containerSize
            val density = LocalDensity.current.density
            window = ComicWindow(size.width / density, size.height / density, density)
            opened?.let {
                ComicReader(
                    source = it.comic.source,
                    settings = it.comic.settings,
                    startPage = it.comic.startPage,
                    onPageChanged = { _, _ -> },
                    onSettingsChanged = {},
                    onExit = {},
                    nextLabel = null,
                    onNext = null,
                    imageLoader = readers,
                    onPageShown = {
                        if (drawn == null) drawn = asked()
                        model.onPageShown()
                    },
                )
            }
        }
        rule.waitForIdle()
        row.value = listOf(entry(10))
        val job = shown(checkNotNull(window))
        settle()
        runBlocking { job.cancelAndJoin() }
        assertEquals("the book was not known here", 1, asked().count { it == "/api/v1/works/1" })
        fake.requests.clear()

        model =
            ComicViewModel(
                a.api,
                SeriesRepository(a.api, SeriesCache(a.db.journal(), 1), null) {},
                settings,
                scope,
                10,
                progress = a.progress,
                known = library(),
            )
        rule.await { model.state.value !is ComicLoadState.Loading }
        opened = model.state.value as ComicLoadState.Ready
        assertEquals(37, opened!!.comic.startPage)
        rule.await(20_000) { drawn != null || notShown.isNotEmpty() }
        assertEquals(emptyList<Throwable>(), notShown)
        assertEquals(
            "only whether another device is further, which nothing waits for",
            listOf("/api/v1/items/10/progress"),
            drawn!!.distinct(),
        )
    }

    @Test fun `what it asks for is what the reader's loader finds`() =
        runBlocking {
            at(10, 37)
            look(entry(10))
            fake.requests.clear()
            readers.execute(ImageRequest.Builder(a.context).data(url(10, 37)).build())
            delay(100)
            assertEquals(emptyList<String>(), asked())
            assertNotNull(prepared.of(10).firstOrNull())
            assertNull(prepared.of(20).firstOrNull())
        }

    private companion object {
        const val NOW = 1_800_000_000L
        const val GONE = """{"error":"not_found","message":"no such page"}"""

        /** A phone of 1080 pixels. */
        val WINDOW = ComicWindow(411f, 914f, 2.625f)
    }
}
