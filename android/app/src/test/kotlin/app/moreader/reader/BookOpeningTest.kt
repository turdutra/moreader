package app.moreader.reader

import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.FileDto
import app.moreader.data.model.ItemKind
import app.moreader.data.repo.BookCache
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.RecentFiles
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.support.FakeServer
import app.moreader.support.Ranges
import app.moreader.support.TestHttp
import app.moreader.support.Waves
import app.moreader.ui.reader.ReaderLoad
import app.moreader.ui.reader.ReaderViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayOutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.random.Random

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

    /** An EPUB as far as its zip goes; the picture is larger than what is fetched of a book in any case. */
    private val book =
        ByteArrayOutputStream()
            .also { bytes ->
                ZipOutputStream(bytes).use { zip ->
                    for ((name, size) in listOf("mimetype" to 20, "a.jpg" to 1_400_000, "ch9.xhtml" to 9_000, "b.jpg" to 90_000)) {
                        zip.putNextEntry(ZipEntry(name))
                        zip.write(Random(size).nextBytes(size))
                    }
                }
            }.toByteArray()
    private val ranges = Ranges(fake, CONTENT, book)
    private val recent = RecentFiles()
    private var model: ReaderViewModel? = null
    private val booksDir by lazy { folder.newFolder() }

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        waves.json(FILES, """[${file(11)}]""")
        waves.on(CONTENT, ranges::answer)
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

    private fun open(visit: (suspend () -> BookPosition?)? = null): ReaderLoad.Ready {
        val prefs =
            object : ReaderPrefsStore {
                override val prefs = MutableStateFlow(ReaderPrefs())

                override suspend fun update(transform: (ReaderPrefs) -> ReaderPrefs) = Unit
            }
        val vm = ReaderViewModel(repository(), 5, ItemKind.Epub, "Dune", prefs, scope, visit = visit).also { model = it }
        return runBlocking { withTimeout(10_000) { vm.load.first { it is ReaderLoad.Ready } as ReaderLoad.Ready } }
    }

    private fun repository() = BookRepository(TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl), booksDir, {}, recentFiles = recent)

    private fun told(id: Long) =
        recent.put(5, listOf(FileDto(id, "D/Dune.epub", book.size.toLong(), missing = false, "application/epub+zip", "/x")))

    @Test fun `the place is asked for while the book is on its way`() {
        val ready = open()
        assertEquals("ch9.xhtml", ready.start!!.href)
        assertEquals(1, waves.of(FILES))
        assertEquals("not after the book", 1, waves.of(PLACE))
        assertEquals(2, waves.of(CONTENT))
    }

    @Test fun `an EPUB is ready when its directory is here, with the chapter it opens at on its way`() {
        told(11)
        val parts = open().book.arriving!!
        // All are asked for at once, and only the end is waited for: the server may hear of the beginning after it.
        runBlocking { withTimeout(10_000) { while (ranges.asked.size < 3) delay(10) } }
        assertEquals("the beginning, the end and the chapter, and no picture", 3, ranges.asked.size)
        assertTrue("sent ${ranges.sent.get()}", ranges.sent.get() < 60_000)
        assertEquals("not in the cache yet", emptyList<Long>(), BookCache.items(booksDir).toList())

        parts.shown()
        runBlocking { withTimeout(10_000) { parts.awaitAll() } }
        assertEquals(setOf(5L), BookCache.items(booksDir))
        assertArrayEquals(book, booksDir.listFiles()!!.single { it.name.endsWith(".epub") }.readBytes())
    }

    @Test fun `a server that knows no parts sends the whole book, as before`() {
        ranges.known = false
        val ready = open()
        assertNull(ready.book.arriving)
        assertArrayEquals(book, ready.book.file.readBytes())
    }

    @Test fun `leaving the reader throws away what has not come whole`() {
        open()
        runBlocking {
            model!!
                .viewModelScope.coroutineContext.job
                .cancelAndJoin()
            ViewModelStore().apply { put("reader", model!!) }.clear()
            withTimeout(10_000) { while (booksDir.list()!!.isNotEmpty()) delay(10) }
        }
    }

    @Test fun `a file that changes while it is read is fetched again as a whole, and opens where it was`() {
        val parts = open().book.arriving!!
        parts.shown()
        val changed = Random(9).nextBytes(book.size)
        ranges.bytes = changed
        ranges.etag = "\"changed\""
        val vm = model!!
        vm.onPosition(BookPosition("ch9.xhtml", totalProgression = 0.93))
        val again =
            runBlocking { withTimeout(20_000) { vm.load.first { it is ReaderLoad.Ready && it.book.arriving == null } as ReaderLoad.Ready } }
        assertArrayEquals(changed, again.book.file.readBytes())
        assertEquals(0.93, vm.resumeAt(again.start)!!.totalProgression!!, 0.0)
    }

    @Test fun `a visit to a clipping that is over does not begin again when the book is fetched anew`() {
        val parts = open(visit = { BookPosition("a.xhtml", totalProgression = 0.1) }).book.arriving!!
        val vm = model!!
        assertEquals("ch9.xhtml", vm.returnTo.value!!.href)
        vm.userTurned()
        vm.onPosition(BookPosition("a.xhtml", totalProgression = 0.2))
        assertNull("reading on from the clipping ends it", vm.returnTo.value)
        ranges.etag = "\"changed\""
        parts.shown()
        val again =
            runBlocking { withTimeout(20_000) { vm.load.first { it is ReaderLoad.Ready && it.book.arriving == null } as ReaderLoad.Ready } }
        assertEquals(0.2, vm.resumeAt(again.start)!!.totalProgression!!, 0.0)
        assertNull("no way back to a place that was left", vm.returnTo.value)
    }

    @Test fun `books that are opened at the same moment leave each other's files alone`() {
        val items = 5L..34L
        for (id in items) {
            fake.json("GET", "/api/v1/items/$id/files", """[${file(11)}]""")
        }
        val repo = repository()
        repeat(4) {
            runBlocking {
                val books = items.map { id -> scope.async { repo.arrive(id, ItemKind.Epub, scope)!!.arriving!! } }.awaitAll()
                val here = booksDir.list()!!.toSet()
                assertEquals("each has its file", books.map { it.fileName }.toSet(), here)
                items.forEachIndexed { n, id -> repo.leave(id, books[n]) }
                withTimeout(10_000) { while (booksDir.list()!!.isNotEmpty()) delay(10) }
            }
        }
    }

    @Test fun `a reader that is left while the file is being made leaves nothing behind`() {
        told(11)
        val repo = repository()
        repeat(40) { round ->
            told(11)
            runBlocking {
                val reader = CoroutineScope(SupervisorJob() + Dispatchers.Default)
                val opening = reader.launch { repo.arrive(5, ItemKind.Epub, reader) }
                if (round % 2 == 0) while (booksDir.list()!!.isEmpty() && opening.isActive) Thread.onSpinWait()
                reader.coroutineContext.job.cancelAndJoin()
                opening.join()
            }
        }
        runBlocking { withTimeout(10_000) { while (booksDir.list()!!.isNotEmpty()) delay(10) } }
    }

    @Test fun `a book that is taken away while it is read closes, and nothing of it stays`() {
        val parts = open().book.arriving!!
        repeat(40) { ranges.answers += FakeServer.jsonResponse("""{"error":"not_found","message":"No such file."}""", 404) }
        parts.shown()
        val vm = model!!
        val failed = runBlocking { withTimeout(10_000) { vm.load.first { it is ReaderLoad.Failed } as ReaderLoad.Failed } }
        assertEquals(404, (failed.error as LoadError.Server).status)
        runBlocking { withTimeout(10_000) { while (booksDir.list()!!.isNotEmpty()) delay(10) } }
    }

    @Test fun `what a process that ended left behind goes`() {
        val orphan = java.io.File(booksDir, "9-1-5.epub.123.arriving.part").apply { writeText("holes") }
        open()
        assertFalse(orphan.exists())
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
        assertEquals(
            book.size.toLong(),
            open().book.arriving?.size ?: model!!.let { (it.load.value as ReaderLoad.Ready).book.file.length() },
        )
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
