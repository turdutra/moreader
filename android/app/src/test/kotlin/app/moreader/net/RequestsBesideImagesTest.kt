package app.moreader.net

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.net.HttpClientFactory
import app.moreader.data.net.LineUse
import app.moreader.data.net.forImages
import app.moreader.data.net.forTransfers
import app.moreader.imagesFrom
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import coil3.ImageLoader
import coil3.disk.DiskCache
import coil3.request.ImageRequest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import okhttp3.Call
import okhttp3.Callback
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okio.Path.Companion.toOkioPath
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.IOException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

/** What a screen waits for and the pictures that decorate it go over one line; they must not wait for each other. */
@RunWith(RobolectricTestRunner::class)
class RequestsBesideImagesTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val slow = CountDownLatch(1)
    private lateinit var http: TestHttp

    @Before fun setUp() {
        fake.json("GET", "/api/v1/info", """{"name":"Shelf","version":"1","setup_required":false}""")
        fake.start()
        http = TestHttp(listOf(fake.baseUrl))
    }

    @After fun tearDown() {
        slow.countDown()
        fake.stop()
    }

    private fun OkHttpClient.ask(
        path: String,
        done: CountDownLatch? = null,
    ) = newCall(Request.Builder().url(fake.baseUrl.resolve(path)!!).build()).enqueue(
        object : Callback {
            override fun onFailure(
                call: Call,
                e: IOException,
            ) = Unit

            override fun onResponse(
                call: Call,
                response: Response,
            ) {
                response.close()
                done?.countDown()
            }
        },
    )

    @Test fun `a screen full of covers the server is slow with does not hold a request back`() {
        val covers = AtomicInteger()
        for (work in 1..40) {
            fake.on("GET", "/api/v1/works/$work/cover") {
                covers.incrementAndGet()
                slow.await(20, TimeUnit.SECONDS)
                MockResponse()
            }
        }
        val images = http.client.forImages()
        for (work in 1..40) images.ask("/api/v1/works/$work/cover")
        val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(10)
        while (covers.get() < 6 && System.nanoTime() < end) Thread.sleep(10)

        val answers = CountDownLatch(12)
        repeat(12) { http.client.ask("/api/v1/info", answers) }
        assertEquals("answered beside the covers", true, answers.await(10, TimeUnit.SECONDS))
        assertEquals("the other covers wait for a place", 6, covers.get())
    }

    @Test fun `the line is in use until the last byte of an answer, also of one that fails`() {
        val line = LineUse()
        val client = HttpClientFactory.create(http.policy, http.auth, "moreader-test", line = line)
        val ask = Request.Builder().url(fake.baseUrl.resolve("/api/v1/info")!!).build()
        assertFalse(line.busy)
        // An image, or anything else that is a client made from this one.
        val answer = client
            .forTransfers()
            .forImages()
            .newCall(ask)
            .execute()
        assertTrue("the answer is not read yet", line.busy)
        answer.body.string()
        assertFalse(line.busy)
        fake.stop()
        assertThrows(IOException::class.java) { client.newCall(ask).execute() }
        assertFalse(line.busy)
    }

    @Test fun `a small request does not wait for the one before it to be acknowledged`() {
        val sockets = java.util.Collections.synchronizedList(mutableListOf<java.net.Socket>())
        val watched =
            http.client
                .newBuilder()
                .addNetworkInterceptor { chain ->
                    sockets += chain.connection()!!.socket()
                    chain.proceed(chain.request())
                }.build()
        for (client in listOf(watched, watched.forImages(), watched.forTransfers())) {
            client.newCall(Request.Builder().url(fake.baseUrl.resolve("/api/v1/info")!!).build()).execute().close()
        }
        assertEquals(3, sockets.size)
        assertEquals("TCP_NODELAY on each", listOf(true, true, true), sockets.map { it.tcpNoDelay })
    }

    @Test fun `a page is not lost with the one who asked for it first`() =
        runBlocking {
            val downloads = AtomicInteger()
            fake.on("GET", "/api/v1/items/1/pages/2") {
                if (downloads.incrementAndGet() == 1) slow.await(20, TimeUnit.SECONDS)
                MockResponse
                    .Builder()
                    .addHeader("Content-Type", "image/jpeg")
                    .body("not really a picture")
                    .build()
            }
            val context = ApplicationProvider.getApplicationContext<Context>()
            val loader = ImageLoader.Builder(context).components { add(imagesFrom { http.client.forTransfers().forImages() }) }.build()
            val request = ImageRequest.Builder(context).data(fake.baseUrl.resolve("/api/v1/items/1/pages/2").toString()).build()
            // Fetched ahead, then laid out; then what fetched it ahead ends, as it does when the page is turned.
            val ahead = async(Dispatchers.Default) { loader.execute(request) }
            withTimeout(10_000) { while (downloads.get() == 0) delay(10) }
            val shown = async(Dispatchers.Default) { loader.execute(request) }
            delay(200)
            ahead.cancel()
            withTimeout(5_000) { shown.await() }
            assertEquals(2, downloads.get())
        }

    @Test fun `a page fetched ahead and laid out at the same moment is downloaded once`() =
        runBlocking {
            val downloads = AtomicInteger()
            fake.on("GET", "/api/v1/items/1/pages/2") {
                downloads.incrementAndGet()
                Thread.sleep(300)
                MockResponse
                    .Builder()
                    .addHeader("Content-Type", "image/jpeg")
                    .body("not really a picture")
                    .build()
            }
            val context = ApplicationProvider.getApplicationContext<Context>()
            val loader =
                ImageLoader
                    .Builder(context)
                    .components { add(imagesFrom { http.client.forTransfers().forImages() }) }
                    .diskCache {
                        DiskCache
                            .Builder()
                            .directory(folder.newFolder("pages").toOkioPath())
                            .maxSizeBytes(1_000_000)
                            .build()
                    }.build()
            val request = ImageRequest.Builder(context).data(fake.baseUrl.resolve("/api/v1/items/1/pages/2").toString()).build()
            withTimeout(20_000) { List(3) { async { loader.execute(request) } }.awaitAll() }
            assertEquals(1, downloads.get())
        }
}
