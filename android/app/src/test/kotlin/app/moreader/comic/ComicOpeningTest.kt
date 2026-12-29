package app.moreader.comic

import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.net.HttpTimeouts
import app.moreader.data.net.Reachability
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.SeriesCache
import app.moreader.data.repo.SeriesRepository
import app.moreader.data.sync.toEntity
import app.moreader.feature.comic.ComicSettings
import app.moreader.support.AccountFixture
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import app.moreader.support.Waves
import app.moreader.ui.comic.ComicLoadState
import app.moreader.ui.comic.ComicViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import mockwebserver3.MockResponse
import okhttp3.Request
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
import java.util.concurrent.atomic.AtomicInteger
import app.moreader.feature.comic.ReadingDirection as ReaderDirection

private const val WORK = "/api/v1/works/20"
private const val ITEM = "/api/v1/items/200"
private const val PAGES = "$ITEM/pages"
private const val PLACE = "$ITEM/progress"
private const val SERIES = "/api/v1/series/5"

/**
 * How many answers a comic's first page waits for (ADR 0035), with a server 200 ms away: [Waves]. And what may not
 * suffer from being quick: the place, another device's later one, a comic that is not the user's any more.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class ComicOpeningTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val waves = Waves(fake)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val models = mutableListOf<ComicViewModel>()
    private lateinit var a: AccountFixture
    private lateinit var settings: ComicSettingsStore

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        waves.json(WORK, work())
        waves.json(
            ITEM,
            """{"id":200,"work_id":20,"work_title":"Vol. 2","authors":[],"library_id":1,"kind":"comic","files_count":1,"missing":false}""",
        )
        waves.json(PLACE, place(37, at = 1_000))
        waves.json(PAGES, list(180))
        waves.json(
            SERIES,
            """{"id":5,"name":"S","work_count":2,"finished_count":0,"authors":[],"genres":[],"tags":[],"works":[""" +
                """{"id":20,"title":"Vol. 2","kinds":["comic"],"missing":false,"item_id":200,"volume_number":2.0},""" +
                """{"id":30,"title":"Vol. 3","kinds":["comic"],"missing":false,"item_id":300,"volume_number":3.0}]}""",
        )
        waves.json("/api/v1/auth/devices", """[{"id":3,"name":"Tablet","created_at":1,"last_seen":2,"current":false}]""")
        for (page in 0 until 200) waves.on("$PAGES/$page") { MockResponse.Builder().body("image").build() }
        fake.start()
        settings =
            ComicSettingsStore(
                PreferenceDataStoreFactory.create(scope = scope) { folder.newFile("settings.preferences_pb").also { it.delete() } },
            )
    }

    @After fun tearDown() {
        runBlocking {
            models.forEach {
                it.viewModelScope.coroutineContext.job
                    .cancelAndJoin()
            }
        }
        Dispatchers.resetMain()
        scope.cancel()
        fake.stop()
    }

    private fun work(
        pages: Int = 180,
        direction: String = "rtl",
    ) = """{"id":20,"title":"Vol. 2","authors":[],"items":[{"id":200,"library_id":1,"kind":"comic","files_count":1,""" +
        """"missing":false,"added_at":1,"pages":$pages}],"locked_fields":[],"created_at":1,"updated_at":1,""" +
        """"reading_direction":"$direction","series":{"id":5,"name":"S","index":2.0}}"""

    private fun list(count: Int) =
        """{"count":$count,"pages":[${(0 until count).joinToString(",") { """{"index":$it,"name":"$it.jpg"}""" }}]}"""

    private fun place(
        page: Int,
        at: Long,
    ) = """{"item_id":200,"locator":{"type":"comic","page":$page,"pages":180},"percent":${page / 1.8},""" +
        """"updated_at":$at,"changed_at":$at,"device_id":3}"""

    private fun account(reachability: Reachability? = null) {
        a = AccountFixture(fake, folder.newFolder(), reachability = reachability, timeouts = HttpTimeouts(callMs = 2_000))
    }

    private fun library() = LibraryRepository(a.session(), a.api, a.db, {}, a.progress, reachability = a.reachability)

    /** The page of its book was looked at here. */
    private fun lookedAt(
        pages: Int = 180,
        direction: String = "rtl",
    ) = runBlocking {
        waves.json(WORK, work(pages, direction))
        library().refreshWork(20)
        waves.json(WORK, work())
    }

    /** It was read here up to [page], and the server knows. */
    private fun readTo(page: Int) =
        runBlocking {
            val locator =
                JsonObject(mapOf("type" to JsonPrimitive("comic"), "page" to JsonPrimitive(page), "pages" to JsonPrimitive(180)))
            a.db.personal().upsertProgress(ProgressInfoDto(200, locator, page / 1.8, 1_000, 1_000, deviceId = 3).toEntity(1))
        }

    private fun open(): ComicViewModel =
        ComicViewModel(
            a.api,
            SeriesRepository(a.api, SeriesCache(a.db.journal(), 1), a.reachability) {},
            settings,
            scope,
            200,
            progress = a.progress,
            known = library(),
        ).also { models += it }

    private fun ready(vm: ComicViewModel) =
        runBlocking { withTimeout(10_000) { vm.state.first { it is ComicLoadState.Ready } as ComicLoadState.Ready } }.comic

    private fun failed(vm: ComicViewModel) =
        runBlocking { withTimeout(10_000) { vm.state.first { it is ComicLoadState.Failed } as ComicLoadState.Failed } }.error

    /** What the reader does as soon as it can: the image of the page the comic opens at. The wave it was asked for in. */
    private fun firstPage(vm: ComicViewModel): Int {
        val comic = ready(vm)
        runBlocking { comic.source.pages() }
        val url = comic.source.imageRequest(comic.startPage - 1, 1280).toString()
        a.http.client
            .newCall(Request.Builder().url(url).build())
            .execute()
            .close()
        return waves.await("$PAGES/${comic.startPage - 1}")
    }

    /** Asked for from a clean slate: the answers before this do not count. */
    private fun afresh() = waves.restart()

    @Test fun `a comic read here before asks for its page before the server has answered anything`() {
        account()
        lookedAt()
        readTo(37)
        afresh()

        val vm = open()
        assertEquals(1, firstPage(vm))
        val comic = ready(vm)
        assertEquals(37, comic.startPage)
        assertEquals("Vol. 2", comic.title)
        assertEquals(ReaderDirection.RTL, comic.settings.direction)
        assertEquals("another device's place is asked about at once", 1, waves.of(PLACE))
        for (path in listOf(PAGES, WORK, SERIES)) assertNull("$path waits for the page", waves.of(path))
        vm.onPageShown()
        for (path in listOf(PAGES, WORK, SERIES)) waves.await(path)
        assertNull("the item is known", waves.of(ITEM))
        // The volume that follows comes with the answer.
        runBlocking { withTimeout(10_000) { vm.state.first { (it as? ComicLoadState.Ready)?.comic?.next?.itemId == 300L } } }
    }

    @Test fun `a comic that was looked at but not read here waits for one answer, the place`() {
        account()
        lookedAt()
        afresh()

        val vm = open()
        assertEquals(2, firstPage(vm))
        assertEquals("the server's place", 37, ready(vm).startPage)
    }

    @Test fun `a comic nobody knows here waits for its item and its book, not for the page list or the series`() {
        account()

        val vm = open()
        assertEquals(3, firstPage(vm))
        assertEquals(37, ready(vm).startPage)
        assertNull("nobody needs the list yet", waves.of(PAGES))
        // And is known from then on.
        runBlocking { withTimeout(10_000) { while (library().find(200)?.pages != 180) delay(20) } }
    }

    @Test fun `a page that cannot be shown does not keep the rest from being asked`() {
        account()
        lookedAt()
        readTo(37)
        afresh()
        ready(open())
        waves.await(PAGES)
    }

    @Test fun `a page list that takes long does not hold the page back`() {
        account()
        lookedAt()
        val asked = AtomicInteger()
        waves.on(PAGES) {
            asked.incrementAndGet()
            Thread.sleep(1_500) // the archive is opened from a disk that was asleep
            FakeServer.jsonResponse(list(180))
        }
        afresh()

        val began = System.nanoTime()
        val vm = open()
        val comic = ready(vm)
        assertEquals(180, runBlocking { comic.source.pages() }.size)
        assertTrue("waited for the list", (System.nanoTime() - began) / 1_000_000 < 1_200)
        vm.onPageShown()
        assertEquals("the list came after all", 180, runBlocking { comic.source.confirmed() }!!.size)
        assertEquals(1, asked.get())
    }

    @Test fun `the reader that waits for the real list does not have it asked for before the page`() {
        account()
        lookedAt()
        readTo(37)
        afresh()

        val vm = open()
        val comic = ready(vm)
        // What the reader does as soon as it has the counted pages.
        val real = scope.async { comic.source.confirmed() }
        waves.await(PLACE)
        runBlocking { delay(300) }
        assertNull("the server opens the archive for the page alone", waves.of(PAGES))
        vm.onPageShown()
        assertEquals(180, runBlocking { withTimeout(10_000) { real.await() } }?.size)
    }

    @Test fun `another device's later place is offered, not lost and not jumped to`() {
        account()
        lookedAt()
        readTo(37)
        waves.json(PLACE, place(90, at = 2_000))
        afresh()

        val vm = open()
        assertEquals(37, ready(vm).startPage)
        val offer = runBlocking { withTimeout(10_000) { vm.newer.first { it != null } } }!!
        assertEquals(90, offer.page)
        assertEquals("Tablet", offer.deviceName)
        assertTrue("nothing was sent", fake.requests.none { it.method == "PUT" })
        vm.answerNewer(accept = true)
        assertEquals(90, ready(vm).startPage)
    }

    @Test fun `opening saves nothing, turning a page does`() {
        account()
        lookedAt()
        readTo(37)
        fake.json("PUT", PLACE, place(38, at = 3_000))
        val vm = open()
        ready(vm)
        vm.onPage(37, 180)
        Thread.sleep(300)
        assertTrue(fake.requests.none { it.method == "PUT" })
        vm.onPage(38, 180)
        runBlocking { withTimeout(10_000) { while (fake.requests.none { it.method == "PUT" }) delay(20) } }
        assertEquals(38, ComicViewModel.startPage(runBlocking { a.progress.local(200) }))
    }

    @Test fun `a place beyond the pages that were counted waits for the real list`() {
        account()
        lookedAt(pages = 20) // counted before the file was replaced by a longer one
        readTo(37)
        waves.json(PAGES, list(180))
        waves.json(WORK, work(pages = 20))
        afresh()

        val comic = ready(open())
        assertEquals(37, comic.startPage)
        assertEquals("not 20, where page 37 would be another", 180, runBlocking { comic.source.pages() }.size)
    }

    @Test fun `a comic whose pages nobody counted waits for the list, and says when there is none`() {
        account()
        waves.json(WORK, work().replace(""","pages":180""", ""))
        val comic = ready(open())
        assertEquals(180, runBlocking { comic.source.pages() }.size)

        waves.json(PAGES, """{"error":"not_a_comic","message":"The pages cannot be read."}""", 422)
        assertEquals(422, (failed(open()) as LoadError.Server).status)
    }

    @Test fun `a comic that is not the user's any more closes`() {
        account()
        lookedAt()
        readTo(37)
        for (path in listOf(PAGES, WORK, ITEM)) waves.json(path, """{"error":"not_found","message":"No such item."}""", 404)
        val vm = open()
        vm.onPageShown() // from the cache of the images
        assertEquals(404, (failed(vm) as LoadError.Server).status)
    }

    @Test fun `with the server away there is nothing to show, and the screen says why`() {
        val away = Reachability(scope, probe = { a.api.info().let { true } }, delaysMs = listOf(60_000))
        account(away)
        lookedAt()
        readTo(37)
        fake.broken = Broken.Closed
        assertEquals(LoadError.Offline, failed(open()))
        // Known to be away: not even tried.
        runBlocking { withTimeout(10_000) { away.online.first { !it } } }
        assertEquals(LoadError.Offline, failed(open()))
    }

    @Test fun `an answer the server fails to give about the list or the book closes nothing`() {
        account()
        lookedAt()
        readTo(37)
        for (path in listOf(PAGES, WORK, SERIES)) waves.json(path, """{"error":"internal","message":"oops"}""", 500)
        afresh()
        val vm = open()
        ready(vm)
        for (path in listOf(PAGES, WORK, SERIES)) waves.await(path)
        Thread.sleep(500)
        assertTrue(vm.state.value is ComicLoadState.Ready)
        firstPage(vm)
    }

    @Test fun `what an earlier try is told does not close the next one`() {
        account()
        lookedAt()
        readTo(37)
        waves.json(PAGES, """{"error":"not_found","message":"No such item."}""", 404)
        val vm = open()
        ready(vm)
        waves.await(PAGES)
        waves.json(PAGES, list(180))
        vm.load() // "Retry", while the refusal is on its way
        Thread.sleep(600)
        assertTrue(vm.state.value.toString(), vm.state.value is ComicLoadState.Ready)
    }

    @Test fun `a page that is on screen stays there when the server goes away`() {
        account(Reachability(scope, probe = { a.api.info().let { true } }, delaysMs = listOf(60_000)))
        lookedAt()
        readTo(37)
        fake.broken = Broken.Closed
        val vm = open()
        vm.onPageShown()
        ready(vm)
        runBlocking { withTimeout(10_000) { a.reachability!!.online.first { !it } } }
        Thread.sleep(200)
        assertTrue(vm.state.value is ComicLoadState.Ready)
    }

    @Test fun `a book found out to be read the other way round is, unless somebody chose or reads already`() {
        account()
        lookedAt(direction = "ltr")
        readTo(37)
        val vm = open()
        assertEquals(ReaderDirection.LTR, ready(vm).settings.direction)
        runBlocking {
            withTimeout(10_000) {
                vm.state.first { (it as ComicLoadState.Ready).comic.settings.direction == ReaderDirection.RTL }
            }
        }

        lookedAt(direction = "ltr")
        runBlocking { settings.save("series-5", ComicSettings(direction = ReaderDirection.LTR)) }
        afresh()
        val chosen = open()
        ready(chosen)
        waves.await(WORK)
        Thread.sleep(500)
        assertEquals(ReaderDirection.LTR, ready(chosen).settings.direction)
    }

    @Test fun `an item that was moved to another book is found there`() {
        account()
        lookedAt()
        waves.json(WORK, """{"error":"not_found","message":"No such work."}""", 404) // merged into another one
        waves.json(
            ITEM,
            """{"id":200,"work_id":21,"work_title":"New","authors":[],"library_id":1,"kind":"comic","files_count":1,"missing":false}""",
        )
        waves.json("/api/v1/works/21", work().replace("\"id\":20,\"title\":\"Vol. 2\"", "\"id\":21,\"title\":\"New\""))
        assertEquals("New", ready(open()).title)
    }

    @Test fun `an item that is in another book than the phone knew is opened again as what it is, once`() {
        account()
        lookedAt()
        readTo(37)
        waves.json(
            ITEM,
            """{"id":200,"work_id":21,"work_title":"New","authors":[],"library_id":1,"kind":"comic","files_count":1,"missing":false}""",
        )
        // The old book is still there, without this comic.
        waves.json(WORK, work().replace("\"id\":200,\"library_id\"", "\"id\":201,\"library_id\""))
        val moved = work().replace("\"id\":20,\"title\":\"Vol. 2\"", "\"id\":21,\"title\":\"New\"")
        waves.json("/api/v1/works/21", moved.replace("\"id\":5,\"name\":\"S\"", "\"id\":6,\"name\":\"T\""))
        val vm = open()
        assertEquals("Vol. 2", ready(vm).title)
        vm.onPageShown()
        val now = runBlocking { withTimeout(10_000) { vm.state.first { (it as? ComicLoadState.Ready)?.comic?.title == "New" } } }
        assertEquals("at the same place", 37, (now as ComicLoadState.Ready).comic.startPage)
        vm.onPageShown()
        Thread.sleep(500)
        assertEquals("New", ready(vm).title)
        assertEquals("asked about once more, not for ever", 2, fake.requests.count { it.url.encodedPath == "/api/v1/works/21" })
    }

    @Test fun `the last page that was counted is not the end of a comic that has more`() {
        account()
        lookedAt(pages = 100) // before the file was replaced by a longer one
        waves.json(WORK, work(pages = 100))
        readTo(99)
        val vm = open()
        assertEquals(100, runBlocking { ready(vm).source.pages() }.size)
        vm.onPage(100, 100)
        vm.onPageShown() // the list of 180 comes
        val saved = {
            runBlocking { a.progress.local(200) }!!
        }
        runBlocking { withTimeout(10_000) { while (saved().percent >= 100.0 || saved().percent < 1) delay(20) } }
        assertEquals("the next opening goes on here", 100, ComicViewModel.startPage(saved()))
    }
}
