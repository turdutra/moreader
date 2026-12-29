package app.moreader.offline

import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.paging.testing.asSnapshot
import app.moreader.audio.AudiobookLoader
import app.moreader.comic.ComicSettingsStore
import app.moreader.data.db.ProgressEntity
import app.moreader.data.download.RunResult
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.net.HttpTimeouts
import app.moreader.data.net.Reachability
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.SeriesRepository
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.support.AccountFixture
import app.moreader.support.Broken
import app.moreader.support.FakeBooks
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.ui.comic.ComicLoadState
import app.moreader.ui.comic.ComicViewModel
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
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.IOException
import java.net.NoRouteToHostException
import java.net.UnknownHostException
import javax.net.ssl.SSLHandshakeException

/** One way of not reaching the server; [mend] brings it back. */
private class Outage(
    val name: String,
    val start: () -> Unit,
    val mend: () -> Unit,
)

private class Prefs : ReaderPrefsStore {
    override val prefs = MutableStateFlow(ReaderPrefs())

    override suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs) {
        prefs.value = transform(prefs.value)
    }
}

/**
 * "The offline part always works" (ADR 0015): in every way of not reaching the server what is stored shows without
 * waiting, the saved place is right and nothing writes over it, the user stays signed in, and it all comes back by
 * itself.
 */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class OfflineAlwaysTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val books = FakeBooks(fake)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var a: AccountFixture
    private lateinit var reachability: Reachability

    @Before fun setUp() {
        // Not a test dispatcher: on its clock, which nobody moves here, the app never asks again after a pause, and a server
        // that is back before the app knew it was away is announced by nothing else (Reachability.awaitRetry).
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.json("GET", "/api/v1/info", Json.SERVER_INFO)
        fake.start()
        reachability = Reachability(scope, probe = { a.api.info().let { true } }, failFastMs = 100, delaysMs = listOf(100), settleMs = 50)
        a =
            AccountFixture(
                fake,
                folder.newFolder("files"),
                reachability = reachability,
                // Far longer than the screens may take: waiting for the network would fail the time limits below.
                timeouts = HttpTimeouts(readMs = 6_000, callMs = 6_000),
            )
    }

    @After fun tearDown() {
        Dispatchers.resetMain()
        scope.cancel()
        a.close()
        fake.stop()
    }

    private fun outages(): List<Outage> =
        Broken.entries.map { mode -> Outage(mode.name, { fake.broken = mode }, { fake.broken = null }) } +
            listOf(NoRouteToHostException(), UnknownHostException(), SSLHandshakeException("bad certificate")).map { fault ->
                Outage(
                    fault.javaClass.simpleName,
                    {
                        a.http.client.connectionPool
                            .evictAll()
                        a.http.down = fault
                    },
                    { a.http.down = null },
                )
            }

    private inline fun <T> atOnce(
        name: String,
        block: () -> T,
    ): T {
        val started = System.currentTimeMillis()
        val result = block()
        val took = System.currentTimeMillis() - started
        assertTrue("$name: waited $took ms", took < 4_000)
        return result
    }

    /** Waits for the recovery that follows [Outage.mend], with nothing else asking. */
    private suspend fun recover(outage: Outage) {
        outage.mend()
        reachability.retryNow()
        withTimeout(20_000) { reachability.online.first { it } }
    }

    private fun puts() = fake.requests.count { it.method == "PUT" }

    private fun row(
        item: Long,
        locator: String,
        percent: Double,
        updatedAt: Long,
        positionS: Double? = null,
    ) = ProgressEntity(1, item, locator, percent, positionS, updatedAt, 0, null)

    @Test fun `the library shows the cached books at once and the server's when it is back`() =
        runBlocking {
            fake.json("GET", "/api/v1/works", Json.page(2, 0, Json.work(1, "Book 1"), Json.work(2, "Book 2")))
            val repo =
                LibraryRepository(a.session(), a.api, a.db, { a.unauthorized++ }, reachability = reachability, clock = { 1L })
            assertEquals(2, repo.works(null).asSnapshot().size)
            for (outage in outages()) {
                outage.start()
                val shown = atOnce(outage.name) { repo.works(null).asSnapshot() }
                assertEquals(outage.name, listOf("Book 1", "Book 2"), shown.map { it.title })
                recover(outage)
            }
            // The new list only grows: the paging test library reads past the end of one that shrinks under it.
            val more = arrayOf(Json.work(1, "Book 1"), Json.work(2, "Book 2"), Json.work(3, "Book 3"))
            fake.json("GET", "/api/v1/works", Json.page(3, 0, *more))
            withTimeout(20_000) {
                while (repo.works(null).asSnapshot().none { it.title == "Book 3" }) delay(50)
            }
            assertEquals(0, a.unauthorized)
        }

    @Test fun `a downloaded EPUB opens at the stored place at once and nothing writes over the server`() =
        runBlocking {
            books.add(1)
            val item = books.item(1)
            a.downloads.enqueue(a.downloads.plan(listOf(1)))
            assertEquals(RunResult.Complete, a.downloads.run(item))
            fake.json(
                "GET",
                "/api/v1/items/$item/progress",
                """{"item_id":$item,"locator":{"href":"ch9.xhtml","locations":{"totalProgression":0.9}},""" +
                    """"percent":90.0,"updated_at":2000,"changed_at":2000}""",
            )
            fake.json("GET", "/api/v1/auth/devices", "[]")
            fake.json("PUT", "/api/v1/items/$item/progress", """{"error":"no","message":"not expected"}""", code = 500)
            val repo =
                BookRepository(a.api, folder.newFolder("books"), { a.unauthorized++ }, downloads = a.downloads, progress = a.progress)
            for (outage in outages()) {
                a.db.personal().upsertProgress(
                    row(item, """{"href":"ch2.xhtml","locations":{"totalProgression":0.3}}""", 30.0, 1000),
                )
                outage.start()
                val vm = ReaderViewModel(repo, item, ItemKind.Epub, "Work 1", Prefs(), scope)
                val ready = atOnce(outage.name) { withTimeout(10_000) { vm.load.first { it is ReaderLoad.Ready } as ReaderLoad.Ready } }
                assertEquals(outage.name, "ch2.xhtml", ready.start!!.href)
                // What the reader reports on opening, and closing it, save nothing.
                vm.onPosition(ready.start!!)
                vm.flush()
                recover(outage)
                // The other device's place arrives now and is offered; still nothing was written.
                val offer = withTimeout(20_000) { vm.newer.first { it != null }!! }
                assertEquals(outage.name, "ch9.xhtml", offer.position.href)
                assertEquals(outage.name, 0, puts())
                assertEquals(outage.name, 0, a.unauthorized)
                assertTrue(
                    a.db
                        .outbox()
                        .all(1, 7)
                        .isEmpty(),
                )
            }
        }

    @Test fun `a downloaded audiobook loads at the stored second at once`() =
        runBlocking {
            val track = ByteArray(1500) { it.toByte() }
            fake.json(
                "GET",
                "/api/v1/works/5",
                """{"id":5,"title":"Work 5","authors":[],"items":[{"id":20,"library_id":1,"kind":"audio","files_count":1,""" +
                    """"missing":false,"added_at":1}],"locked_fields":[],"created_at":1,"updated_at":2}""",
            )
            fake.json(
                "GET",
                "/api/v1/items/20",
                """{"id":20,"work_id":5,"work_title":"Work 5","authors":[],"library_id":1,"kind":"audio","files_count":1,"missing":false}""",
            )
            fake.json(
                "GET",
                "/api/v1/items/20/files",
                """[{"id":1,"path":"A/01.mp3","size":${track.size},"missing":false,"content_type":"audio/mpeg",""" +
                    """"content_url":"/x","duration_s":120.0}]""",
            )
            fake.json("GET", "/api/v1/items/20/chapters", "[]")
            fake.on("GET", "/api/v1/files/1/content") { MockResponse.Builder().body(Buffer().write(track)).build() }
            a.downloads.enqueue(a.downloads.plan(listOf(5)))
            assertEquals(RunResult.Complete, a.downloads.run(20))
            a.db.personal().upsertProgress(row(20, "{}", 50.0, 1000, positionS = 60.0))
            for (outage in outages()) {
                outage.start()
                val asked = fake.requests.size
                val book = atOnce(outage.name) { AudiobookLoader(a.api, a.downloads, a.progress).load(20) }
                assertEquals(outage.name, 60.0, book.saved!!.positionS!!, 0.0)
                assertTrue(book.fromDevice)
                assertEquals(outage.name, asked, fake.requests.size)
                outage.mend()
            }
            assertEquals(0, a.unauthorized)
        }

    @Test fun `a downloaded comic opens at the stored page at once and saves nothing by opening`() =
        runBlocking {
            fake.json(
                "GET",
                "/api/v1/works/7",
                """{"id":7,"title":"Work 7","authors":[],"items":[{"id":30,"library_id":1,"kind":"comic","files_count":1,""" +
                    """"missing":false,"added_at":1}],"locked_fields":[],"created_at":1,"updated_at":2}""",
            )
            fake.json(
                "GET",
                "/api/v1/items/30",
                """{"id":30,"work_id":7,"work_title":"Work 7","authors":[],"library_id":1,"kind":"comic","files_count":1,"missing":false}""",
            )
            fake.json(
                "GET",
                "/api/v1/items/30/files",
                """[{"id":4,"path":"C/c.cbz","size":900,"missing":false,"content_type":"x","content_url":"/x"}]""",
            )
            fake.json(
                "GET",
                "/api/v1/items/30/pages",
                """{"count":3,"pages":[{"index":0,"name":"a"},{"index":1,"name":"b"},{"index":2,"name":"c"}]}""",
            )
            for (i in 0..2) {
                fake.on(
                    "GET",
                    "/api/v1/items/30/pages/$i",
                ) { MockResponse.Builder().body(Buffer().write(ByteArray(40))).build() }
            }
            a.downloads.enqueue(a.downloads.plan(listOf(7)))
            assertEquals(RunResult.Complete, a.downloads.run(30))
            fake.json(
                "GET",
                "/api/v1/items/30/progress",
                """{"item_id":30,"locator":{"type":"comic","page":3,"pages":3},"percent":90.0,"updated_at":2000,"changed_at":2000}""",
            )
            fake.json("GET", "/api/v1/auth/devices", "[]")
            val settings =
                ComicSettingsStore(
                    PreferenceDataStoreFactory.create(scope = scope) { folder.newFile("s.preferences_pb").also { it.delete() } },
                )
            for (outage in outages()) {
                a.db.personal().upsertProgress(row(30, """{"type":"comic","page":2,"pages":3}""", 50.0, 1000))
                outage.start()
                val vm =
                    ComicViewModel(a.api, SeriesRepository(a.api) {}, settings, scope, 30, progress = a.progress, downloads = a.downloads)
                val ready =
                    atOnce(outage.name) { withTimeout(10_000) { vm.state.first { it is ComicLoadState.Ready } as ComicLoadState.Ready } }
                assertEquals(outage.name, 2, ready.comic.startPage)
                vm.onPage(2, 3)
                recover(outage)
                val offer = withTimeout(20_000) { vm.newer.first { it != null }!! }
                assertEquals(outage.name, 3, offer.page)
                assertEquals(outage.name, 0, puts())
                assertEquals(outage.name, 0, a.unauthorized)
            }
        }

    @Test fun `the journal shows what is stored, whatever the server does`() =
        runBlocking {
            a.shelf.setStatus(1, ReadStatus.Finished)
            for (outage in outages()) {
                outage.start()
                val data = atOnce(outage.name) { a.journal.observe().first() }
                assertNotNull(outage.name, data.journal)
                assertTrue(outage.name, !a.journal.refreshBooks())
                assertEquals(outage.name, 0, a.unauthorized)
                recover(outage)
            }
        }

    @Test fun `an unreachable server is never read as no position`() =
        runBlocking {
            a.db.personal().upsertProgress(row(9, "{}", 40.0, 1000))
            for (outage in outages()) {
                outage.start()
                assertEquals(outage.name, 40.0, a.progress.get(9)!!.percent, 0.0)
                recover(outage)
            }
            fake.json("GET", "/api/v1/items/9/progress", """{"surprise":true}""")
            assertEquals(40.0, a.progress.get(9)!!.percent, 0.0)
            assertTrue(runCatching { a.api.me() }.exceptionOrNull() !is IOException)
        }
}
