package app.moreader.work

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.work.ListenableWorker
import androidx.work.WorkerFactory
import androidx.work.WorkerParameters
import androidx.work.testing.TestListenableWorkerBuilder
import androidx.work.workDataOf
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadRunner
import app.moreader.data.download.DownloadState
import app.moreader.support.AccountFixture
import app.moreader.support.FakeBooks
import app.moreader.support.FakeDownloadEnvironment
import app.moreader.support.FakeNetworks.Companion.VPN_OVER_CELLULAR
import app.moreader.support.FakeNetworks.Companion.VPN_OVER_WIFI
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

/** The transfer of a user-initiated job: order, two at a time, Wi-Fi, failures, stops, one owner per item. */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class) // no AppContainer: its background work would outlive the test
class BatchTransferTest {
    @get:Rule val folder = TemporaryFolder()
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val fake = FakeServer()
    private val books = FakeBooks(fake)
    private lateinit var a: AccountFixture
    private lateinit var filesDir: File
    private val environment = FakeDownloadEnvironment({ a })
    private lateinit var spec: BatchSpec

    /** Holds back the answers for the files until [open]ed, so that a test can look at what runs. */
    private class Gate {
        private val latch = CountDownLatch(1)

        fun pass() {
            latch.await(10, TimeUnit.SECONDS)
        }

        fun open() = latch.countDown()
    }

    @Before fun setUp() {
        fake.start()
        filesDir = folder.newFolder("files")
        a = AccountFixture(fake, filesDir)
        a.scheduler.takesBatches = true
        books.add(1, 2, 3, 4)
        runBlocking {
            a.downloads.enqueue(a.downloads.plan(listOf(1, 2, 3, 4)))
            spec = BatchSpec(1, 7, row(1).batchId)
        }
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private suspend fun row(work: Long) = a.db.downloads().get(1, 7, books.item(work))!!

    private fun part(work: Long) = File(DownloadLayout.itemDir(filesDir, 1, 7, books.item(work)), "f${200 + work}.epub.part")

    private suspend fun until(condition: suspend () -> Boolean) = withTimeout(10_000) { while (!condition()) delay(20) }

    private fun transfer() = BatchTransfer(environment)

    @Test fun `everything arrives, two at a time, first volumes first`() =
        runBlocking {
            val asked = CopyOnWriteArrayList<Long>()
            val inFlight = AtomicInteger()
            val most = AtomicInteger()
            for (w in 1L..4L) {
                books.serve(w) {
                    asked += w
                    most.accumulateAndGet(inFlight.incrementAndGet(), ::maxOf)
                    Thread.sleep(150)
                    inFlight.decrementAndGet()
                }
            }
            assertFalse(transfer().run(spec))
            assertEquals(2, most.get())
            assertEquals(setOf(1L, 2L), asked.take(2).toSet())
            assertEquals(setOf(3L, 4L), asked.drop(2).toSet())
            for (w in 1L..4L) assertEquals(DownloadState.COMPLETE, row(w).state)
        }

    @Test fun `on mobile data it hands the request to WorkManager without a request to the server`() =
        runBlocking {
            environment.networks.current = VPN_OVER_CELLULAR
            fake.requests.clear()
            assertFalse(transfer().run(spec))
            assertTrue(fake.requests.isEmpty())
            assertEquals(listOf("work", "work", "", ""), (1L..4L).map { row(it).runner })
            assertEquals(listOf(101L, 102L), a.scheduler.scheduled.map { it.third })
        }

    @Test fun `Wi-Fi going away stops both transfers, keeps what arrived and hands over`() =
        runBlocking {
            val gate = Gate()
            books.serve(1, before = { gate.pass() })
            books.serve(2, before = { gate.pass() })
            val run = async(Dispatchers.Default) { transfer().run(spec) }
            until { fake.requests.count { it.url.encodedPath.endsWith("/content") } == 2 }
            environment.networks.switchTo(VPN_OVER_CELLULAR)
            assertFalse(withTimeout(10_000) { run.await() })
            gate.open()
            for (w in 1L..4L) assertEquals(DownloadState.QUEUED, row(w).state)
            assertEquals(listOf("work", "work", "", ""), (1L..4L).map { row(it).runner })
            assertTrue("no attempt was used up", environment.counts.isEmpty())
            environment.networks.current = VPN_OVER_WIFI
        }

    @Test fun `a server that is down ends the run early, to be tried again later`() =
        runBlocking {
            books.add(5, 6, 7, 8)
            a.downloads.deleteAll()
            a.downloads.enqueue(a.downloads.plan((1L..8L).toList()))
            spec = BatchSpec(1, 7, row(1).batchId)
            for (w in 1L..8L) fake.json("GET", "/api/v1/items/${books.item(w)}", """{"error":"busy","message":"later"}""", 503)
            fake.json("GET", "/api/v1/info", """{"error":"busy","message":"later"}""", 503)
            assertTrue(transfer().run(spec))
            assertTrue("it stopped asking: ${environment.counts.size}", environment.counts.size in 3..4)
            assertTrue((1L..8L).all { row(it).runner == DownloadRunner.JOB && row(it).state == DownloadState.QUEUED })

            books.add(1, 2, 3, 4, 5, 6, 7, 8)
            assertFalse(transfer().run(spec))
            assertTrue((1L..8L).all { row(it).state == DownloadState.COMPLETE })
        }

    @Test fun `an item that keeps failing is given up after eight runs and does not hold back the rest`() =
        runBlocking {
            fake.json("GET", "/api/v1/items/101", """{"error":"busy","message":"later"}""", 503)
            repeat(7) { assertTrue(transfer().run(spec)) }
            assertTrue((2L..4L).all { row(it).state == DownloadState.COMPLETE })
            assertFalse(transfer().run(spec))
            assertEquals(DownloadState.FAILED, row(1).state)
        }

    @Test fun `a job the system stops keeps the partial file and the next one resumes it`() =
        runBlocking {
            val gate = Gate()
            books.serve(1, cutAfter = 60_000)
            books.serve(2, before = { gate.pass() })
            books.serve(3, before = { gate.pass() })
            val run = async(Dispatchers.Default) { transfer().run(spec) }
            until { part(1).length() > 0 && row(1).state == DownloadState.QUEUED }
            withTimeout(10_000) { run.cancelAndJoin() }
            gate.open()
            val have = part(1).length()
            assertEquals(DownloadState.QUEUED, row(2).state)
            assertEquals(DownloadRunner.JOB, row(2).runner)

            books.serve(1)
            fake.requests.clear()
            assertFalse(transfer().run(spec))
            assertEquals("bytes=$have-", books.fileRequests(1).single().headers["Range"])
            assertArrayEquals(
                books.bytes(1),
                a.downloads
                    .bookFile(101)!!
                    .file
                    .readBytes(),
            )
        }

    @Test fun `removing an item while it transfers stops it and the job goes on`() =
        runBlocking {
            val gate = Gate()
            books.serve(1, before = { gate.pass() })
            val run = async(Dispatchers.Default) { transfer().run(spec) }
            until { books.fileRequests(1).isNotEmpty() }
            a.downloads.delete(101)
            assertFalse(withTimeout(10_000) { run.await() })
            gate.open()
            assertEquals(null, a.db.downloads().get(1, 7, 101))
            assertFalse(DownloadLayout.itemDir(filesDir, 1, 7, 101).resolve("f201.epub").exists())
            assertTrue((2L..4L).all { row(it).state == DownloadState.COMPLETE })
        }

    @Test fun `a WorkManager job leaves alone what the user-initiated job or nobody owns`() =
        runBlocking {
            fake.requests.clear()
            assertEquals(ListenableWorker.Result.success(), worker(101).doWork())
            a.db.downloads().upsert(row(2).copy(runner = DownloadRunner.HELD))
            assertEquals(ListenableWorker.Result.success(), worker(102).doWork())
            assertTrue(fake.requests.isEmpty())
            assertEquals(DownloadState.QUEUED, row(1).state)
        }

    @Test fun `two owners of one item never write it at the same time`() =
        runBlocking {
            val gate = Gate()
            books.serve(1, before = { gate.pass() })
            val first = async(Dispatchers.Default) { a.downloads.run(101) }
            until { books.fileRequests(1).isNotEmpty() }
            val second = async(Dispatchers.Default) { a.downloads.run(101) }
            delay(300)
            assertEquals(1, books.fileRequests(1).size)
            gate.open()
            first.await()
            second.await()
            assertEquals("the second found it complete", 1, books.fileRequests(1).size)
        }

    @Test fun `broken items at the head do not stop the rest while the server answers`() =
        runBlocking {
            books.add(5, 6, 7, 8)
            a.downloads.deleteAll()
            a.downloads.enqueue(a.downloads.plan((1L..8L).toList()))
            spec = BatchSpec(1, 7, row(1).batchId)
            for (w in 1L..5L) fake.json("GET", "/api/v1/items/${books.item(w)}", """{"error":"broken","message":"no"}""", 500)
            fake.json("GET", "/api/v1/info", """{"name":"moreader","version":"0","setup_required":false}""")
            assertTrue(transfer().run(spec))
            assertTrue((6L..8L).all { row(it).state == DownloadState.COMPLETE })
            assertTrue((1L..5L).all { row(it).state == DownloadState.QUEUED })
        }

    @Test fun `a job stopped and started again under the same id goes on, and only the new one reports`() =
        runBlocking {
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
            val jobs = TransferJobs(environment, DownloadNotifications(context), scope)
            val gate = Gate()
            books.serve(1, before = { gate.pass() })
            books.serve(2, before = { gate.pass() })
            val first = CopyOnWriteArrayList<Boolean>()
            val second = CopyOnWriteArrayList<Boolean>()
            jobs.start(5, spec, {}, { first += it })
            until { fake.requests.count { it.url.encodedPath.endsWith("/content") } == 2 }
            jobs.stop(5)
            jobs.start(5, spec, {}, { second += it })
            gate.open()
            until { second.isNotEmpty() }
            assertEquals(listOf(false), second.toList())
            assertTrue(first.isEmpty())
            assertTrue((1L..4L).all { row(it).state == DownloadState.COMPLETE })
            scope.cancel()
        }

    @Test fun `signing out stops the transfers of a user-initiated job before the files are cleared`() =
        runBlocking {
            val gate = Gate()
            books.serve(1, before = { gate.pass() })
            books.serve(2, before = { gate.pass() })
            val run = async(Dispatchers.Default) { transfer().run(spec) }
            until { fake.requests.count { it.url.encodedPath.endsWith("/content") } == 2 }

            a.db.downloads().deleteAll()
            a.scheduler.cancelAll()
            withTimeout(5_000) { a.downloads.close() } // without waiting for the server
            DownloadLayout.clear(filesDir)

            assertFalse(withTimeout(5_000) { run.await() })
            gate.open()
            delay(300)
            assertFalse(DownloadLayout.root(filesDir).exists())
        }

    @Test fun `the job shows its notification before it does anything`() =
        runBlocking {
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
            val jobs = TransferJobs(environment, DownloadNotifications(context), scope)
            val titles = CopyOnWriteArrayList<String>()
            val finished = CopyOnWriteArrayList<Boolean>()
            jobs.start(5, spec, { titles += it.extras.getString("android.title")!! }, { finished += it })
            assertEquals("shown synchronously", "Downloads", titles.first())
            until { finished.isNotEmpty() }
            assertEquals(listOf(false), finished.toList())
            assertTrue(titles.last(), titles.last().contains("4 of 4"))
            scope.cancel()
        }

    private fun worker(itemId: Long): DownloadWorker {
        val factory =
            object : WorkerFactory() {
                override fun createWorker(
                    appContext: Context,
                    workerClassName: String,
                    workerParameters: WorkerParameters,
                ): ListenableWorker = DownloadWorker(appContext, workerParameters, environment)
            }
        return TestListenableWorkerBuilder<DownloadWorker>(context)
            .setInputData(
                workDataOf(
                    WorkDownloadScheduler.KEY_SERVER to 1L,
                    WorkDownloadScheduler.KEY_USER to 7L,
                    WorkDownloadScheduler.KEY_ITEM to itemId,
                ),
            ).setWorkerFactory(factory)
            .build()
    }
}
