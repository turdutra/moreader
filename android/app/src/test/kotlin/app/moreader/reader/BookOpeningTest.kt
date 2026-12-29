package app.moreader.reader

import androidx.lifecycle.viewModelScope
import app.moreader.data.api.FileDto
import app.moreader.data.model.ItemKind
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.RecentFiles
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.support.Waves
import app.moreader.ui.reader.ReaderLoad
import app.moreader.ui.reader.ReaderViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

private const val FILES = "/api/v1/items/5/files"
private const val CONTENT = "/api/v1/files/11/content"
private const val PLACE = "/api/v1/items/5/progress"

/** How many answers a book that is not on the phone waits for, with a server 200 ms away ([Waves]). */
@OptIn(ExperimentalCoroutinesApi::class)
class BookOpeningTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val waves = Waves(fake)
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val book = ByteArray(50_000) { it.toByte() }
    private val recent = RecentFiles()
    private var model: ReaderViewModel? = null

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        waves.json(FILES, """[${file(11)}]""")
        waves.on(CONTENT) { MockResponse.Builder().body(Buffer().write(book)).build() }
        waves.json(
            PLACE,
            """{"item_id":5,"locator":{"href":"ch9.xhtml","locations":{"totalProgression":0.9}},"percent":90.0,""" +
                """"updated_at":5,"changed_at":5}""",
        )
        fake.start()
    }

    @After fun tearDown() {
        runBlocking {
            model
                ?.viewModelScope
                ?.coroutineContext
                ?.job
                ?.cancelAndJoin()
            scope.coroutineContext.job.cancelAndJoin()
        }
        Dispatchers.resetMain()
        fake.stop()
    }

    private fun file(id: Long) =
        """{"id":$id,"path":"D/Dune.epub","size":${book.size},"missing":false,"content_type":"application/epub+zip","content_url":"/x"}"""

    private fun open(): ReaderLoad.Ready {
        val prefs =
            object : ReaderPrefsStore {
                override val prefs = MutableStateFlow(ReaderPrefs())

                override suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs) = Unit
            }
        val repo = BookRepository(TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl), folder.newFolder(), {}, recentFiles = recent)
        val vm = ReaderViewModel(repo, 5, ItemKind.Epub, "Dune", prefs, scope).also { model = it }
        return runBlocking { withTimeout(10_000) { vm.load.first { it is ReaderLoad.Ready } as ReaderLoad.Ready } }
    }

    private fun told(id: Long) =
        recent.put(5, listOf(FileDto(id, "D/Dune.epub", book.size.toLong(), missing = false, "application/epub+zip", "/x")))

    @Test fun `the place is asked for while the book is on its way`() {
        val ready = open()
        assertEquals("ch9.xhtml", ready.start!!.href)
        assertEquals(1, waves.of(FILES))
        assertEquals("not after the book", 1, waves.of(PLACE))
        assertEquals(2, waves.of(CONTENT))
    }

    @Test fun `what the book's page was told of the file is not asked again`() {
        told(11)
        open()
        assertNull(waves.of(FILES))
        assertEquals(1, waves.of(CONTENT))
        assertNull("good for one opening", recent.get(5))
    }

    @Test fun `a file that is another one by now is asked about after all`() {
        waves.json("/api/v1/files/10/content", """{"error":"not_found","message":"No such file."}""", 404)
        told(10)
        assertEquals(book.size.toLong(), open().book.file.length())
        assertEquals(2, waves.of(FILES))
    }

    @Test fun `what was told is forgotten after a while`() {
        var now = 0L
        val files = RecentFiles { now }
        files.put(5, emptyList())
        now = 9 * 60_000
        assertEquals(emptyList<FileDto>(), files.get(5))
        now = 11 * 60_000
        assertNull(files.get(5))
    }
}
