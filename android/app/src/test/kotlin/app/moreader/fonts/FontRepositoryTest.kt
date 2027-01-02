package app.moreader.fonts

import app.moreader.data.db.JournalCacheEntity
import app.moreader.data.fonts.FontProblem
import app.moreader.data.fonts.FontRepository
import app.moreader.data.fonts.MAX_FONT_BYTES
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import okio.Buffer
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
import java.io.ByteArrayInputStream

@RunWith(RobolectricTestRunner::class)
class FontRepositoryTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture

    private val otf = "OTTO".toByteArray() + ByteArray(100)
    private val made = """{"id":1,"name":"Mine","format":"otf","size":104,"created_at":1}"""

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        runBlocking { a.db.journal().putCache(JournalCacheEntity(1, FontRepository.FEATURE_KEY, "true", 0)) }
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    @Test fun `fonts are downloaded once, are there offline and go when the account has them no more`() =
        runBlocking {
            fake.json("GET", "/api/v1/me/fonts", "[$made]")
            fake.on("GET", "/api/v1/me/fonts/1/file") {
                MockResponse
                    .Builder()
                    .code(200)
                    .body(Buffer().write(otf))
                    .build()
            }
            a.fonts.refresh()
            a.fonts.refresh()
            assertEquals(1, fake.requests.count { it.url.encodedPath.endsWith("/file") })
            val again = FontRepository(a.fontsDir, a.api, a.db.journal(), 1)
            assertEquals(listOf("Mine"), again.load().map { it.name })
            assertEquals(
                otf.size.toLong(),
                again
                    .load()
                    .single()
                    .file
                    .length(),
            )

            fake.json("GET", "/api/v1/me/fonts", "[]")
            a.fonts.refresh()
            assertTrue(
                a.fonts.fonts.value!!
                    .isEmpty(),
            )
            assertEquals(listOf("fonts.json"), a.fontsDir.list()!!.toList())
        }

    @Test fun `only a font that is small enough is sent`() =
        runBlocking {
            assertEquals(FontProblem.NotAFont, a.fonts.add("a.ttf") { ByteArrayInputStream("hello".toByteArray()) })
            val large = "OTTO".toByteArray() + ByteArray(MAX_FONT_BYTES.toInt())
            assertEquals(FontProblem.TooLarge, a.fonts.add("a.otf") { ByteArrayInputStream(large) })
            assertTrue(fake.requests.isEmpty())

            fake.json("POST", "/api/v1/me/fonts", made, 201)
            assertNull(a.fonts.add("My Font.bin") { ByteArrayInputStream(otf) })
            assertTrue(
                "filename=\"My Font.otf\"" in fake.requests
                    .single()
                    .body!!
                    .utf8(),
            )
            assertEquals(
                listOf("1"),
                a.fonts.fonts.value!!
                    .map { it.id },
            )
        }

    @Test fun `deleting takes it from the server and then from the phone`() =
        runBlocking {
            fake.json("POST", "/api/v1/me/fonts", made, 201)
            a.fonts.add("a.otf") { ByteArrayInputStream(otf) }
            fake.json("DELETE", "/api/v1/me/fonts/1", "", 204)
            assertNull(a.fonts.delete("1"))
            assertTrue(
                a.fonts.fonts.value!!
                    .isEmpty(),
            )
            assertEquals(listOf("fonts.json"), a.fontsDir.list()!!.toList())
        }

    @Test fun `an app that does not give the file away is no reason to end this one`() =
        runBlocking {
            assertEquals(FontProblem.NotAFont, a.fonts.add("a.ttf") { throw SecurityException("no") })
            assertEquals(FontProblem.NotAFont, a.fonts.add("a.ttf") { throw IllegalStateException("broken") })
            assertTrue("nothing is left", a.fontsDir.list()!!.none { it.endsWith(".part") })
        }
}
