package app.moreader.work

import android.app.ForegroundServiceStartNotAllowedException
import android.content.Context
import android.content.pm.ServiceInfo
import androidx.concurrent.futures.CallbackToFutureAdapter
import androidx.test.core.app.ApplicationProvider
import androidx.work.ForegroundInfo
import androidx.work.ForegroundUpdater
import androidx.work.ListenableWorker
import androidx.work.ListenableWorker.Result
import androidx.work.WorkerFactory
import androidx.work.WorkerParameters
import androidx.work.testing.TestListenableWorkerBuilder
import androidx.work.workDataOf
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadState
import app.moreader.data.net.NetworkPolicy
import app.moreader.support.AccountFixture
import app.moreader.support.FakeNetworks
import app.moreader.support.FakeNetworks.Companion.CELLULAR
import app.moreader.support.FakeNetworks.Companion.VPN_OVER_CELLULAR
import app.moreader.support.FakeNetworks.Companion.VPN_OVER_WIFI
import app.moreader.support.FakeNetworks.Companion.WIFI
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import mockwebserver3.RecordedRequest
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.util.UUID
import java.util.concurrent.TimeUnit

/** The real [DownloadWorker] over a scripted server: the network rule, stops, failures and the foreground service. */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class) // no AppContainer: its background work would outlive the test
class DownloadWorkerTest {
    @get:Rule val folder = TemporaryFolder()
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val fake = FakeServer()
    private val networks = FakeNetworks(VPN_OVER_WIFI)
    private lateinit var a: AccountFixture
    private lateinit var filesDir: File

    private var visible = false
    private var armed = 0
    private var promoted = mutableListOf<ForegroundInfo>()
    private var promotionError: Exception? = null
    private var promotionAttempts = 0

    private val book = ByteArray(600_000) { (it * 11).toByte() }

    private val failures =
        object : FailureCounter {
            val counts = mutableMapOf<String, Int>()

            override fun add(key: String) = ((counts[key] ?: 0) + 1).also { counts[key] = it }

            override fun clear(key: String) {
                counts.remove(key)
            }
        }

    private val environment =
        object : DownloadEnvironment {
            override suspend fun downloads(
                serverId: Long,
                userId: Long,
            ): DownloadManager? = a.downloads.takeIf { serverId == 1L && userId == 7L }

            override suspend fun wifiOnly() = a.settings.wifiOnly

            override val network = NetworkPolicy(networks)
            override val foreground = ForegroundRules(appVisible = { visible }, batteryExempt = { false }, sdk = 36)
            override val failures = this@DownloadWorkerTest.failures

            override fun awaitWifi() {
                armed++
            }
        }

    @Before fun setUp() {
        fake.start()
        filesDir = folder.newFolder("files")
        a = AccountFixture(fake, filesDir)
        fake.json(
            "GET",
            "/api/v1/works/6",
            """{"id":6,"title":"Work 6","authors":[],"items":[{"id":21,"library_id":1,"kind":"epub","files_count":1,""" +
                """"missing":false,"added_at":1}],"locked_fields":[],"created_at":1,"updated_at":2}""",
        )
        fake.json(
            "GET",
            "/api/v1/items/21",
            """{"id":21,"work_id":6,"work_title":"Work 6","authors":[],"library_id":1,"kind":"epub","files_count":1,"missing":false}""",
        )
        fake.json(
            "GET",
            "/api/v1/items/21/files",
            """[{"id":3,"path":"Dune.epub","size":${book.size},"missing":false,"content_type":"application/epub+zip",""" +
                """"content_url":"/api/v1/files/3/content"}]""",
        )
        serveBook()
        runBlocking { a.downloads.enqueue(a.downloads.plan(listOf(6))) }
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    /** The whole book, or the rest of it for a Range request; [slow] trickles it out. */
    private fun serveBook(
        slow: Boolean = false,
        onRequest: () -> Unit = {},
    ) {
        fake.on("GET", "/api/v1/files/3/content") { request: RecordedRequest ->
            onRequest()
            val from = request.headers["Range"]
                ?.removePrefix("bytes=")
                ?.removeSuffix("-")
                ?.toInt()
            val builder =
                MockResponse
                    .Builder()
                    .code(if (from == null) 200 else 206)
                    .addHeader("ETag", "\"e1\"")
                    .body(Buffer().write(book.copyOfRange(from ?: 0, book.size)))
            if (from != null) builder.addHeader("Content-Range", "bytes $from-${book.size - 1}/${book.size}")
            if (slow) builder.throttleBody(20_000, 200, TimeUnit.MILLISECONDS)
            builder.build()
        }
    }

    private fun worker(
        userId: Long = 7,
        attempt: Int = 1,
    ): DownloadWorker {
        val factory =
            object : WorkerFactory() {
                override fun createWorker(
                    appContext: Context,
                    workerClassName: String,
                    workerParameters: WorkerParameters,
                ): ListenableWorker = DownloadWorker(appContext, workerParameters, environment)
            }
        val updater =
            object : ForegroundUpdater {
                override fun setForegroundAsync(
                    context: Context,
                    id: UUID,
                    foregroundInfo: ForegroundInfo,
                ): ListenableFuture<Void?> =
                    CallbackToFutureAdapter.getFuture { completer ->
                        promotionAttempts++
                        val error = promotionError
                        if (error != null) {
                            completer.setException(error)
                        } else {
                            promoted += foregroundInfo
                            completer.set(null)
                        }
                        "foreground"
                    }
            }
        return TestListenableWorkerBuilder<DownloadWorker>(context)
            .setInputData(
                workDataOf(
                    WorkDownloadScheduler.KEY_SERVER to 1L,
                    WorkDownloadScheduler.KEY_USER to userId,
                    WorkDownloadScheduler.KEY_ITEM to 21L,
                ),
            ).setRunAttemptCount(attempt)
            .setWorkerFactory(factory)
            .setForegroundUpdater(updater)
            .build()
    }

    private suspend fun row() = a.db.downloads().get(1, 7, 21)!!

    private val part get() = File(DownloadLayout.itemDir(filesDir, 1, 7, 21), "f3.epub.part")

    private fun fileRequests() = fake.requests.filter { it.url.encodedPath == "/api/v1/files/3/content" }

    private suspend fun waitForPart() =
        withTimeout(10_000) {
            while (part.length() == 0L) delay(20)
        }

    /** After an interruption: the next run asks only for the rest and the book is whole. */
    private suspend fun assertResumes() {
        val have = part.length()
        assertTrue("part of the book is on disk ($have)", have in 1 until book.size)
        serveBook()
        fake.requests.clear()
        assertEquals(Result.success(), worker().doWork())
        assertEquals("bytes=$have-", fileRequests().single().headers["Range"])
        assertArrayEquals(
            book,
            a.downloads
                .bookFile(21)!!
                .file
                .readBytes(),
        )
    }

    @Test fun `on Wi-Fi behind the VPN the book downloads`() =
        runBlocking {
            assertEquals(Result.success(), worker().doWork())
            assertEquals(DownloadState.COMPLETE, row().state)
            assertEquals(0, armed)
        }

    @Test fun `on mobile data it waits without touching the server or using up attempts`() =
        runBlocking {
            networks.current = VPN_OVER_CELLULAR
            fake.requests.clear()
            assertEquals(Result.retry(), worker(attempt = 40).doWork())
            assertEquals(DownloadState.QUEUED, row().state)
            assertEquals(DownloadState.WAITING_FOR_WIFI, row().error)
            assertTrue(fake.requests.isEmpty())
            assertEquals(1, armed)
            assertTrue(failures.counts.isEmpty())
        }

    @Test fun `with Wi-Fi only off mobile data downloads`() =
        runBlocking {
            networks.current = CELLULAR
            a.settings = a.settings.copy(wifiOnly = false)
            assertEquals(Result.success(), worker().doWork())
        }

    @Test fun `Wi-Fi going away stops the transfer, and it continues later`() =
        runBlocking {
            serveBook(slow = true)
            val run = async(Dispatchers.Default) { worker().doWork() }
            waitForPart()
            networks.switchTo(VPN_OVER_CELLULAR)
            assertEquals(Result.retry(), withTimeout(10_000) { run.await() })
            assertEquals(DownloadState.WAITING_FOR_WIFI, row().error)
            assertEquals(1, armed)
            assertTrue(failures.counts.isEmpty())
            networks.current = WIFI
            assertResumes()
        }

    @Test fun `a VPN that moves to mobile data without any callback is noticed as bytes arrive`() =
        runBlocking {
            serveBook { networks.current = VPN_OVER_CELLULAR }
            assertEquals(Result.retry(), worker().doWork())
            assertEquals(DownloadState.WAITING_FOR_WIFI, row().error)
            networks.current = WIFI
            assertResumes()
        }

    @Test fun `a job the system stops keeps the partial file and resumes with a Range request`() =
        runBlocking {
            // What Android 15 does after 6 hours of dataSync: WorkManager cancels the worker and runs it again later.
            serveBook(slow = true)
            val run = async(Dispatchers.Default) { worker().doWork() }
            waitForPart()
            withTimeout(10_000) { run.cancelAndJoin() }
            assertTrue(run.isCancelled)
            assertEquals(DownloadState.QUEUED, row().state)
            assertTrue(failures.counts.isEmpty())
            assertResumes()
        }

    @Test fun `only real failures use up the attempts`() =
        runBlocking {
            fake.json("GET", "/api/v1/items/21", """{"error":"busy","message":"later"}""", 503)
            repeat(7) { assertEquals(Result.retry(), worker(attempt = 30).doWork()) }
            assertEquals(Result.failure(), worker(attempt = 1).doWork())
        }

    @Test fun `another account's job does nothing`() =
        runBlocking {
            assertEquals(Result.failure(), worker(userId = 8).doWork())
        }

    @Test fun `no foreground service is asked for while the app is not on screen`() =
        runBlocking {
            assertEquals(Result.success(), worker().doWork())
            assertEquals(0, promotionAttempts)
        }

    @Test fun `on screen the job shows a dataSync foreground notification`() =
        runBlocking {
            visible = true
            assertEquals(Result.success(), worker().doWork())
            assertTrue(promoted.isNotEmpty())
            assertEquals(ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC, promoted.first().foregroundServiceType)
        }

    @Test fun `a refused foreground service does not stop the download and is not asked for again`() =
        runBlocking {
            visible = true
            promotionError = ForegroundServiceStartNotAllowedException("time limit exhausted")
            assertEquals(Result.success(), worker().doWork())
            assertEquals(1, promotionAttempts)
            assertEquals(DownloadState.COMPLETE, row().state)
        }

    @Test fun `expedited work below Android 12 gets a notification with the book's title`() =
        runBlocking {
            val info = worker().getForegroundInfo()
            assertEquals(ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC, info.foregroundServiceType)
            assertTrue(
                info.notification.extras
                    .getString("android.title")!!
                    .contains("Work 6"),
            )
        }
}
