package app.moreader.repo

import android.content.Context
import androidx.paging.PagingSource
import androidx.paging.testing.asSnapshot
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.api.ApiJson
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.library.LibraryFilter
import app.moreader.data.model.ContinueOther
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.Role
import app.moreader.data.model.UserInfo
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.Mappers
import app.moreader.data.repo.WorksPagingSource
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.TestHttp
import app.moreader.support.expectThrows
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.IOException

@RunWith(RobolectricTestRunner::class)
class LibraryRepositoryTest {
    private val fake = FakeServer()
    private lateinit var db: MoreaderDatabase
    private lateinit var repo: LibraryRepository
    private var unauthorized = 0

    private fun start() {
        fake.start()
        val http = TestHttp(listOf(fake.baseUrl))
        val session = session()
        repo =
            LibraryRepository(
                session,
                http.api(fake.baseUrl),
                db,
                onUnauthorized = { unauthorized++ },
                clock = { 1_000L },
            )
    }

    private fun session() = ActiveSession(1, "Shelf", fake.baseUrl, UserInfo(7, "arthur", Role.Admin), "Pixel")

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
    }

    @After fun tearDown() {
        db.close()
        fake.stop()
    }

    private fun titles(vararg ids: Int) = ids.map { Json.work(it.toLong(), "Book $it", cover = it == 1) }.toTypedArray()

    @Test fun `works load from the server and are cached`() =
        runTest {
            fake.json("GET", "/api/v1/works", Json.page(2, 0, *titles(1, 2)))
            start()
            val works = repo.works(null).asSnapshot()
            assertEquals(listOf("Book 1", "Book 2"), works.map { it.title })
            assertEquals("Someone", works[0].authorsLine)
            // The cover is shown at thumbnail size and resolved against the server.
            assertEquals(fake.baseUrl.resolve("/api/v1/works/1/cover?size=thumb").toString(), works[0].coverUrl)
            assertNull(works[1].coverUrl)
            assertFalse(repo.offline.value)
            assertEquals(2, db.library().rawWorks(androidx.sqlite.db.SimpleSQLiteQuery("SELECT * FROM works")).size)
        }

    @Test fun `the next page is requested by offset while scrolling`() =
        runTest {
            val first = (1..50).map { Json.work(it.toLong(), "Book $it") }.toTypedArray()
            val second = (51..60).map { Json.work(it.toLong(), "Book $it") }.toTypedArray()
            fake.on("GET", "/api/v1/works") { request ->
                when (request.url.queryParameter("offset")) {
                    "0" -> FakeServer.jsonResponse(Json.page(60, 0, *first))
                    else -> FakeServer.jsonResponse(Json.page(60, 50, *second))
                }
            }
            start()
            val works = repo.works(null).asSnapshot { scrollTo(55) }
            assertEquals(60, works.size)
            assertEquals(listOf("0", "50"), fake.requests.map { it.url.queryParameter("offset") })
        }

    @Test fun `search and kind go to the server`() =
        runTest {
            fake.json("GET", "/api/v1/works", Json.page(0, 0))
            start()
            repo.works("dune herbert", LibraryFilter(formats = setOf(ItemKind.Audio))).asSnapshot()
            val url = fake.requests.first().url
            assertEquals("dune herbert", url.queryParameter("q"))
            assertEquals("""{"all":[{"any":[{"kind":"audio"}]}]}""", url.queryParameter("filter"))
        }

    @Test fun `when the server is unreachable the cache is browsed, searched and filtered`() =
        runTest {
            fake.json(
                "GET",
                "/api/v1/works",
                Json.page(
                    3,
                    0,
                    Json.work(1, "Dune", "Frank Herbert", "\"epub\""),
                    Json.work(2, "Emma", "Jane Austen", "\"epub\",\"audio\""),
                    Json.work(3, "Ulysses", "James Joyce", "\"pdf\""),
                ),
            )
            start()
            repo.works(null).asSnapshot() // fills the cache
            fake.stop()

            val all = repo.works(null).asSnapshot()
            assertEquals(listOf("Dune", "Emma", "Ulysses"), all.map { it.title })
            // "Offline" is declared when the server's answer fails, which can be after the page: a snapshot stops
            // collecting then and the request with it, so keep collecting as a screen does.
            withContext(Dispatchers.Default) {
                withTimeout(10_000) {
                    val screen = launch { repo.works(null).collect {} }
                    repo.offline.first { it }
                    screen.cancel()
                }
            }
            assertEquals(listOf("Emma"), repo.works("austen").asSnapshot().map { it.title })
            assertEquals(listOf("Dune"), repo.works("HERBERT frank").asSnapshot().map { it.title })
            assertEquals(listOf("Emma"), repo.works(null, LibraryFilter(formats = setOf(ItemKind.Audio))).asSnapshot().map { it.title })
        }

    @Test fun `offline with an empty cache is an error, not an empty library`() =
        runTest {
            start()
            fake.stop()
            val source =
                WorksPagingSource(
                    api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl),
                    dao = db.library(),
                    mappers = Mappers(1, TestHttp().api(fake.baseUrl), ApiJson),
                    serverId = 1,
                    query = null,
                    filter = LibraryFilter.NONE,
                    cached = { emptyList() },
                    onOffline = {},
                    onUnauthorized = {},
                    clock = { 0L },
                )
            val result = source.load(PagingSource.LoadParams.Refresh(null, 50, false))
            assertTrue(result is PagingSource.LoadResult.Error)
            assertTrue((result as PagingSource.LoadResult.Error).throwable is IOException)
        }

    @Test fun `a 401 tells the session manager and surfaces as an error`() =
        runTest {
            fake.json("GET", "/api/v1/works", """{"error":"unauthorized","message":"no"}""", 401)
            start()
            val source =
                WorksPagingSource(
                    TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl),
                    db.library(),
                    Mappers(1, TestHttp().api(fake.baseUrl), ApiJson),
                    1,
                    null,
                    LibraryFilter.NONE,
                    { emptyList() },
                    {},
                    { unauthorized++ },
                    { 0L },
                )
            assertTrue(source.load(PagingSource.LoadParams.Refresh(null, 50, false)) is PagingSource.LoadResult.Error)
            assertEquals(1, unauthorized)
        }

    @Test fun `work detail is fetched, cached with its items and shown as plain text`() =
        runTest {
            fake.json("GET", "/api/v1/works/5", detailJson(items = listOf(item(10, "epub"), item(11, "audio", dur = 7380.0))))
            start()
            assertNull("nothing cached yet", repo.observeWork(5).first())
            repo.refreshWork(5)
            val detail = repo.observeWork(5).first()!!
            assertEquals("Dune", detail.summary.title)
            assertEquals("Spice & sand.\n\nMore.", detail.description)
            assertEquals(1965, detail.publishedYear)
            assertEquals(listOf(ItemKind.Epub, ItemKind.Audio), detail.items.map { it.kind })
            assertEquals(7380.0, detail.items[1].durationSeconds!!, 0.0)
            assertEquals(listOf("Frank Herbert"), detail.summary.credited(ContributorRole.Author).map { it.name })
            assertEquals(listOf("Scott Brick"), detail.summary.credited(ContributorRole.Narrator).map { it.name })
            assertEquals("Dune", detail.summary.series!!.name)
            assertEquals(1.0, detail.summary.series.index!!, 0.0)
            assertTrue(detail.coverFullUrl!!.endsWith("/api/v1/works/5/cover?size=full"))
            assertEquals(9, detail.summary.ratingHalfStars)
            assertTrue(detail.hasDetail)
        }

    @Test fun `refreshing the detail drops items that are gone`() =
        runTest {
            var items = listOf(item(10, "epub"), item(11, "audio"))
            fake.on("GET", "/api/v1/works/5") { FakeServer.jsonResponse(detailJson(items = items)) }
            start()
            repo.refreshWork(5)
            items = listOf(item(11, "audio"))
            repo.refreshWork(5)
            assertEquals(
                listOf(11L),
                repo
                    .observeWork(5)
                    .first()!!
                    .items
                    .map { it.id },
            )
        }

    @Test fun `a failed refresh keeps what was cached and reports the error`() =
        runTest {
            fake.json("GET", "/api/v1/works/5", detailJson())
            start()
            repo.refreshWork(5)
            fake.stop()
            expectThrows<IOException> { repo.refreshWork(5) }
            assertEquals(
                "Dune",
                repo
                    .observeWork(5)
                    .first()!!
                    .summary.title,
            )
        }

    @Test fun `a work seen only in the list has no detail yet`() =
        runTest {
            fake.json("GET", "/api/v1/works", Json.page(1, 0, Json.work(1, "Emma")))
            start()
            repo.works(null).asSnapshot()
            val cached = repo.observeWork(1).first()!!
            assertFalse(cached.hasDetail)
            assertNull(cached.description)
        }

    @Test fun `continue entries are cached in the order the server gave`() =
        runTest {
            fake.json(
                "GET",
                "/api/v1/continue",
                """[{"item_id":2,"work_id":2,"kind":"audio","title":"B","authors":[],"percent":10.0,"updated_at":9,""" +
                    """"other":{"item_id":3,"kind":"epub","percent":12.0,"updated_at":8}},""" +
                    """{"item_id":1,"work_id":1,"kind":"epub","title":"A","authors":[],"percent":50.0,"updated_at":8,"cover_url":"/api/v1/works/1/cover","next":true}]""",
            )
            start()
            repo.refreshContinue()
            val entries = repo.continueReading().first()
            assertEquals(listOf("B", "A"), entries.map { it.title })
            assertNotNull(entries[1].coverUrl)
            assertEquals(ContinueOther(3, ItemKind.Epub), entries[0].other)
            assertEquals(0L, entries[0].since)
            // The next volume begins anew, whatever was read of it until the one before it was finished.
            assertTrue(entries[1].next)
            assertNull(entries[1].other)
            assertEquals(8L, entries[1].since)
            // A shorter answer replaces the row, it does not merge with it.
            fake.json("GET", "/api/v1/continue", "[]")
            repo.refreshContinue()
            assertTrue(repo.continueReading().first().isEmpty())
        }

    @Test fun `wiping a server removes everything cached for it`() =
        runTest {
            fake.json("GET", "/api/v1/works", Json.page(1, 0, Json.work(1, "Emma")))
            fake.json("GET", "/api/v1/works/5", detailJson())
            fake.json("GET", "/api/v1/continue", "[]")
            start()
            repo.works(null).asSnapshot()
            repo.refreshWork(5)
            db.library().wipeServer(1)
            assertTrue(db.library().rawWorks(androidx.sqlite.db.SimpleSQLiteQuery("SELECT * FROM works")).isEmpty())
            assertNull(repo.observeWork(5).first())
        }

    private fun item(
        id: Int,
        kind: String,
        dur: Double? = null,
    ) = """{"id":$id,"library_id":1,"kind":"$kind","files_count":1,"missing":false,"added_at":5""" +
        (dur?.let { ""","duration_s":$it""" } ?: "") + "}"

    private fun detailJson(items: List<String> = listOf(item(10, "epub"))) =
        """{"id":5,"title":"Dune","subtitle":"Book one","authors":[{"id":1,"name":"Frank Herbert","role":"author"},""" +
            """{"id":2,"name":"Scott Brick","role":"narrator"}],"items":[${items.joinToString(",")}],"locked_fields":[],""" +
            """"created_at":1,"updated_at":2,"description":"<p>Spice &amp; sand.</p><p>More.</p>","published_year":1965,""" +
            """"cover_url":"/api/v1/works/5/cover","series":{"id":3,"name":"Dune","index":1.0},"my_rating_half_stars":9}"""
}
