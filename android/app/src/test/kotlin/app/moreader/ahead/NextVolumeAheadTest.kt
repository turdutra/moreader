package app.moreader.ahead

import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import app.moreader.comic.ComicSettingsStore
import app.moreader.feature.comic.ComicWindow
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.support.stop
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class NextVolumeAheadTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val fetched = mutableListOf<String>()
    private var allowed = true
    private var onPhone = false

    @After fun tearDown() {
        scope.cancel()
        fake.stop()
    }

    private fun ahead(): NextVolumeAhead {
        fake.json(
            "GET",
            "/api/v1/works/40",
            """{"id":40,"title":"Akira v4","authors":[],"items":[],"locked_fields":[],"created_at":1,"updated_at":1,"genres":[],"tags":[]}""",
        )
        val pages = (0 until 9).joinToString(",") { """{"index":$it,"name":"$it.jpg","width":800,"height":1200}""" }
        fake.json("GET", "/api/v1/items/400/pages", """{"count":9,"pages":[$pages]}""")
        fake.start()
        val store =
            ComicSettingsStore(
                PreferenceDataStoreFactory.create(scope = scope) { folder.newFile("s.preferences_pb").also { it.delete() } },
            )
        val api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
        return NextVolumeAhead(api, store, { allowed }, { onPhone }) { fetched += it.toString() }
    }

    private val window = ComicWindow(400f, 800f, 2.5f)

    @Test fun `the next volume's list and first pages are got once`() =
        runBlocking {
            val ahead = ahead()
            ahead.prepare(40, 400, window)
            ahead.prepare(40, 400, window)
            assertEquals(1, fake.requests.count { it.url.encodedPath.endsWith("/pages") })
            assertEquals(3, fetched.size)
            assertTrue(fetched.first(), fetched.first().contains("/items/400/pages/0?width="))
            assertEquals(9, ahead.take(400)!!.pages.size)
            assertNull("only once: a later opening asks the server", ahead.take(400))
        }

    @Test fun `nothing is asked when data is being saved, the server is away, or the volume is on the phone`() =
        runBlocking {
            val ahead = ahead()
            allowed = false
            ahead.prepare(40, 400, window)
            allowed = true
            onPhone = true
            ahead.prepare(40, 400, window)
            assertEquals(0, fake.requests.size)
            assertNull(ahead.take(400))
            // Not used up by the attempts that did nothing.
            onPhone = false
            ahead.prepare(40, 400, window)
            assertEquals(3, fetched.size)
        }
}
