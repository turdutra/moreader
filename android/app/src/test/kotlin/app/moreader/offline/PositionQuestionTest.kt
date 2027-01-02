package app.moreader.offline

import app.moreader.data.model.ItemKind
import app.moreader.data.outbox.DrainResult
import app.moreader.data.repo.BookRepository
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.support.AccountFixture
import app.moreader.support.FakeBooks
import app.moreader.support.FakeServer
import app.moreader.support.stop
import app.moreader.ui.reader.ReaderLoad
import app.moreader.ui.reader.ReaderViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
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
import java.net.NoRouteToHostException

/** "This device never replaces a position that another device moved further, without asking" (ADR 0015). */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class PositionQuestionTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val books = FakeBooks(fake)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var a: AccountFixture
    private lateinit var repo: BookRepository
    private val item get() = books.item(1)

    /** What the server holds, as another device (3) or this one (8) left it; null: nothing. */
    @Volatile
    private var server: String? = null

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        books.add(1)
        fake.on("GET", "/api/v1/items/$item/progress") { FakeServer.jsonResponse(server ?: "null") }
        fake.on("PUT", "/api/v1/items/$item/progress") { request ->
            val sent = request.body!!.utf8()
            val row = """{"item_id":$item,""" + sent.drop(1).dropLast(1) + ""","changed_at":1,"device_id":8}"""
            server = row
            FakeServer.jsonResponse(row)
        }
        fake.json(
            "GET",
            "/api/v1/auth/devices",
            """[{"id":8,"name":"Phone","created_at":1,"last_seen":2,"current":true},""" +
                """{"id":3,"name":"Kobo","created_at":1,"last_seen":2,"current":false}]""",
        )
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        a.seconds = 5_000
        runBlocking {
            a.downloads.enqueue(a.downloads.plan(listOf(1)))
            a.downloads.run(item)
        }
        repo =
            BookRepository(a.api, folder.newFolder("books"), {}, clock = { a.seconds }, downloads = a.downloads, progress = a.progress)
    }

    private val models = mutableListOf<ReaderViewModel>()

    @After fun tearDown() {
        stop(models)
        Dispatchers.resetMain()
        scope.cancel()
        a.close()
        fake.stop()
    }

    private fun at(
        chapter: Int,
        updatedAt: Long,
        device: Int = 3,
    ) = """{"item_id":$item,"locator":{"href":"ch$chapter.xhtml","locations":{"totalProgression":0.$chapter}},""" +
        """"percent":${chapter * 10}.0,"updated_at":$updatedAt,"changed_at":$updatedAt,"device_id":$device}"""

    private fun position(chapter: Int) = BookPosition("ch$chapter.xhtml", totalProgression = chapter / 10.0)

    private fun puts() = fake.requests.count { it.method == "PUT" }

    private fun open(): ReaderViewModel {
        val prefs =
            object : ReaderPrefsStore {
                override val prefs = MutableStateFlow(ReaderPrefs())

                override suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs) = Unit
            }
        val vm = ReaderViewModel(repo, item, ItemKind.Epub, "Work 1", prefs, scope, saveDelayMs = 0).also { models += it }
        runBlocking { withTimeout(10_000) { vm.load.first { it is ReaderLoad.Ready } } }
        return vm
    }

    private fun turn(
        vm: ReaderViewModel,
        chapter: Int,
    ) {
        a.seconds++
        vm.userTurned()
        vm.onPosition(position(chapter))
        vm.flush()
    }

    private suspend fun stored() = a.progress.local(item)!!.percent

    private suspend fun until(condition: suspend () -> Boolean) = withTimeout(10_000) { while (!condition()) delay(20) }

    /** This device read up to chapter 2 and the server has it. */
    private suspend fun readToTwo() {
        server = at(2, updatedAt = 1_000, device = 8)
        a.progress.get(item)
    }

    @Test fun `its own earlier saves never raise the question`() =
        runBlocking {
            readToTwo()
            val vm = open()
            turn(vm, 3)
            turn(vm, 4)
            turn(vm, 5)
            // Saves may be merged on the way: the last place is what counts.
            until { server!!.contains("ch5.xhtml") }
            assertNull(vm.newer.value)
        }

    @Test fun `page turns while the question is up reach the phone and not the server, and dismissing is no answer`() =
        runBlocking {
            readToTwo()
            val vm = open()
            server = at(7, updatedAt = 2_000)
            turn(vm, 3)
            withTimeout(10_000) { vm.newer.first { it != null } }
            turn(vm, 4)
            until { stored() == 40.0 }
            assertEquals(0, puts())

            vm.dismissNewer()
            turn(vm, 5)
            until { stored() == 50.0 }
            vm.flush()
            delay(300)
            assertNull("not asked again while reading on", vm.newer.value)
            assertEquals("and still nothing sent", 0, puts())

            // The next opening asks.
            val again = open()
            val offer = withTimeout(10_000) { again.newer.first { it != null }!! }
            assertEquals("ch7.xhtml", offer.position.href)
            assertEquals(0, puts())
        }

    @Test fun `stay without having read sends nothing`() =
        runBlocking {
            readToTwo()
            server = at(7, updatedAt = 2_000)
            val vm = open()
            withTimeout(10_000) { vm.newer.first { it != null } }
            vm.answerNewer(accept = false)
            vm.flush()
            delay(300)
            assertEquals(0, puts())
        }

    @Test fun `a page turned offline is held on reconnect when another device is further, even with the app closed`() =
        runBlocking {
            readToTwo()
            a.http.down = NoRouteToHostException()
            turn(open(), 3)
            until {
                a.db
                    .outbox()
                    .all(1, 7)
                    .isNotEmpty()
            }
            server = at(7, updatedAt = 2_000)
            a.http.down = null

            // The background sender, no reader open.
            val result: DrainResult = a.drain()
            assertEquals(1, result.waiting)
            assertEquals(0, puts())
            a.drain()
            assertEquals(0, puts())
            // A sync does not replace what waits either.
            assertEquals(30.0, stored(), 0.0)

            val vm = open()
            val offer = withTimeout(10_000) { vm.newer.first { it != null }!! }
            assertEquals("ch7.xhtml", offer.position.href)
            assertEquals(0, puts())
            vm.answerNewer(accept = true)
            until {
                a.db
                    .outbox()
                    .all(1, 7)
                    .isEmpty()
            }
            assertEquals(0, puts())
        }

    @Test fun `a book never opened here asks about any place another device left`() =
        runBlocking {
            server = at(7, updatedAt = 2_000)
            a.http.down = NoRouteToHostException()
            val vm = open()
            turn(vm, 1)
            until {
                a.db
                    .outbox()
                    .all(1, 7)
                    .isNotEmpty()
            }
            a.http.down = null
            assertEquals(1, a.drain().waiting)
            assertEquals(0, puts())
        }

    @Test fun `a clipping visit goes back to another device's later place`() =
        runBlocking {
            readToTwo()
            server = at(7, updatedAt = 2_000)
            val prefs =
                object : ReaderPrefsStore {
                    override val prefs = MutableStateFlow(ReaderPrefs())

                    override suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs) = Unit
                }
            val vm = ReaderViewModel(repo, item, ItemKind.Epub, "Work 1", prefs, scope, visit = { position(1) })
            withTimeout(10_000) { vm.returnTo.first { it?.href == "ch7.xhtml" } }
            assertNull(vm.newer.value)
            assertTrue(puts() == 0)
        }

    @Test fun `a place the server was too busy to tell is not taken for none`() =
        runBlocking {
            fake.json("GET", "/api/v1/items/$item/progress", """{"error":"busy","message":"later"}""", 503)
            val vm = open()
            turn(vm, 1)
            until { a.progress.unsent(item) }
            assertEquals(0, puts())
            server = at(7, updatedAt = 2_000)
            fake.on("GET", "/api/v1/items/$item/progress") { FakeServer.jsonResponse(server!!) }
            assertEquals("the page turned here waits for the answer", 1, a.drain().waiting)
            assertEquals(0, puts())
        }

    @Test fun `a reader that was left open has nothing to say when it is closed`() =
        runBlocking {
            readToTwo()
            val vm = open()
            turn(vm, 3)
            until { puts() == 1 && !a.progress.unsent(item) }
            // Another device reads on meanwhile.
            server = at(7, updatedAt = 9_000)
            a.seconds = 20_000
            vm.flush()
            assertNull(a.progress.settle(item))
            assertEquals(1, puts())
        }
}
