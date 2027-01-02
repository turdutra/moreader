package app.moreader.comic

import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.lifecycle.SavedStateHandle
import app.moreader.data.api.ApiException
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.model.ReadingDirection
import app.moreader.data.reading.PaceStore
import app.moreader.data.reading.ReadingChunk
import app.moreader.data.reading.ReadingTimer
import app.moreader.data.repo.SeriesRepository
import app.moreader.feature.comic.ComicSettings
import app.moreader.feature.comic.ReaderTheme
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.support.expectThrows
import app.moreader.support.stop
import app.moreader.ui.comic.ComicLoadState
import app.moreader.ui.comic.ComicViewModel
import app.moreader.ui.comic.Hiding
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import app.moreader.feature.comic.ReadingDirection as ReaderDirection

private const val ITEM =
    """{"id":200,"work_id":20,"work_title":"Akira v2","authors":[],"library_id":1,"kind":"comic","files_count":1,"missing":false}"""

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class ComicViewModelTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    private val models = mutableListOf<ComicViewModel>()

    @Before fun setUp() = Dispatchers.setMain(Dispatchers.Unconfined)

    @After fun tearDown() {
        stop(models)
        Dispatchers.resetMain()
        scope.cancel()
        fake.stop()
    }

    private fun store() = ComicSettingsStore(
        PreferenceDataStoreFactory.create(scope = scope) {
            folder.newFile("settings.preferences_pb").also { it.delete() }
        },
    )

    private fun work(
        series: String = ""","series":{"id":5,"name":"Akira","index":2.0}""",
        direction: String? = "rtl",
    ) = """{"id":20,"title":"Akira v2","authors":[],"items":[],"locked_fields":[],"created_at":1,"updated_at":1,"genres":[],"tags":[]""" +
        (if (direction != null) ""","reading_direction":"$direction"""" else "") + series + "}"

    private fun serve(
        progress: String = "null",
        work: String = work(),
        seriesWorks: String =
            """{"id":10,"title":"Akira v1","kinds":["comic"],"missing":false,"item_id":100,"volume_number":1.0},""" +
                """{"id":20,"title":"Akira v2","kinds":["comic"],"missing":false,"item_id":200,"volume_number":2.0},""" +
                """{"id":30,"title":"Akira v3","kinds":["comic"],"missing":true,"item_id":300,"volume_number":3.0},""" +
                """{"id":40,"title":"Akira v4","kinds":["comic"],"missing":false,"item_id":400,"volume_number":4.0}""",
        visit: (suspend () -> Int?)? = null,
        beforeStart: () -> Unit = {},
        reading: ReadingTimer? = null,
        look: Boolean = false,
        handle: SavedStateHandle? = null,
        since: Long = 0,
    ): ComicViewModel {
        fake.json("GET", "/api/v1/items/200", ITEM)
        fake.json("GET", "/api/v1/works/20", work)
        fake.json("GET", "/api/v1/items/200/progress", progress)
        fake.json(
            "GET",
            "/api/v1/series/5",
            """{"id":5,"name":"Akira","work_count":4,"finished_count":0,"authors":[],"genres":[],"tags":[],"reading_direction":"rtl","works":[$seriesWorks]}""",
        )
        fake.json("PUT", "/api/v1/items/200/progress", """{"item_id":200,"locator":{},"percent":1.0,"updated_at":1,"changed_at":1}""")
        beforeStart()
        fake.start()
        val api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
        val clock = { 1_700_000_000_000 }
        return ComicViewModel(
            api,
            SeriesRepository(api) {},
            settings,
            scope,
            200,
            clock = clock,
            visit = visit,
            reading = reading,
            look = look,
            since = since,
            handle = handle,
        ).also { models += it }
    }

    private lateinit var settings: ComicSettingsStore

    private fun ready(vm: ComicViewModel): ComicLoadState.Ready {
        val end = System.currentTimeMillis() + 10_000
        while (System.currentTimeMillis() < end) {
            val s = vm.state.value
            if (s is ComicLoadState.Ready) return s
            if (s is ComicLoadState.Failed) throw AssertionError("failed: ${s.error}")
            Thread.sleep(20)
        }
        throw AssertionError("not ready")
    }

    @Test fun `opening a comic reads the work, the series, the saved page and the next volume`() {
        settings = store()
        val vm =
            serve(
                progress =
                    """{"item_id":200,"locator":{"type":"comic","page":37,"pages":180},"percent":20.5,"updated_at":1,"changed_at":1}""",
                // Asked for after the page; "no such comic" would close the one that is open.
                beforeStart = { fake.json("GET", "/api/v1/items/200/pages", """{"count":1,"pages":[{"index":0,"name":"1.jpg"}]}""") },
            )
        val comic = ready(vm).comic
        assertEquals("Akira v2", comic.title)
        assertEquals(37, comic.startPage)
        // the next one that can be opened: volume 3 is missing, so it is volume 4; it is asked for after the page
        vm.onPageShown()
        val end = System.currentTimeMillis() + 10_000
        while (ready(vm).comic.next == null && System.currentTimeMillis() < end) Thread.sleep(20)
        val next = ready(vm).comic.next!!
        assertEquals(400L, next.itemId)
        assertEquals(4.0, next.volumeNumber!!, 0.0)
    }

    @Test fun `the first time a manga series opens right to left, from the reading direction of its metadata`() {
        settings = store()
        val comic = ready(serve()).comic
        assertEquals(ReaderDirection.RTL, comic.settings.direction)
        assertEquals(1, comic.startPage)
    }

    @Test fun `a volume without a direction of its own takes the one of its series`() {
        settings = store()
        val comic = ready(serve(work = work(direction = null))).comic // the series says rtl
        assertEquals(ReaderDirection.RTL, comic.settings.direction)
    }

    @Test fun `a comic with no series and no direction opens left to right, and has no next volume`() {
        settings = store()
        val comic = ready(serve(work = work(series = "", direction = null))).comic
        assertEquals(ReaderDirection.LTR, comic.settings.direction)
        assertNull(comic.next)
    }

    @Test fun `settings are kept per series and come back for the next volume`() {
        settings = store()
        val vm = serve()
        ready(vm)
        vm.onSettingsChanged(ComicSettings(direction = ReaderDirection.LTR, theme = ReaderTheme.SEPIA, volumeKeys = true))
        // wait until DataStore has it
        val end = System.currentTimeMillis() + 5_000
        while (runBlocking { settings.load("series-5") } == null && System.currentTimeMillis() < end) Thread.sleep(20)
        val stored = runBlocking { settings.load("series-5") }!!
        assertEquals(ReaderTheme.SEPIA, stored.theme)
        assertEquals(ReaderDirection.LTR, stored.direction)
        assertTrue(stored.volumeKeys)
        assertNull("another series has its own", runBlocking { settings.load("series-6") })
    }

    @Test fun `a work without a series keeps its settings under its own key`() {
        assertEquals("series-5", ComicSettingsStore.key(5, 20))
        assertEquals("work-20", ComicSettingsStore.key(null, 20))
        assertEquals(ReaderDirection.WEBTOON, ComicSettingsStore.initial(ReadingDirection.Webtoon).direction)
        assertEquals(ReaderDirection.LTR, ComicSettingsStore.initial(null).direction)
    }

    @Test fun `what needs no other answer is asked for together, and the page list only once`() {
        settings = store()
        val together = CountDownLatch(2)

        fun waiting(
            path: String,
            body: String,
        ) = fake.on("GET", path) {
            together.countDown()
            // One after the other they would never meet here.
            if (together.await(10, TimeUnit.SECONDS)) FakeServer.jsonResponse(body) else FakeServer.jsonResponse("{}", 500)
        }
        val vm = serve(beforeStart = {
            waiting("/api/v1/items/200", ITEM)
            waiting("/api/v1/items/200/progress", "null")
            fake.json("GET", "/api/v1/items/200/pages", """{"count":1,"pages":[{"index":0,"name":"1.jpg"}]}""")
        })
        val comic = ready(vm).comic
        assertEquals("Akira v2", comic.title)
        assertEquals(1, runBlocking { comic.source.pages() }.size)
        vm.onPageShown()
        assertEquals(1, runBlocking { comic.source.pages() }.size)
        Thread.sleep(200)
        assertEquals(1, fake.requests.count { it.url.encodedPath.endsWith("/pages") })
    }

    @Test fun `a page list that failed is asked for again by the reader`() {
        settings = store()
        val comic = ready(serve()).comic // no route for the pages
        runBlocking {
            expectThrows<ApiException> { comic.source.pages() }
            fake.json("GET", "/api/v1/items/200/pages", """{"count":1,"pages":[{"index":0,"name":"1.jpg"}]}""")
            assertEquals(1, comic.source.pages().size)
        }
    }

    @Test fun `a page change is saved with the 409 rule of the progress API`() {
        settings = store()
        val vm = serve()
        ready(vm)
        vm.onPage(12, 48)
        val end = System.currentTimeMillis() + 5_000
        while (fake.requests.none { it.method == "PUT" } && System.currentTimeMillis() < end) Thread.sleep(20)
        val put = fake.requests.first { it.method == "PUT" }
        assertEquals("""{"locator":{"type":"comic","page":12,"pages":48},"percent":25.0,"updated_at":1700000000}""", put.body!!.utf8())
    }

    @Test fun `the start page is the saved page, or the first for a finished or unreadable position`() {
        fun info(
            locator: JsonObject,
            percent: Double,
        ) = ProgressInfoDto(1, locator, percent, 1, 1)

        fun page(p: Int) = JsonObject(mapOf("type" to JsonPrimitive("comic"), "page" to JsonPrimitive(p), "pages" to JsonPrimitive(100)))
        assertEquals(1, ComicViewModel.startPage(null))
        assertEquals(42, ComicViewModel.startPage(info(page(42), 42.0)))
        assertEquals(1, ComicViewModel.startPage(info(page(100), 100.0)))
        assertEquals(1, ComicViewModel.startPage(info(page(0), 0.0)))
        assertEquals(1, ComicViewModel.startPage(info(JsonObject(emptyMap()), 10.0)))
    }

    @Test fun `the next volume opens at its first page, unless it was read after the one before it was finished`() {
        settings = store()
        val credits =
            """{"item_id":200,"locator":{"type":"comic","page":178,"pages":180},"percent":98.9,"updated_at":1000,"changed_at":1000}"""
        assertEquals(178, ready(serve(progress = credits)).comic.startPage)
        assertEquals("of an earlier reading", 1, ready(serve(progress = credits, since = 1000)).comic.startPage)
        // The same screen made anew by Android later on: what was read in it since then counts.
        assertEquals(178, ready(serve(progress = credits, since = 999)).comic.startPage)
    }

    @Test fun `the last volume has no next card`() {
        settings = store()
        val vm =
            serve(
                seriesWorks =
                    """{"id":10,"title":"v1","kinds":["comic"],"missing":false,"item_id":100,"volume_number":1.0},""" +
                        """{"id":20,"title":"v2","kinds":["comic"],"missing":false,"item_id":200,"volume_number":2.0}""",
            )
        assertNull(ready(vm).comic.next)
    }

    @Test fun `just looking saves no page until the place is kept`() {
        settings = store()
        val vm = serve(look = true)
        ready(vm)
        vm.onPage(50, 180)
        Thread.sleep(200)
        assertEquals(0, fake.requests.count { it.method == "PUT" })

        vm.keepPlace()

        val deadline = System.currentTimeMillis() + 10_000
        while (fake.requests.none { it.method == "PUT" } && System.currentTimeMillis() < deadline) Thread.sleep(20)
        assertTrue(fake.requests.any { it.method == "PUT" })
    }

    @Test fun `what was chosen outlives the process - the place is kept, the visit is over`() {
        settings = store()
        val handle = SavedStateHandle()
        val looked = serve(look = true, handle = handle)
        ready(looked)
        looked.onPage(50, 180)
        looked.keepPlace()
        // Android ended the process: the same route with the same arguments, and what was saved.
        assertEquals(false, serve(look = true, handle = handle).looking.value)
        assertEquals(true, serve(look = true, handle = SavedStateHandle()).looking.value)

        val visited = serve(visit = { 5 }, handle = handle)
        assertEquals(5, ready(visited).comic.startPage)
        visited.onPage(6, 180)
        val again = serve(visit = { 5 }, handle = handle)
        ready(again)
        assertEquals("no visit any more", null, again.visitedPage)
    }

    @Test fun `a place kept after just looking counts the pages that are not hidden`() {
        settings = store()
        val vm = serve(look = true)
        ready(vm)
        // The last two pages are credits that were hidden: page 178 is the end.
        vm.onPages(List(180) { it >= 178 })
        vm.onPage(178, 180)

        vm.keepPlace()

        val deadline = System.currentTimeMillis() + 10_000
        while (fake.requests.none { it.method == "PUT" } && System.currentTimeMillis() < deadline) Thread.sleep(20)
        val put = fake.requests.first { it.method == "PUT" }
        val sent = put.body!!.utf8()
        assertTrue(sent, sent.contains("\"percent\":100"))
    }

    @Test fun `hiding asks how many comics have the page, hides it, and undo brings it back where the reader was`() {
        settings = store()
        var hidden = false

        fun list() =
            """{"count":180,"hidden_revision":1,"pages":[""" +
                (0 until 180).joinToString(",") { """{"index":$it,"name":"$it.jpg","hidden":${hidden && it == 36}}""" } +
                "]}"
        val vm =
            serve(beforeStart = {
                fake.on("GET", "/api/v1/items/200/pages") { FakeServer.jsonResponse(list()) }
                fake.on("POST", "/api/v1/items/200/pages/36/hide") {
                    if (it.url.queryParameter("dry_run") != "true") hidden = true
                    FakeServer.jsonResponse("""{"comics":3,"exact":false,"page_only":false}""")
                }
                fake.on("POST", "/api/v1/items/200/pages/36/show") {
                    hidden = false
                    FakeServer.jsonResponse("""{"comics":3,"exact":false,"page_only":false}""")
                }
            })

        fun until(what: String, done: () -> Boolean) {
            val end = System.currentTimeMillis() + 10_000
            while (!done()) {
                check(System.currentTimeMillis() < end) { "$what did not happen" }
                Thread.sleep(20)
            }
        }

        fun hiddenPages() = runBlocking { ready(vm).comic.source.pages() }.filter { it.hidden }.map { it.index }
        ready(vm)
        // The reader turns to page 37.
        vm.onPage(37, 180)

        vm.askToHide(36)
        until("the question") { vm.hiding.value is Hiding.Ask }
        assertEquals(3, (vm.hiding.value as Hiding.Ask).change.comics)
        assertEquals("only asked", emptyList<Int>(), hiddenPages())
        assertEquals(0, ready(vm).comic.jumps)

        vm.setHidden(36, hide = true)
        until("hiding") { vm.hiding.value == Hiding.Done(36) }
        assertEquals(listOf(36), hiddenPages())
        // The reader is built again at the page it was on, and goes on from there.
        assertEquals(37, ready(vm).comic.startPage)
        assertEquals(1, ready(vm).comic.jumps)

        vm.setHidden(36, hide = false)
        until("undo") { ready(vm).comic.jumps == 2 }
        assertNull(vm.hiding.value)
        assertEquals(emptyList<Int>(), hiddenPages())
        assertEquals(37, ready(vm).comic.startPage)
    }

    @Test fun `a visit to a clipping leaves the saved page until another page is turned to`() {
        settings = store()
        val vm =
            serve(
                progress =
                    """{"item_id":200,"locator":{"type":"comic","page":37,"pages":180},"percent":20.5,"updated_at":1,"changed_at":1}""",
                visit = { 5 },
            )
        assertEquals(5, ready(vm).comic.startPage)
        assertEquals(37, vm.returnPage.value)
        // The visited page reported again (a rebuilt reader): still a visit.
        vm.onPage(5, 180)
        Thread.sleep(200)
        assertEquals(0, fake.requests.count { it.method == "PUT" })

        vm.onPage(6, 180)
        val end = System.currentTimeMillis() + 10_000
        while (fake.requests.none { it.method == "PUT" }) {
            check(System.currentTimeMillis() < end) { "the turned page was not saved" }
            Thread.sleep(20)
        }
        assertEquals(null, vm.returnPage.value)
    }

    @Test
    fun `the next screen is turned to and timed per page, a jump is not`() {
        var now = 0L
        val paces = mutableListOf<Double>()
        val store =
            object : PaceStore {
                override fun samples(kind: String) = paces.toList()

                override fun add(
                    kind: String,
                    seconds: Double,
                ) {
                    paces += seconds
                }
            }
        val chunks = mutableListOf<ReadingChunk>()
        settings = store()
        val vm = serve(reading = ReadingTimer("comic", store, send = { chunks += it }, clock = { now }))
        ready(vm)

        fun show(
            at: Long,
            first: Int,
            last: Int = first,
        ) {
            now = at
            vm.onScreen(first, last, 40)
        }
        show(0, 1)
        show(10_000, 2, 3)
        // The spread is left by a jump to page 30 (no pace), which is then turned back from.
        show(30_000, 30)
        show(70_000, 29)
        assertEquals(listOf(10.0, 40.0), paces)
        now = 75_000
        vm.readingHidden()
        assertEquals(75, chunks.sumOf { it.seconds })
    }
}
