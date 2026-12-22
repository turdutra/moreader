package app.moreader.library

import androidx.lifecycle.viewModelScope
import androidx.paging.testing.asSnapshot
import app.moreader.data.library.LibrarySort
import app.moreader.data.library.SeriesSort
import app.moreader.data.library.SeriesSortKey
import app.moreader.data.library.SortKey
import app.moreader.data.library.SortValues
import app.moreader.data.library.foldForSort
import app.moreader.data.model.WorkSummary
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.SeriesCache
import app.moreader.data.repo.SeriesRepository
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.PlainTestApplication
import app.moreader.support.services
import app.moreader.ui.library.LibraryViewModel
import app.moreader.ui.library.mixEntries
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Sorting (ADR 0023): the phone's order is the server's, and the phone's own books are placed by it. */
@OptIn(ExperimentalCoroutinesApi::class)
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class LibrarySortTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val models = mutableListOf<LibraryViewModel>()
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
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
        a.close()
        fake.stop()
    }

    private fun book(
        id: Int,
        title: String,
        author: String,
        extra: String,
    ) = Json.work(id.toLong(), title, author).dropLast(1) + "," + extra + "}"

    private val books =
        arrayOf(
            book(
                1,
                "Ábaco",
                "Al Young",
                """"author_sort":"Young, Al","added_at":100,"published_year":1990,"my_rating_half_stars":6,"series":{"id":2,"name":"Saga"},"volume_number":2.0""",
            ),
            book(2, "banana", "Zoe émile", """"added_at":300,"last_read_at":50"""),
            book(
                3,
                "Cedar",
                "Dan Abbot",
                """"author_sort":"Abbot, Dan","added_at":200,"published_year":2001,"last_read_at":90,"series":{"id":2,"name":"Saga"},"volume_number":1.0""",
            ),
            book(4, "delta", "Bo Dunn", """"added_at":200,"my_rating_half_stars":9,"series":{"id":1,"name":"atlas"}"""),
        )

    /** What `GET /works?sort=` answers for [books], by the rules of the API (ADR 0023, "API (sorting)"). */
    private val expected =
        mapOf(
            "title" to listOf(1, 2, 3, 4),
            "-title" to listOf(4, 3, 2, 1),
            // By surname; the server says it for two, the phone derives it for the others.
            "author" to listOf(3, 4, 2, 1),
            "-author" to listOf(1, 2, 4, 3),
            "added" to listOf(2, 3, 4, 1),
            "-added" to listOf(1, 3, 4, 2),
            "published" to listOf(3, 1, 2, 4),
            "-published" to listOf(1, 3, 2, 4),
            "last_read" to listOf(3, 2, 1, 4),
            "-last_read" to listOf(2, 3, 1, 4),
            "rating" to listOf(4, 1, 2, 3),
            "series" to listOf(4, 3, 1, 2),
            "-series" to listOf(1, 3, 4, 2),
        )

    private val titles = mapOf(1 to "Ábaco", 2 to "banana", 3 to "Cedar", 4 to "delta")

    @Test fun `offline every sort gives the order the server gives`() =
        runBlocking {
            fake.json("GET", "/api/v1/works", Json.page(books.size, 0, *books))
            val repo = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {})
            repo.works(null).asSnapshot()
            fake.stop()

            for ((wire, order) in expected) {
                val listed = repo.works(null, sort = LibrarySort.parse(wire)).asSnapshot()
                assertEquals(wire, order.map { titles.getValue(it) }, listed.map { it.title })
            }
        }

    @Test fun `the server is asked for the sort, and not for the plain one`() =
        runBlocking {
            fake.json("GET", "/api/v1/works", Json.page(0, 0))
            val repo = LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {})
            repo.works(null).asSnapshot()
            assertEquals(
                null,
                fake.requests
                    .last()
                    .url
                    .queryParameter("sort"),
            )
            repo.works(null, sort = LibrarySort(SortKey.Added, reversed = true)).asSnapshot()
            assertEquals(
                "-added",
                fake.requests
                    .last()
                    .url
                    .queryParameter("sort"),
            )
        }

    @Test fun `choosing the active sort again reverses it, another starts in its own direction`() {
        val added = LibrarySort.DEFAULT.choose(SortKey.Added)
        assertEquals("added" to true, added.wire to added.descending)
        val back = added.choose(SortKey.Added)
        assertEquals("-added" to false, back.wire to back.descending)
        assertEquals("title", back.choose(SortKey.Title).wire)
        assertEquals(LibrarySort.DEFAULT, LibrarySort.parse("colour"))
    }

    @Test fun `folding ignores case, accents and punctuation`() {
        assertEquals("abaco", foldForSort("Ábaco!"))
        assertEquals("dont stop", foldForSort("Don't  stop"))
        assertEquals("c++", foldForSort("C++"))
    }

    @Test fun `a phone book takes its place by every sort, last where it has no value`() {
        val server =
            listOf(
                SortValues(1, "Alpha", "Ann", addedAt = 300, lastReadAt = 300, publishedYear = 2000, rating = 8, seriesId = 1),
                SortValues(2, "Gamma", "Cy", addedAt = 100, lastReadAt = 100, publishedYear = 1900, rating = 2, seriesId = 1),
            )
        // Added to the phone between the two, never read, no year, rating or series.
        val own = SortValues(-1, "Beta", "Bob", addedAt = 200)
        val phone = listOf(WorkSummary(-1, "Beta", null, emptyList(), null, emptyList(), false, null, null, null, sortValues = own))

        fun places(key: SortKey): List<Long> {
            val sort = LibrarySort(key)
            val sorted = server.sortedWith { x, y -> sort.comparator.compare(x, y) }
            return mixEntries(sorted, phone, sort, complete = true).map { it.phone?.id ?: sorted[it.index].id }
        }
        assertEquals(listOf(1L, -1L, 2L), places(SortKey.Title))
        assertEquals(listOf(1L, -1L, 2L), places(SortKey.Author))
        assertEquals(listOf(1L, -1L, 2L), places(SortKey.Added))
        assertEquals(listOf(1L, 2L, -1L), places(SortKey.LastRead))
        assertEquals(listOf(1L, 2L, -1L), places(SortKey.Published))
        assertEquals(listOf(1L, 2L, -1L), places(SortKey.Rating))
        assertEquals(listOf(1L, 2L, -1L), places(SortKey.Series))
    }

    @Test fun `the account's default sort is applied at start and the menu reverses it`() =
        runBlocking {
            fake.json("GET", "/api/v1/me/settings", """{"dictionaries":[],"setup_done":true,"library_sort":"-added"}""")
            val services = a.services()
            services.settings.refresh()
            val library =
                LibraryViewModel(LibraryRepository(a.session(), a.api, a.db, onUnauthorized = {}), filters = services.filters)
                    .also { models += it }

            assertEquals("-added", withTimeout(5_000) { library.sort.first { it != LibrarySort.DEFAULT } }.wire)
            assertEquals(SeriesSort(SeriesSortKey.Added, reversed = true), library.seriesSort.value)

            library.chooseSort(SortKey.Added)
            assertEquals("added", withTimeout(5_000) { library.sort.first { it.wire == "added" } }.wire)

            library.useSortAsDefault()
            assertEquals("added", withTimeout(5_000) { library.defaultSort.first { it.wire == "added" } }.wire)
        }

    @Test fun `offline the series are put in order from what is cached`() =
        runBlocking {
            fake.json(
                "GET",
                "/api/v1/series",
                """{"total":2,"limit":50,"offset":0,"items":[""" +
                    """{"id":1,"name":"atlas","work_count":1,"finished_count":0},""" +
                    """{"id":2,"name":"Saga","work_count":2,"finished_count":0}]}""",
            )
            val repo =
                SeriesRepository(
                    a.api,
                    SeriesCache(a.db.journal(), a.serverId),
                    dates = { mapOf(1L to (100L to null), 2L to (300L to 5L)) },
                    onUnauthorized = {},
                )
            repo.page(0, null)

            suspend fun names(sort: SeriesSort) = repo.cachedPage(null, sort = sort)!!.items.map { it.name }
            assertEquals(listOf("Saga", "atlas"), names(SeriesSort(SeriesSortKey.Added)))
            assertEquals(listOf("atlas", "Saga"), names(SeriesSort(SeriesSortKey.Added, reversed = true)))
            assertEquals(listOf("Saga", "atlas"), names(SeriesSort(SeriesSortKey.LastRead)))
            assertEquals(listOf("Saga", "atlas"), names(SeriesSort(SeriesSortKey.Name, reversed = true)))
        }
}
