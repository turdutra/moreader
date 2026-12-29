package app.moreader.series

import app.moreader.data.library.SeriesSort
import app.moreader.data.library.SeriesSortKey
import app.moreader.data.repo.SeriesRepository
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.ui.series.SeriesListViewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The list of series is only asked for once somebody looks at it. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class SeriesListTest {
    private val fake = FakeServer()

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.json(
            "GET",
            "/api/v1/series",
            """{"total":1,"limit":50,"offset":0,"items":[{"id":4,"name":"Akira","work_count":6,"finished_count":0}]}""",
        )
        fake.start()
    }

    @After fun tearDown() {
        Dispatchers.resetMain()
        fake.stop()
    }

    @Test fun `nothing is asked before the list is shown, then once, in the order chosen meanwhile`() =
        runBlocking {
            val list = SeriesListViewModel(SeriesRepository(TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)) {}, started = false)
            list.setSort(SeriesSort(SeriesSortKey.Added))
            list.setIncludeHidden(true)
            list.reload()
            assertEquals(0, fake.requests.size)

            list.shown()
            val state = withTimeout(10_000) { list.state.first { it.items.isNotEmpty() && !it.loading } }
            assertEquals(listOf("Akira"), state.items.map { it.name })
            list.shown()
            val asked = fake.requests.single().url
            assertEquals("added", asked.queryParameter("sort"))
            assertEquals("true", asked.queryParameter("include_hidden"))
        }
}
