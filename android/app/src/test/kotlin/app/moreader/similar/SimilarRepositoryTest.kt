package app.moreader.similar

import app.moreader.data.repo.SimilarBook
import app.moreader.data.repo.SimilarRepository
import app.moreader.support.AccountFixture
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class SimilarRepositoryTest {
    @get:Rule val files = TemporaryFolder()

    private val fake = FakeServer().start()
    private lateinit var account: AccountFixture
    private var time = 0L

    @Before fun setUp() {
        account = AccountFixture(fake, files.root)
    }

    @After fun tearDown() {
        account.close()
        fake.stop()
    }

    private fun repository(userId: Long = 7) =
        SimilarRepository(
            account.api,
            account.db.journal(),
            account.mappers,
            serverId = 1,
            userId = userId,
            clock = { ++time },
            pendingDelayMs = 1,
        )

    private fun load(
        workId: Long?,
        userId: Long = 7,
    ): List<List<SimilarBook>> = runBlocking { repository(userId).books(workId).toList() }

    private fun similar(
        workId: Long,
        body: String,
    ) = fake.json("GET", "/api/v1/works/$workId/similar", body)

    private fun asked() = fake.requests.size

    @Test fun `books of the library and outside it, with covers only from this server`() {
        similar(1, SimilarJson.answer(SimilarJson.work(2, "Emma"), SimilarJson.external(50, "Elsewhere")))
        val (own, other) = load(1).single()
        assertEquals(2L, own.workId)
        assertEquals(fake.baseUrl.resolve("api/v1/works/2/cover?size=thumb").toString(), own.coverUrl)
        assertEquals(50L, other.externalId)
        assertEquals(fake.baseUrl.resolve("api/v1/works/1/similar/50/cover").toString(), other.coverUrl)
        assertEquals("https://hardcover.app/books/x", other.url)
        assertEquals(1999L, other.year)
        assertEquals("About Elsewhere.", other.description)
    }

    @Test fun `only https pages of the provider's own site are linked`() {
        fun link(url: String) = SimilarRepository.externalUrl("hardcover", url)
        assertNotNull(link("https://hardcover.app/books/dune"))
        assertNull(link("http://hardcover.app/books/dune"))
        assertNull(link("https://hardcover.app.evil.example/books/dune"))
        assertNull(link("https://evilhardcover.app/x"))
        assertNull(link("intent://hardcover.app/x"))
        assertNotNull(SimilarRepository.externalUrl("anilist", "https://anilist.co/manga/1"))
        assertNull(SimilarRepository.externalUrl("anilist", "https://hardcover.app/books/dune"))
        assertNull(link("https://anilist.co/manga/1"))
        assertNull(SimilarRepository.externalUrl("other", "https://anilist.co/manga/1"))
    }

    @Test fun `a suggestion says who made it, and one kept from before is Hardcover's`() {
        val manga =
            SimilarJson
                .external(50, "Monster", url = "https://anilist.co/manga/50")
                .replace("\"external\":{", "\"external\":{\"provider\":\"anilist\",")
        similar(1, SimilarJson.answer(manga, SimilarJson.external(50, "Elsewhere")))
        val (anilist, old) = load(1).single()
        assertEquals("anilist" to "https://anilist.co/manga/50", anilist.provider to anilist.url)
        assertEquals("hardcover" to "https://hardcover.app/books/x", old.provider to old.url)
    }

    @Test fun `for you names the liked book`() {
        fake.json(
            "GET",
            "/api/v1/me/recommendations",
            """{"status":"ready","items":[${SimilarJson.work(2, "Emma", because = "Persuasion")}]}""",
        )
        assertEquals("Persuasion", load(null).single().single().because)
    }

    @Test fun `a series has its own list, kept apart from the book with the same id`() {
        similar(1, SimilarJson.answer(SimilarJson.work(2, "Emma")))
        fake.json("GET", "/api/v1/series/1/similar", SimilarJson.answer(SimilarJson.work(3, "Vagabond")))
        load(1)
        assertEquals("Vagabond", runBlocking { repository().ofSeries(1).toList() }.single().single().title)
        fake.broken = Broken.Closed
        assertEquals("Vagabond", runBlocking { repository().ofSeries(1).toList() }.single().single().title)
        assertEquals("Emma", load(1).single().single().title)
    }

    @Test fun `a pending answer is asked for once more and no further`() {
        similar(1, SimilarJson.answer(SimilarJson.work(2, "Emma"), status = "pending"))
        assertEquals(2, load(1).size)
        assertEquals(2, asked())
    }

    @Test fun `the last answer is shown first and stays when the server is not there`() {
        similar(1, SimilarJson.answer(SimilarJson.work(2, "Emma")))
        load(1)
        fake.broken = Broken.Closed
        assertEquals("Emma", load(1).single().single().title)
    }

    @Test fun `a pending answer without books does not take away the kept ones`() {
        similar(1, SimilarJson.answer(SimilarJson.work(2, "Emma")))
        load(1)
        similar(1, SimilarJson.answer(status = "pending"))
        assertEquals(listOf("Emma"), load(1).map { it.single().title })
    }

    @Test fun `404 means no row and forgets the kept one`() {
        similar(1, SimilarJson.answer(SimilarJson.work(2, "Emma")))
        load(1)
        fake.json("GET", "/api/v1/works/1/similar", """{"error":"not_found","message":"no"}""", code = 404)
        assertEquals(emptyList<SimilarBook>(), load(1).last())
        fake.broken = Broken.Closed
        assertEquals(emptyList<List<SimilarBook>>(), load(1))
    }

    @Test fun `an older server without the route gives no row`() {
        assertEquals(listOf(emptyList<SimilarBook>()), load(1))
    }

    @Test fun `the answers of one user are not another's`() {
        similar(1, SimilarJson.answer(SimilarJson.work(2, "Emma")))
        load(1)
        fake.broken = Broken.Closed
        assertEquals(emptyList<List<SimilarBook>>(), load(1, userId = 8))
    }

    @Test fun `the last 50 book pages are kept, and sign-out removes them all`() {
        val body = SimilarJson.answer(SimilarJson.work(2, "Emma"))
        for (id in 1L..51L) {
            similar(id, body)
            load(id)
        }
        val kept: suspend (Long) -> Boolean = { account.db.journal().cache(1, "similar:7:$it") != null }
        runBlocking {
            assertEquals(false, kept(1))
            assertEquals(true, kept(2))
            assertEquals(true, kept(51))
            account.db.journal().deleteAllCache(1)
            assertEquals(false, kept(51))
        }
    }
}
