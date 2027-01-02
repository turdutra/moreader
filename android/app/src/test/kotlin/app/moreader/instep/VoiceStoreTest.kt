package app.moreader.instep

import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.instep.InStepStore
import app.moreader.data.instep.VoiceStore
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import java.io.File

/** The list of sentences is kept beside a download of both formats, and is there without the server. */
@RunWith(RobolectricTestRunner::class)
class VoiceStoreTest {
    @get:Rule val folder = TemporaryFolder()

    private val server = FakeServer()
    private lateinit var db: MoreaderDatabase
    private val complete = mutableSetOf(1L, 2L)

    @Before fun setUp() {
        server.start()
        db = MoreaderDatabase.inMemory(RuntimeEnvironment.getApplication())
        server.json(
            "GET",
            "/api/v1/items/1",
            """{"id":1,"work_id":7,"work_title":"B","authors":[],"library_id":1,"kind":"epub",
               "files_count":1,"missing":false}""",
        )
        map(madeAt = 1)
        sentences("First words of the book.")
    }

    @After fun tearDown() {
        db.close()
        server.server.close()
    }

    private fun map(
        madeAt: Int,
        level: Int = 2,
    ) = server.json(
        "GET",
        "/api/v1/works/7/in-step",
        """{"level":$level,"ebook_item_id":1,"audio_item_id":2,"chapters":["a.xhtml"],"made_at":$madeAt,
           "anchors":[[0,0,0],[30,0,1]],"titles":[]}""",
    )

    private fun sentences(text: String) =
        server.json(
            "GET",
            "/api/v1/works/7/in-step/sentences",
            """{"ebook_item_id":1,"audio_item_id":2,"made_at":1,"chapters":[{"chapter":0,"href":"a.xhtml","length":100,
               "sentences":[{"start":1.0,"end":4.0,"offset":0,"length":24,"text":"$text"}]}]}""",
        )

    private fun dir(id: Long) = File(folder.root, "$id").apply { mkdirs() }

    private fun store() =
        VoiceStore(
            api = TestHttp(listOf(server.baseUrl)).api(server.baseUrl),
            maps = InStepStore(TestHttp(listOf(server.baseUrl)).api(server.baseUrl), db.journal(), serverId = 1),
            downloaded = { id -> dir(id).takeIf { id in complete } },
            folderOf = ::dir,
        )

    private val kept get() = File(dir(1), VoiceStore.FILE)

    private fun asked() = server.requests.count { it.url.encodedPath.endsWith("/sentences") }

    private suspend fun first() = store()
        .open(1)
        ?.chapter(0)
        ?.firstOrNull()
        ?.sentence
        ?.text

    @Test fun `the whole list is kept, asked again only when the map is another, and works without the server`() =
        runBlocking {
            assertEquals("First words of the book.", first())
            assertTrue(kept.isFile)
            assertEquals("First words of the book.", first())
            assertEquals(1, asked())
            map(madeAt = 2)
            sentences("Other words of the book.")
            assertEquals("Other words of the book.", first())
            assertEquals(2, asked())
            server.broken = Broken.BadGateway
            assertEquals("Other words of the book.", first())
        }

    @Test fun `with one format downloaded nothing is kept and the server is asked chapter by chapter`() =
        runBlocking {
            complete.remove(2)
            assertEquals("First words of the book.", first())
            assertFalse(kept.exists())
            assertEquals(
                "0",
                server.requests
                    .last()
                    .url
                    .queryParameter("chapter"),
            )
            server.broken = Broken.BadGateway
            assertNull(store().open(1))
        }

    @Test fun `the list goes with either download, and when the server has no sentences any more`() =
        runBlocking {
            first()
            store().removed(2)
            assertFalse(kept.exists())
            first()
            assertTrue(kept.isFile)
            map(madeAt = 3, level = 1)
            assertNull(store().open(1))
            assertFalse(kept.exists())
        }

    @Test fun `a book that is opened and not listened to has its sentences neither read nor asked for`() =
        runBlocking {
            first()
            complete.remove(2)
            assertEquals(2L, store().open(1)?.audioId)
            assertEquals("only as the chapter is wanted", 1, asked())
            complete.add(2)
            // The file is only looked at for which map it is of: what is damaged shows when somebody listens.
            kept.writeText("""{"mapMadeAt":1,"sentences":{"ebook_item""")
            val book = store().open(1)!!
            assertEquals(1, asked())
            assertEquals(
                "First words of the book.",
                book
                    .chapter(0)
                    ?.single()
                    ?.sentence
                    ?.text,
            )
            assertEquals("from the server then", 2, asked())
            assertFalse(kept.exists())
        }
}
