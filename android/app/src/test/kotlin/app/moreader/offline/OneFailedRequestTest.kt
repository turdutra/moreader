package app.moreader.offline

import androidx.lifecycle.viewModelScope
import androidx.paging.testing.asSnapshot
import app.moreader.data.net.Reachability
import app.moreader.data.repo.LibraryRepository
import app.moreader.support.AccountFixture
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.PlainTestApplication
import app.moreader.ui.library.LibraryViewModel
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
import kotlinx.coroutines.launch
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
import org.robolectric.annotation.Config
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

/** One failed request with a healthy server: nothing announces a recovery, so the app asks again by itself. */
@OptIn(ExperimentalCoroutinesApi::class)
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class OneFailedRequestTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val models = mutableListOf<LibraryViewModel>()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var a: AccountFixture
    private lateinit var reachability: Reachability

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.json("GET", "/api/v1/info", Json.SERVER_INFO)
        fake.start()
        reachability =
            Reachability(
                scope,
                probe = { a.api.info().let { true } },
                failFastMs = 50,
                settleMs = 50,
                retryPausesMs = listOf(200, 400, 5_000),
            )
        a = AccountFixture(fake, folder.newFolder("files"), reachability = reachability)
    }

    @After fun tearDown() {
        // Before Main is taken back: a view model still working would use it meanwhile.
        runBlocking {
            models.forEach {
                it.viewModelScope.coroutineContext.job
                    .cancelAndJoin()
            }
        }
        Dispatchers.resetMain()
        scope.cancel()
        a.close()
        fake.stop()
    }

    /** A gateway's answer: the request failed, `/info` still answers. */
    private fun failing() = FakeServer.jsonResponse("{}", 502)

    @Test fun `one failed progress request still leads to the question`() =
        runBlocking {
            val asked = AtomicInteger()
            fake.on("GET", "/api/v1/items/10/progress") {
                if (asked.incrementAndGet() == 1) {
                    failing()
                } else {
                    FakeServer.jsonResponse(
                        """{"item_id":10,"locator":{"page":9},"percent":90.0,"updated_at":5000,"changed_at":5000,"device_id":2}""",
                    )
                }
            }

            val moved = withTimeout(10_000) { a.progress.movedElsewhere(10, null) }

            assertEquals(90.0, moved!!.percent, 0.0)
            assertEquals(2, asked.get())
        }

    @Test fun `an endpoint that keeps failing is asked with growing pauses, not in a loop`() =
        runBlocking {
            val asked = AtomicInteger()
            fake.on("GET", "/api/v1/items/10/progress") {
                asked.incrementAndGet()
                failing()
            }

            val job = scope.launch { a.progress.movedElsewhere(10, null) }
            delay(2_000)
            job.cancel()

            // At 0, 200 and 600 ms; the next would be 5 s later.
            assertTrue("asked ${asked.get()} times", asked.get() in 2..3)
        }

    @Test fun `on a network that comes and goes the pauses do not grow with every return`() =
        runBlocking {
            val works = AtomicBoolean()
            fake.on("GET", "/api/v1/items/10/progress") {
                if (works.get()) {
                    FakeServer.jsonResponse(
                        """{"item_id":10,"locator":{"page":9},"percent":90.0,"updated_at":5000,"changed_at":5000,"device_id":2}""",
                    )
                } else {
                    failing()
                }
            }
            val asking = scope.async { a.progress.movedElsewhere(10, null) }
            repeat(4) {
                val seen = reachability.recoveries.value
                fake.broken = Broken.Closed
                runCatching { a.api.info() }
                withTimeout(5_000) { reachability.online.first { !it } }
                fake.broken = null
                reachability.retryNow()
                withTimeout(5_000) { reachability.recoveries.first { it != seen } }
                // It asks at once, and is refused once more.
                delay(100)
            }
            works.set(true)

            // The short pause; counted on, it would be the one of 5 s.
            assertEquals(90.0, withTimeout(2_500) { asking.await() }!!.percent, 0.0)
        }

    @Test fun `one failed list request clears the offline line by itself`() =
        runBlocking {
            val failNext = AtomicInteger()
            fake.on("GET", "/api/v1/works") {
                if (failNext.getAndSet(0) == 1) failing() else FakeServer.jsonResponse(Json.page(1, 0, Json.work(1, "Dune")))
            }
            val repo = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {}, reachability = reachability)
            repo.works(null).asSnapshot()
            val library = LibraryViewModel(repo).also { models += it }
            failNext.set(1)
            val collecting = scope.launch { library.works.collect {} }
            try {
                withTimeout(5_000) { repo.offline.first { it } }
                withTimeout(5_000) { repo.offline.first { !it } }
                assertNull(reachability.problem.value)
            } finally {
                collecting.cancel()
            }
        }
}
