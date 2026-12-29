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

    @Test fun `a series that moved to the next page meanwhile is listed once, and the end is still found`() =
        runBlocking {
            fun page(
                offset: Int,
                vararg ids: Int,
            ) = """{"total":5,"limit":50,"offset":$offset,"items":[""" +
                ids.joinToString(",") { """{"id":$it,"name":"S$it","work_count":1,"finished_count":0}""" } + "]}"
            fake.on("GET", "/api/v1/series") { request ->
                FakeServer.jsonResponse(
                    when (request.url.queryParameter("offset")) {
                        "0" -> page(0, 1, 2, 3)

                        // Something was read on another device: 3 is on this page now, and 5 came before the first.
                        else -> page(3, 3, 4)
                    },
                )
            }
            val list = SeriesListViewModel(SeriesRepository(TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)) {})
            withTimeout(10_000) { list.state.first { it.items.size == 3 && !it.loading } }
            list.loadMore()
            val state = withTimeout(10_000) { list.state.first { it.items.size > 3 && !it.loading } }
            assertEquals(listOf(1L, 2L, 3L, 4L), state.items.map { it.id })
            assertEquals(true, state.endReached)
        }

    @Test fun `a list too long to be read back is not kept, and one that is there goes`() =
        runBlocking {
            val db =
                app.moreader.data.db.MoreaderDatabase.inMemory(
                    androidx.test.core.app.ApplicationProvider
                        .getApplicationContext(),
                )
            try {
                val cache = app.moreader.data.repo
                    .SeriesCache(db.journal(), 1)
                val text = kotlinx.serialization.serializer<String>()
                cache.write("series:list:false", text, "short")
                assertEquals("short", cache.read("series:list:false", text))
                cache.write("series:list:false", text, "x".repeat(3_000_000))
                assertEquals(null, cache.read("series:list:false", text))

                db.journal().upsertCache(
                    app.moreader.data.db
                        .JournalCacheEntity(1, "series:list:true", "\"" + "x".repeat(3_000_000) + "\"", 1),
                )
                cache.read("series:list:true", text) // an answer or none, but no exception
                cache.write("series:list:true", text, "short")
                assertEquals("short", cache.read("series:list:true", text))
            } finally {
                db.close()
            }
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
