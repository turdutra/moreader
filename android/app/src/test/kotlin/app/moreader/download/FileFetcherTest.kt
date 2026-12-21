package app.moreader.download

import app.moreader.data.api.ApiException
import app.moreader.data.download.FileFetcher
import app.moreader.support.expectThrows
import kotlinx.coroutines.runBlocking
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import mockwebserver3.SocketEffect
import okhttp3.OkHttpClient
import okio.Buffer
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
import java.util.concurrent.CopyOnWriteArrayList

/** Resumable downloads (ADR 0015): Range and If-Range, a server that ignores them, 416, the size check. */
class FileFetcherTest {
    @get:Rule val folder = TemporaryFolder()
    private val server = MockWebServer()
    private val requests = CopyOnWriteArrayList<RecordedRequest>()
    private val bytes = ByteArray(200_000) { (it * 7).toByte() }
    private var etag = "\"v1\""
    private var honourRange = true
    private var rangeStatus: Int? = null
    private var cutShort = false
    private val fetcher = FileFetcher(OkHttpClient())
    private val url get() = server.url("/api/v1/files/1/content")

    @Before fun setUp() {
        server.dispatcher =
            object : Dispatcher() {
                override fun dispatch(request: RecordedRequest): MockResponse {
                    requests += request
                    val range = request.headers["Range"]
                    val ifRange = request.headers["If-Range"]
                    rangeStatus?.let { return MockResponse.Builder().code(it).build() }
                    if (range != null && honourRange && (ifRange == null || ifRange == etag)) {
                        val start = range.removePrefix("bytes=").substringBefore('-').toInt()
                        return MockResponse
                            .Builder()
                            .code(206)
                            .addHeader("ETag", etag)
                            .addHeader("Content-Range", "bytes $start-${bytes.size - 1}/${bytes.size}")
                            .body(Buffer().write(bytes, start, bytes.size - start))
                            .build()
                    }
                    return MockResponse
                        .Builder()
                        .code(200)
                        .addHeader("ETag", etag)
                        .apply {
                            if (cutShort) {
                                // announces the whole file, sends part of it and drops the connection
                                body(Buffer().write(bytes, 0, 80_000))
                                setHeader("Content-Length", bytes.size.toString())
                                onResponseBody(SocketEffect.CloseSocket())
                            } else {
                                body(Buffer().write(bytes))
                            }
                        }.build()
                }
            }
        server.start()
    }

    @After fun tearDown() = server.close()

    private fun target(name: String = "book.epub") = File(folder.root, name)

    @Test fun `a file is downloaded whole, its etag kept and the part file gone`() =
        runBlocking {
            val seen = mutableListOf<Long>()
            val result = fetcher.fetch(url, target(), bytes.size.toLong()) { seen += it }
            assertArrayEquals(bytes, target().readBytes())
            assertEquals("\"v1\"", result.etag)
            assertFalse(result.alreadyThere)
            assertEquals("\"v1\"", File(target().path + ".etag").readText())
            assertFalse(File(target().path + ".part").exists())
            assertEquals(bytes.size.toLong(), seen.last())
            assertNull(requests.single().headers["Range"])
        }

    @Test fun `a part that is there is continued with Range and If-Range, not fetched again`() =
        runBlocking {
            File(target().path + ".part").writeBytes(bytes.copyOf(50_000))
            File(target().path + ".etag").writeText("\"v1\"")

            fetcher.fetch(url, target(), bytes.size.toLong())

            assertArrayEquals(bytes, target().readBytes())
            val request = requests.single()
            assertEquals("bytes=50000-", request.headers["Range"])
            assertEquals("\"v1\"", request.headers["If-Range"])
        }

    @Test fun `a file that changed on the server comes whole, not as a mix of two versions`() =
        runBlocking {
            File(target().path + ".part").writeBytes(ByteArray(50_000) { 1 })
            File(target().path + ".etag").writeText("\"old\"")

            fetcher.fetch(url, target(), bytes.size.toLong())

            assertArrayEquals(bytes, target().readBytes())
            assertEquals("\"v1\"", File(target().path + ".etag").readText())
        }

    @Test fun `a server that ignores the range sends it all and the part is replaced`() =
        runBlocking {
            honourRange = false
            File(target().path + ".part").writeBytes(bytes.copyOf(1000))
            File(target().path + ".etag").writeText("\"v1\"")
            fetcher.fetch(url, target(), bytes.size.toLong())
            assertArrayEquals(bytes, target().readBytes())
        }

    @Test fun `a 416 drops the part and tries once from zero`() =
        runBlocking {
            File(target().path + ".part").writeBytes(bytes.copyOf(1000))
            File(target().path + ".etag").writeText("\"v1\"")
            rangeStatus = 416
            val error = expectThrows<IOException> { fetcher.fetch(url, target(), bytes.size.toLong()) }
            assertTrue(error.message!!.contains("resume"))
            assertEquals("one try with the range, one from zero", 2, requests.size)
            assertFalse(File(target().path + ".part").exists())
        }

    @Test fun `a file of the wrong size is refused and not kept as finished`() =
        runBlocking {
            expectThrows<IOException> { fetcher.fetch(url, target(), bytes.size.toLong() + 10) }
            assertFalse(target().exists())
        }

    @Test fun `a download cut short leaves the part for the next try`() =
        runBlocking {
            cutShort = true
            expectThrows<IOException> { fetcher.fetch(url, target(), bytes.size.toLong()) }
            assertFalse(target().exists())
            val part = File(target().path + ".part")
            val have = part.length()
            assertTrue("some of it arrived: $have", have in 1 until bytes.size)
            cutShort = false
            requests.clear()
            fetcher.fetch(url, target(), bytes.size.toLong())
            assertArrayEquals(bytes, target().readBytes())
            assertEquals("bytes=$have-", requests.single().headers["Range"])
        }

    @Test fun `a finished file is not fetched again`() =
        runBlocking {
            fetcher.fetch(url, target(), bytes.size.toLong())
            requests.clear()
            val again = fetcher.fetch(url, target(), bytes.size.toLong())
            assertTrue(again.alreadyThere)
            assertTrue(requests.isEmpty())
        }

    @Test fun `an error status is an ApiException with the status`() =
        runBlocking {
            rangeStatus = 404
            val error = expectThrows<ApiException> { fetcher.fetch(url, target(), 10) }
            assertEquals(404, error.status)
        }

    @Test fun `a conditional request for one byte tells whether the file is still the same`() =
        runBlocking {
            assertEquals(true, fetcher.check(url, "\"v1\""))
            etag = "\"v2\""
            assertEquals(false, fetcher.check(url, "\"v1\""))
            assertNull("without a known etag nothing can be said", fetcher.check(url, ""))
        }
}
