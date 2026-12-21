package app.moreader.offline

import androidx.paging.testing.asSnapshot
import app.moreader.data.repo.LibraryRepository
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.Json
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The server's answer replaces the stored list without pulling what is on screen away. */
@RunWith(RobolectricTestRunner::class)
class LateAnswerTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    @Volatile
    private var label = "Old"

    @Volatile
    private var delayMs = 0L

    @Test fun `an answer that arrives while scrolled down keeps at least as much of the list`() =
        runBlocking {
            fake.on("GET", "/api/v1/works") { request ->
                Thread.sleep(delayMs)
                val offset = request.url.queryParameter("offset")!!.toInt()
                val limit = request.url.queryParameter("limit")!!.toInt()
                val page = (offset until minOf(300, offset + limit)).map { Json.work(it + 1L, "$label %03d".format(it)) }
                FakeServer.jsonResponse(Json.page(300, offset, *page.toTypedArray()))
            }
            fake.start()
            a = AccountFixture(fake, folder.newFolder("files"))
            val repo = LibraryRepository(a.session(), a.api, a.db, {}, clock = { 1L })
            repo.works(null, null).asSnapshot { scrollTo(299) }

            label = "New"
            delayMs = 500
            val shown =
                repo.works(null, null).asSnapshot {
                    scrollTo(130) // the stored list
                    delay(3_000) // the server's arrives
                }
            assertTrue("${shown.size}", shown.size > 130)
            assertTrue(shown[130].title, shown[130].title.startsWith("New"))
        }
}
