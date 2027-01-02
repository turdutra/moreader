package app.moreader.series

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.api.ApiJson
import app.moreader.data.api.SeriesDetailDto
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.model.MetadataSource
import app.moreader.data.model.SeriesCompleteness
import app.moreader.data.repo.SeriesCache
import app.moreader.data.repo.SeriesRepository
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.ui.series.SeriesDetailViewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

private const val PAGE = "https://anilist.co/manga/30664"

/** A comic series' description, year, credit and "Identify" (ADR 0029). */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
class SeriesMangaTest {
    private val fake = FakeServer()
    private lateinit var db: MoreaderDatabase

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
        fake.start()
    }

    @After fun tearDown() {
        Dispatchers.resetMain()
        db.close()
        fake.stop()
    }

    private fun series(
        extra: String = "",
        kind: String = "comic",
    ) = """{"id":4,"name":"Akira","work_count":1,"finished_count":0,"authors":[],"genres":[],"tags":[],""" +
        """"works":[{"id":11,"title":"Akira 1","kinds":["$kind"],"missing":false,"item_id":111}]$extra}"""

    private fun manga(url: String = PAGE) =
        ""","description":"Neo-Tokyo.","published_year":1982,""" +
            """"source":{"provider":"anilist","name":"AniList","url":"$url"}"""

    private fun repository() = SeriesRepository(TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl), SeriesCache(db.journal(), 1)) {}

    @Test fun `the new fields are shown, kept for offline, and absent from an older server`() =
        runBlocking {
            fake.json("GET", "/api/v1/series/4", series(manga()))
            val asked = repository().detail(4)
            val kept = repository().cachedDetail(4)!!
            for (detail in listOf(asked, kept)) {
                assertEquals("Neo-Tokyo.", detail.description)
                assertEquals(1982, detail.publishedYear)
                assertEquals(MetadataSource("AniList", PAGE), detail.source)
            }

            fake.json("GET", "/api/v1/series/4", series())
            val old = repository().detail(4)
            assertNull(old.description)
            assertNull(old.publishedYear)
            assertNull(old.source)
            assertNull(ApiJson.decodeFromString(SeriesDetailDto.serializer(), series()).source)
        }

    @Test fun `what is missing is read, kept for offline, and absent from an older server`() =
        runBlocking {
            val extra =
                ""","completeness":{"status":"finished","total_volumes":14,"total_chapters":null,""" +
                    """"missing":["5","7–9"],"unit":"volume","have":10}"""
            fake.json("GET", "/api/v1/series/4", series(extra))
            val expected = SeriesCompleteness(listOf("5", "7–9"), "finished", 14, null, "volume", 10)
            assertEquals(expected, repository().detail(4).completeness)
            assertEquals(expected, repository().cachedDetail(4)?.completeness)

            fake.json("GET", "/api/v1/series/4", series())
            assertNull(repository().detail(4).completeness)
        }

    @Test fun `only an https page of anilist is linked`() =
        runBlocking {
            for (url in listOf("http://anilist.co/manga/1", "https://anilist.co.evil.example/manga/1", "intent://anilist.co/x")) {
                fake.json("GET", "/api/v1/series/4", series(manga(url)))
                assertNull(url, repository().detail(4).source)
            }
        }

    @Test fun `identify goes through the first volume of a comic series, for who may`() =
        runBlocking {
            fake.json("GET", "/api/v1/series/4", series())
            val asked = mutableListOf<Long>()
            val may =
                SeriesDetailViewModel(repository(), 4) {
                    asked += it
                    true
                }
            withTimeout(10_000) { may.state.first { it.identifyWorkId == 11L } }
            assertEquals(listOf(11L), asked)

            var refused = false
            val mayNot =
                SeriesDetailViewModel(repository(), 4) {
                    refused = true
                    false
                }
            withTimeout(10_000) { mayNot.state.first { it.series != null && !it.loading && refused } }
            assertNull(mayNot.state.value.identifyWorkId)
        }

    @Test fun `a series of books has no identify`() =
        runBlocking {
            fake.json("GET", "/api/v1/series/4", series(kind = "epub"))
            val vm = SeriesDetailViewModel(repository(), 4) { error("not asked for books") }
            withTimeout(10_000) { vm.state.first { it.series != null && !it.loading } }
            assertNull(vm.state.value.identifyWorkId)
        }
}
