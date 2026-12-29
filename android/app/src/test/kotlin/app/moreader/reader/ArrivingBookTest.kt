package app.moreader.reader

import app.moreader.data.api.ApiException
import app.moreader.data.net.AuthState
import app.moreader.data.net.forTransfers
import app.moreader.data.repo.ArrivingBook
import app.moreader.data.repo.BookChangedException
import app.moreader.data.repo.NotArrivingException
import app.moreader.data.repo.Spans
import app.moreader.feature.reader.Span
import app.moreader.support.FakeServer
import app.moreader.support.Ranges
import app.moreader.support.TestHttp
import app.moreader.support.expectThrows
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.joinAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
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
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.random.Random

/** A book that is fetched in parts while it is read (ADR 0035): the parts are right, of one file, and nothing is lost on the way. */
class ArrivingBookTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val bytes = Random(3).nextBytes(3_000_000)
    private val ranges = Ranges(fake, "/api/v1/files/11/content", bytes)
    private lateinit var http: TestHttp
    private var parts = 0
    private lateinit var part: File
    private val target by lazy { File(folder.root, "5-11.epub") }
    private var tag: String? = null

    @Before fun setUp() {
        fake.start()
        http = TestHttp(listOf(fake.baseUrl))
        http.auth.credentials = AuthState.Credentials(fake.baseUrl, "tok-123")
    }

    @After fun tearDown() {
        scope.cancel()
        fake.stop()
    }

    private fun book(
        size: Long = bytes.size.toLong(),
        toDisk: (RandomAccessFile) -> Unit = { it.channel.force(true) },
        finish: suspend (File, String) -> File = { done, etag ->
            tag = etag
            assertTrue(done.renameTo(target))
            target
        },
    ): ArrivingBook {
        part = File(folder.root, "5-11.epub.${parts++}.arriving.part")
        return ArrivingBook(
            http.client.forTransfers(),
            fake.baseUrl.resolve(ranges.path)!!,
            part,
            size,
            scope,
            finish,
            pausesMs = listOf(50, 100),
            chunkBytes = 400_000,
            toDisk = toDisk,
        )
    }

    private suspend fun ArrivingBook.read(span: Span): ByteArray {
        await(span)
        return withFile { file ->
            RandomAccessFile(file, "r").use {
                it.seek(span.from)
                ByteArray(span.length.toInt()).also(it::readFully)
            }
        }
    }

    private fun part(span: Span) = bytes.copyOfRange(span.from.toInt(), span.until.toInt())

    private fun test(block: suspend CoroutineScope.() -> Unit) = runBlocking { withTimeout(30_000) { block() } }

    @Test fun `parts that are waited for come first, and nothing else before a page is shown`() =
        test {
            val book = book()
            val middle = Span(1_500_000, 1_600_000)
            assertArrayEquals(part(middle), book.read(middle))
            assertEquals(listOf("bytes=1500000-1599999"), ranges.asked.toList())
            delay(300)
            assertEquals("the rest waits for the page", 1, ranges.asked.size)
            assertFalse(target.exists())

            book.shown()
            book.awaitAll()
            assertArrayEquals(bytes, target.readBytes())
            assertFalse(part.exists())
            assertEquals(ranges.etag, tag)
            assertEquals("no byte twice", bytes.size.toLong(), ranges.sent.get())
            // Two parts are asked for side by side: which of them the server hears of first is not told.
            val next = ranges.asked.slice(1..2)
            assertTrue(
                "what follows the page is next, not $next",
                next.all { it.removePrefix("bytes=").substringBefore('-').toLong() >= middle.until },
            )
            assertArrayEquals("still read after it has moved", part(middle), book.read(middle))
        }

    @Test fun `the rest of a small book does not overtake what the page waits for either`() =
        test {
            ranges.bytes = bytes.copyOf(700_000)
            val book = book(size = 700_000)
            book.read(Span(0, 40_000))
            delay(300)
            assertEquals("the line is free for what is asked for next", listOf("bytes=0-39999"), ranges.asked.toList())
        }

    @Test fun `many readers at once get what they asked for`() =
        test {
            val book = book()
            val random = Random(5)
            val spans = List(60) { random.nextLong(bytes.size - 90_000L).let { from -> Span(from, from + 1 + random.nextLong(90_000)) } }
            book.request(spans.take(20))
            spans.map { span -> scope.launch { assertArrayEquals("$span", part(span), book.read(span)) } }.joinAll()
            book.shown()
            book.awaitAll()
            assertArrayEquals(bytes, target.readBytes())
            assertEquals(0, book.waiting.value)
        }

    @Test fun `a cut in the middle goes on where it was`() =
        test {
            val book = book()
            book.await(Span(0, 1_000))
            book.shown()
            ranges.cutAfter(70_000, times = 4)
            val span = Span(1_000_000, 1_300_000)
            assertArrayEquals(part(span), book.read(span))
            book.awaitAll()
            assertArrayEquals(bytes, target.readBytes())
        }

    @Test fun `a server that is away before the first page is said, and after it is waited for`() =
        test {
            http.down = IOException("no route")
            val first = book()
            val error = expectThrows<NotArrivingException> { first.await(Span(0, 10)) }
            assertEquals("no route", first.failure.value!!.message)
            assertTrue(error.cause === first.failure.value)
            first.close()

            http.down = null
            val book = book()
            book.await(Span(0, 1_000))
            book.shown()
            http.down = IOException("a tunnel")
            val page = async(Dispatchers.Default) { book.read(Span(2_000_000, 2_100_000)) }
            book.trouble.first { it }
            delay(300)
            assertFalse(page.isCompleted)
            http.down = null
            assertArrayEquals(part(Span(2_000_000, 2_100_000)), page.await())
            assertFalse(book.trouble.value)
            book.awaitAll()
            assertArrayEquals(bytes, target.readBytes())
        }

    @Test fun `parts of two versions of a file are never mixed`() =
        test {
            val book = book()
            book.await(Span(0, 1_000))
            book.shown()
            ranges.etag = "\"another\""
            expectThrows<NotArrivingException> { book.awaitAll() }
            assertTrue(book.failure.value is BookChangedException)
            assertFalse("no book of it", target.exists())
        }

    @Test fun `a file of another size, a server without parts and one without an ETag are found out at once`() =
        test {
            val longer = book(size = bytes.size + 1L)
            expectThrows<NotArrivingException> { longer.await(Span(0, 1_000)) }
            assertTrue(longer.failure.value is BookChangedException)

            ranges.known = false
            val plain = book()
            expectThrows<NotArrivingException> { plain.await(Span(0, 1_000)) }
            assertTrue(plain.failure.value is BookChangedException)

            ranges.known = true
            ranges.etag = null
            val nameless = book()
            expectThrows<NotArrivingException> { nameless.await(Span(0, 1_000)) }
            assertTrue(nameless.failure.value is BookChangedException)
        }

    @Test fun `the server's no ends it, also in the middle, and a passing error does not`() =
        test {
            val book = book()
            book.await(Span(0, 1_000))
            book.shown()
            ranges.answers += FakeServer.jsonResponse("""{"error":"busy","message":"later"}""", 503, "Retry-After" to "1")
            assertArrayEquals(part(Span(500_000, 500_100)), book.read(Span(500_000, 500_100)))
            book.awaitAll()
            assertTrue(target.delete())

            val gone = book()
            gone.await(Span(0, 1_000))
            repeat(20) { ranges.answers += FakeServer.jsonResponse("""{"error":"not_found","message":"No such file."}""", 404) }
            gone.shown()
            expectThrows<NotArrivingException> { gone.awaitAll() }
            assertEquals(404, (gone.failure.value as ApiException).status)
            assertFalse(target.exists())
        }

    @Test fun `closing it ends the requests, lets go of who waits, and leaves nothing behind`() =
        test {
            val gate = CountDownLatch(1)
            ranges.before = { gate.await(20, TimeUnit.SECONDS) }
            val book = book()
            val page = async(Dispatchers.Default) { runCatching { book.await(Span(0, 1_000)) } }
            while (ranges.asked.isEmpty()) delay(10)
            book.close()
            assertTrue(page.await().exceptionOrNull() is NotArrivingException)
            while (part.exists()) delay(10)
            gate.countDown()
            expectThrows<IOException> { book.await(Span(5, 10)) }
            assertFalse(target.exists())
        }

    @Test fun `a book that cannot be kept is no book`() =
        test {
            val book = book(finish = { _, _ -> throw IOException("no space") })
            book.await(Span(0, 1_000))
            book.shown()
            expectThrows<IOException> { book.awaitAll() }
            assertEquals("no space", book.failure.value!!.message)
        }

    @Test fun `a request that fails for bytes another one has brought meanwhile ends nothing`() =
        test {
            val late = CountDownLatch(1)
            ranges.before = { if (ranges.asked.size == 1) late.await(20, TimeUnit.SECONDS) }
            val book = book()
            book.request(listOf(Span(100_000, 110_000)))
            while (ranges.asked.isEmpty()) delay(10)
            // The small gap that is on its way is fetched along with what is around it.
            book.await(Span(0, 200_000))
            ranges.answers += FakeServer.jsonResponse("""{"error":"busy","message":"later"}""", 503)
            late.countDown()
            delay(500)
            assertTrue("it was answered", ranges.answers.isEmpty())
            assertNull("before the first page, where a failure ends the opening", book.failure.value)
            book.shown()
            book.awaitAll()
            assertArrayEquals(bytes, target.readBytes())
        }

    @Test fun `a book is on the disk before it is one, and a disk that does not take it says so`() =
        test {
            var kept = false
            val order = mutableListOf<String>()
            val book =
                book(toDisk = { file ->
                    assertEquals(bytes.size.toLong(), file.length())
                    order += "disk"
                }) { done, _ ->
                    order += "book"
                    done.also { kept = true }
                }
            book.shown()
            book.awaitAll()
            assertEquals(listOf("disk", "book"), order)
            assertTrue(kept)

            val full = book(toDisk = { throw IOException("no space") }) { _, _ -> throw AssertionError("not a book") }
            full.shown()
            expectThrows<NotArrivingException> { full.awaitAll() }
            assertEquals(
                "no space",
                full.failure.value!!
                    .cause!!
                    .message,
            )
        }

    @Test fun `a file that is shorter by now is another file`() =
        test {
            val book = book()
            book.await(Span(0, 1_000))
            book.shown()
            repeat(20) { ranges.answers += FakeServer.jsonResponse("""{"error":"range_not_satisfiable","message":"No."}""", 416) }
            expectThrows<NotArrivingException> { book.awaitAll() }
            assertTrue("${book.failure.value}", book.failure.value is BookChangedException)
        }

    @Test fun `spans are joined where they touch, and the gaps between them are what is missing`() {
        val random = Random(7)
        repeat(300) {
            val spans = Spans()
            val here = BooleanArray(60)
            val besides = mutableListOf<Span>()
            repeat(random.nextInt(8)) {
                val from = random.nextInt(60)
                val until = from + random.nextInt(61 - from)
                if (random.nextInt(4) >
                    0
                ) {
                    spans.add(Span(from.toLong(), until.toLong()))
                } else {
                    besides += Span(from.toLong(), until.toLong())
                }
                for (i in from until until) here[i] = true
            }
            val from = random.nextInt(60)
            val until = from + random.nextInt(61 - from)
            val gaps = spans.gaps(Span(from.toLong(), until.toLong()), besides)
            assertEquals((from until until).filterNot { here[it] }.map { it.toLong() }, gaps.flatMap { it.from until it.until })
            if (besides.isEmpty()) assertEquals(gaps.isEmpty(), spans.covers(Span(from.toLong(), until.toLong())))
        }
    }
}
