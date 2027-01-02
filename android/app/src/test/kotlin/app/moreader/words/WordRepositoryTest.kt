package app.moreader.words

import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.words.WordRepository
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class WordRepositoryTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private suspend fun serverHasWords() = a.db.journal().putCache(JournalCacheEntity(1, WordRepository.FEATURE_KEY, "true", 0))

    private fun stored(id: String) =
        """{"id":"$id","word":"farol","language":"pt","sentence":"Um farol.","known":false,"count":1,""" +
            """"work_id":3,"work_title":"Mar","item_id":5,"locator":{"href":"a"},"created_at":1,"updated_at":1}"""

    @Test fun `nothing is kept where the server has no list or the account does not want one`() =
        runBlocking {
            a.words.looked("farol", "pt-BR", "Um farol.", 5, null)
            serverHasWords()
            a.keepWords = false
            a.words.looked("farol", "pt-BR", "Um farol.", 5, null)
            assertEquals(0, a.db.outbox().countAll())
        }

    @Test fun `the same word waits once, and a book of the phone gives no item`() =
        runBlocking {
            serverHasWords()
            a.words.looked("“Farol,”", "pt-BR", "Um farol.", -1, null)
            a.words.looked("farol", "pt", "Outro farol.", -1, null)
            assertEquals(1, a.db.outbox().countAll())
            fake.json("POST", "/api/v1/me/words", stored("w1"), 201)
            a.drain()
            val sent = fake.requests
                .single()
                .body!!
                .utf8()
            assertTrue(sent, "\"language\":\"pt\"" in sent && "Outro farol." in sent && "item_id" !in sent)
        }

    @Test fun `a server that does not know the item gets the word without it`() =
        runBlocking {
            serverHasWords()
            a.words.looked("farol", "pt", null, 5, null)
            fake.on("POST", "/api/v1/me/words") { r ->
                if ("item_id" in r.body!!.utf8()) {
                    FakeServer.jsonResponse("""{"error":"not_found","message":"no"}""", 404)
                } else {
                    FakeServer.jsonResponse(stored("w1"), 201)
                }
            }
            assertEquals(1, a.drain().sent)
            assertEquals(2, fake.requests.size)
        }

    @Test fun `offline the list is the last answer, with what was marked since`() =
        runBlocking {
            serverHasWords()
            fake.json("GET", "/api/v1/me/words", """{"total":1,"limit":50,"offset":0,"items":[${stored("w1")}]}""")
            val online = a.words.list("", null, 0)
            a.words.setKnown(online.items.single(), true)
            fake.stop()

            val offline = a.words.list("far", true, 0)

            assertTrue(offline.offline)
            assertEquals(listOf("w1"), offline.items.map { it.id })
            assertTrue(
                a.words
                    .list("", false, 0)
                    .items
                    .isEmpty(),
            )
        }
}
