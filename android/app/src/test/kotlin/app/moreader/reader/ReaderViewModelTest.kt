package app.moreader.reader

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import app.moreader.data.model.ItemKind
import app.moreader.data.net.AuthState
import app.moreader.data.repo.BookRepository
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.feature.reader.prefs.ReaderTheme
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.ui.reader.ReaderLoad
import app.moreader.ui.reader.ReaderViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

private class MemoryPrefs : ReaderPrefsStore {
    val state = MutableStateFlow(ReaderPrefs())
    override val prefs get() = state

    override suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs) {
        state.value = transform(state.value).normalized()
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
class ReaderViewModelTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val prefs = MemoryPrefs()
    private val now = 1_800_000_000L

    @Before fun setUp() = Dispatchers.setMain(Dispatchers.Unconfined)

    /** A view model still at work when Main is reset fails whichever test runs next: they are stopped first. */
    private val models = mutableListOf<ReaderViewModel>()

    @After fun tearDown() {
        runBlocking {
            models.forEach {
                it.viewModelScope.coroutineContext.job
                    .cancelAndJoin()
            }
            saveScope.coroutineContext.job.cancelAndJoin()
        }
        Dispatchers.resetMain()
        fake.stop()
    }

    private val saveScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    private val book = ByteArray(5_000) { it.toByte() }

    private fun viewModel(
        mine: String = """null""",
        stale: List<String> = emptyList(),
        store: ViewModelStore? = null,
        visit: (suspend () -> BookPosition?)? = null,
        clock: () -> Long = System::currentTimeMillis,
        look: Boolean = false,
        handle: SavedStateHandle? = null,
        since: Long = 0,
    ): ReaderViewModel {
        fake.start()
        val http = TestHttp(listOf(fake.baseUrl))
        http.auth.credentials = AuthState.Credentials(fake.baseUrl, "tok")
        fake.json(
            "GET",
            "/api/v1/items/5/files",
            """[{"id":11,"path":"Dune.epub","size":${book.size},"missing":false,"content_type":"application/epub+zip","content_url":"/api/v1/files/11/content"}]""",
        )
        fake.on("GET", "/api/v1/files/11/content") {
            MockResponse
                .Builder()
                .code(200)
                .body(Buffer().write(book))
                .build()
        }
        fake.json("GET", "/api/v1/items/5/progress", mine)
        fake.json("GET", "/api/v1/auth/devices", """[{"id":3,"name":"Kobo Libra","created_at":1,"last_seen":2,"current":false}]""")
        val answers = stale.iterator()
        val puts = AtomicInteger()
        fake.on("PUT", "/api/v1/items/5/progress") {
            puts.incrementAndGet()
            if (answers.hasNext()) {
                MockResponse
                    .Builder()
                    .code(409)
                    .addHeader("Content-Type", "application/json")
                    .body(answers.next())
                    .build()
            } else {
                FakeServer.jsonResponse("""{"item_id":5,"locator":{"href":"a"},"percent":1.0,"updated_at":$now,"changed_at":$now}""")
            }
        }
        val repo = BookRepository(http.api(fake.baseUrl), folder.newFolder(), {}, clock = { now })

        fun build() =
            ReaderViewModel(
                repo,
                5,
                ItemKind.Epub,
                "Dune",
                prefs,
                saveScope,
                saveDelayMs = 0,
                visit = visit,
                clock = clock,
                look = look,
                since = since,
                handle = handle,
            )
        // In a store the view model is cleared like a screen's: its own scope is cancelled with it.
        return if (store == null) {
            build().also { models += it }
        } else {
            ViewModelProvider.create(store, viewModelFactory { initializer { build() } })[ReaderViewModel::class.java]
        }
    }

    private fun puts() = fake.requests.filter { it.method == "PUT" }

    private fun conflict(
        href: String,
        total: Double,
        updatedAt: Long = now + 60,
        device: Int = 3,
    ) = """{"error":"stale_progress","message":"newer","current":{"item_id":5,""" +
        """"locator":{"href":"$href","type":"application/xhtml+xml","locations":{"progression":0.5,"totalProgression":$total}},""" +
        """"percent":${total * 100},"updated_at":$updatedAt,"changed_at":$updatedAt,"device_id":$device}}"""

    private suspend fun ReaderViewModel.ready(): ReaderLoad.Ready = withTimeout(10_000) {
        load.first { it is ReaderLoad.Ready } as ReaderLoad.Ready
    }

    @Test fun `a visit to a clipping saves nothing until the user turns a page themselves`() =
        runBlocking {
            var time = 0L
            val spot = BookPosition("ch1.xhtml", totalProgression = 0.1)
            val vm =
                viewModel(
                    mine =
                        """{"item_id":5,"locator":{"href":"ch9.xhtml","locations":{"totalProgression":0.9}},""" +
                            """"percent":90.0,"updated_at":5,"changed_at":5}""",
                    visit = { spot },
                    clock = { time },
                )
            val ready = vm.ready()
            assertEquals(spot, ready.start)
            assertEquals("ch9.xhtml", vm.returnTo.value!!.href)
            // A rotation or a change of font moves the reader without the user: not saved, nor is closing.
            vm.onPosition(spot.copy(totalProgression = 0.11))
            vm.flush()
            time = 10_000
            vm.userTurned()
            time = 20_000 // the gesture led nowhere: a later layout change is still not the user's place
            vm.onPosition(spot.copy(totalProgression = 0.12))
            vm.flush()
            assertTrue(puts().isEmpty())
            // A rebuilt reader opens where it was.
            assertEquals(0.12, vm.resumeAt(ready.start)!!.totalProgression!!, 0.0)

            vm.userTurned()
            vm.onPosition(spot.copy(href = "ch2.xhtml", totalProgression = 0.2))
            withTimeout(10_000) { while (puts().isEmpty()) delay(20) }
            assertTrue("ch2.xhtml" in puts().single().body!!.utf8())
            assertEquals(null, vm.returnTo.value)
        }

    @Test fun `just looking saves nothing until the place is kept`() =
        runBlocking {
            val vm = viewModel(look = true)
            vm.ready()
            vm.userTurned()
            vm.onPosition(BookPosition("ch2.xhtml", totalProgression = 0.2))
            vm.readHere()
            vm.flush()
            delay(200)
            assertTrue(puts().isEmpty())

            vm.keepPlace()

            withTimeout(10_000) { while (puts().isEmpty()) delay(20) }
            assertTrue("ch2.xhtml" in puts().first().body!!.utf8())
            assertEquals(false, vm.looking.value)
        }

    @Test fun `the next book of a series opens at its beginning, unless it was read after the one before it was finished`() =
        runBlocking {
            val notes =
                """{"item_id":5,"locator":{"href":"ch9.xhtml","locations":{"totalProgression":0.97}},""" +
                    """"percent":97.0,"updated_at":1000,"changed_at":1000}"""
            assertEquals("ch9.xhtml", viewModel(notes).ready().start?.href)
            assertEquals(null, viewModel(notes, since = 1000).ready().start)
            assertEquals("ch9.xhtml", viewModel(notes, since = 999).ready().start?.href)
        }

    @Test fun `a place that was kept stays kept when Android ends the process`() =
        runBlocking {
            val handle = SavedStateHandle()
            val first = viewModel(look = true, handle = handle)
            first.ready()
            first.keepPlace()
            // The same route, which still says "just look", and what was saved.
            val again = viewModel(look = true, handle = handle)
            assertEquals(false, again.looking.value)
            again.ready()
            again.userTurned()
            again.onPosition(BookPosition("ch3.xhtml", totalProgression = 0.3))
            withTimeout(10_000) { while (puts().isEmpty()) delay(20) }
            assertTrue("ch3.xhtml" in puts().first().body!!.utf8())
        }

    @Test fun `a visit that is over stays over when Android ends the process`() =
        runBlocking {
            val mine =
                """{"item_id":5,"locator":{"href":"ch9.xhtml","locations":{"totalProgression":0.9}},""" +
                    """"percent":90.0,"updated_at":5,"changed_at":5}"""
            val handle = SavedStateHandle()
            val spot = BookPosition("ch1.xhtml", totalProgression = 0.1)
            val first = viewModel(mine, visit = { spot }, handle = handle)
            assertEquals(spot, first.ready().start)
            first.endVisit()
            val again = viewModel(mine, visit = { spot }, handle = handle).ready()
            assertEquals("where the book was read to, not the clipping", "ch9.xhtml", again.start!!.href)
        }

    @Test fun `starting to read aloud ends a visit where the reader is`() =
        runBlocking {
            val spot = BookPosition("ch1.xhtml", totalProgression = 0.1)
            val vm = viewModel(visit = { spot })
            vm.ready()
            vm.onPosition(spot.copy(totalProgression = 0.11))
            assertTrue(puts().isEmpty())
            vm.readHere()
            withTimeout(10_000) { while (puts().isEmpty()) delay(20) }
            assertTrue("0.11" in puts().single().body!!.utf8())
        }

    @Test fun `opens the book at the position the server holds`() =
        runBlocking {
            val vm =
                viewModel(
                    mine =
                        """{"item_id":5,"locator":{"href":"OEBPS/ch2.xhtml","locations":{"progression":0.25,"totalProgression":0.4}},""" +
                            """"percent":40.0,"updated_at":1,"changed_at":1}""",
                )
            val ready = vm.ready()
            assertEquals("OEBPS/ch2.xhtml", ready.start!!.href)
            assertEquals(5_000, ready.book.file.length())
        }

    @Test fun `a position that cannot be read does not stop the book from opening`() =
        runBlocking {
            val vm = viewModel(mine = """{"error":"boom"}""")
            fake.json("GET", "/api/v1/items/5/progress", """{"error":"boom","message":"x"}""", code = 500)
            assertNull(vm.ready().start)
        }

    @Test fun `a failed download offers a retry`() =
        runBlocking {
            val vm = viewModel()
            vm.ready()
            fake.json("GET", "/api/v1/items/5/files", """{"error":"boom","message":"x"}""", code = 500)
            folder.root
                .walk()
                .filter { it.isFile }
                .forEach { it.delete() } // nothing on the device to open
            vm.retry()
            val failed = withTimeout(10_000) { vm.load.first { it is ReaderLoad.Failed } as ReaderLoad.Failed }
            assertEquals(false, failed.noFile)
        }

    @Test fun `positions are saved, and the last one at the latest on flush`() =
        runBlocking {
            val vm = viewModel()
            vm.ready()
            vm.onPosition(BookPosition("OEBPS/ch1.xhtml", progression = 0.1, totalProgression = 0.05))
            vm.onPosition(BookPosition("OEBPS/ch2.xhtml", progression = 0.2, totalProgression = 0.45))
            vm.flush()
            // the first goes at once (no delay in this test), the second waits for it and goes on flush
            withTimeout(5_000) { while (puts().size < 2) kotlinx.coroutines.delay(10) }
            val body = Json.parseToJsonElement(puts().last().body!!.utf8()).jsonObject
            assertEquals("OEBPS/ch2.xhtml", body["locator"]!!.jsonObject["href"]!!.jsonPrimitive.content)
            assertEquals("45.0", body["percent"]!!.jsonPrimitive.content)
        }

    @Test fun `a position saved as the screen closes still completes`() =
        runBlocking {
            val store = ViewModelStore()
            val vm = viewModel(store = store)
            vm.ready()
            // the server answers a moment later, with a newer position: only a save that outlives the screen sees it
            fake.on("PUT", "/api/v1/items/5/progress") {
                MockResponse
                    .Builder()
                    .code(409)
                    .addHeader("Content-Type", "application/json")
                    .body(conflict("OEBPS/ch3.xhtml", 0.8))
                    .headersDelay(300, TimeUnit.MILLISECONDS)
                    .build()
            }
            vm.onPosition(BookPosition("OEBPS/ch1.xhtml", progression = 0.1, totalProgression = 0.1))
            vm.flush()
            store.clear() // back navigation: onCleared, and the view model's own scope is cancelled

            val offer = withTimeout(5_000) { vm.newer.first { it != null }!! }
            assertEquals("OEBPS/ch3.xhtml", offer.position.href)
            assertEquals(1, puts().size)
        }

    @Test fun `a 409 offers the newer position with the device's name, and jumping adopts it`() =
        runBlocking {
            val vm = viewModel(stale = listOf(conflict("OEBPS/ch3.xhtml", 0.8)))
            vm.ready()
            vm.onPosition(BookPosition("OEBPS/ch1.xhtml", progression = 0.1, totalProgression = 0.1))
            val offer = withTimeout(5_000) { vm.newer.first { it != null }!! }
            assertEquals("Kobo Libra", offer.deviceName)
            assertEquals("OEBPS/ch3.xhtml", offer.position.href)
            assertEquals(80.0, offer.position.percent, 0.0)
            assertEquals(1, puts().size)
            vm.answerNewer(accept = true)
            assertNull(vm.newer.value)
            assertEquals("no second write: the reader jumps and its next positions are saved as usual", 1, puts().size)
        }

    @Test fun `staying where I am overwrites the newer position, dated after it`() =
        runBlocking {
            val vm = viewModel(stale = listOf(conflict("OEBPS/ch3.xhtml", 0.8, updatedAt = now + 60)))
            vm.ready()
            vm.onPosition(BookPosition("OEBPS/ch1.xhtml", progression = 0.1, totalProgression = 0.1))
            withTimeout(5_000) { vm.newer.first { it != null } }
            vm.answerNewer(accept = false)
            withTimeout(5_000) { while (puts().size < 2) kotlinx.coroutines.delay(10) }
            val second = Json.parseToJsonElement(puts()[1].body!!.utf8()).jsonObject
            assertEquals("OEBPS/ch1.xhtml", second["locator"]!!.jsonObject["href"]!!.jsonPrimitive.content)
            assertTrue((second["updated_at"]!!.jsonPrimitive.content.toLong()) >= now + 60)
            assertNull(vm.newer.value)
        }

    @Test fun `a newer position at the same place is simply overwritten`() =
        runBlocking {
            val vm = viewModel(stale = listOf(conflict("OEBPS/ch1.xhtml", 0.1)))
            vm.ready()
            vm.onPosition(BookPosition("OEBPS/ch1.xhtml", progression = 0.5, totalProgression = 0.1))
            withTimeout(5_000) { while (puts().size < 2) kotlinx.coroutines.delay(10) }
            assertNull(vm.newer.value)
        }

    @Test fun `a failed save is tried again on the next flush`() =
        runBlocking {
            val vm = viewModel()
            vm.ready()
            fake.json("PUT", "/api/v1/items/5/progress", """{"error":"boom","message":"x"}""", code = 500)
            vm.onPosition(BookPosition("OEBPS/ch1.xhtml", totalProgression = 0.3))
            withTimeout(5_000) { while (puts().isEmpty()) kotlinx.coroutines.delay(10) }
            fake.json(
                "PUT",
                "/api/v1/items/5/progress",
                """{"item_id":5,"locator":{"href":"a"},"percent":30.0,"updated_at":$now,"changed_at":$now}""",
            )
            vm.flush()
            withTimeout(5_000) { while (puts().size < 2) kotlinx.coroutines.delay(10) }
            assertEquals(2, puts().size)
        }

    @Test fun `preferences are stored through the store`() =
        runBlocking {
            val vm = viewModel()
            vm.updatePrefs { it.copy(theme = ReaderTheme.Sepia, fontPercent = 140) }
            assertEquals(ReaderTheme.Sepia, prefs.state.value.theme)
            assertEquals(140, vm.prefs.value.fontPercent)
            assertNotNull(vm.title)
        }
}
