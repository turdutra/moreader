package app.moreader.download

import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadRunner
import app.moreader.data.download.DownloadState
import app.moreader.data.download.EnqueueResult
import app.moreader.data.download.RunResult
import app.moreader.data.model.ReadStatus
import app.moreader.support.AccountFixture
import app.moreader.support.FakeBooks
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * A caller that leaves half way, a removal while the transfer runs, a finished book that is still downloading, and the
 * storage a retry is charged.
 */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class) // no AppContainer: its background work would outlive the test
class LeavingAndRemovingTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val books = FakeBooks(fake)
    private lateinit var a: AccountFixture
    private lateinit var filesDir: File

    @Before fun setUp() {
        fake.start()
        filesDir = folder.newFolder("files")
        a = AccountFixture(fake, filesDir)
        books.add(1, 2, 3)
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private fun dir(item: Long) = DownloadLayout.itemDir(filesDir, 1, 7, item)

    private suspend fun row(item: Long): DownloadEntity? = a.db.downloads().get(1, 7, item)

    private suspend fun runners() = a.db
        .downloads()
        .all(1, 7)
        .sortedBy { it.queuePos }
        .map { it.runner }

    private fun scheduled() = a.scheduler.scheduled.map { it.third }

    /** Runs [block] in a coroutine that the scheduler hook cancels, and waits for it to end. */
    private suspend fun cancelledDuring(
        hook: (Job) -> Unit,
        block: suspend () -> Unit,
    ) = kotlinx.coroutines.coroutineScope {
        val caller = launch(Dispatchers.Default, start = CoroutineStart.LAZY) { block() }
        hook(caller)
        caller.start()
        caller.join()
    }

    // ---- leaving the screen ----

    @Test fun `leaving while a request is being queued still queues and schedules all of it`() =
        runBlocking {
            val plan = a.downloads.plan(listOf(1, 2, 3))
            cancelledDuring({ caller -> a.scheduler.onSchedule = { caller.cancel() } }) { a.downloads.enqueue(plan) }
            assertEquals(listOf(DownloadRunner.WORK, DownloadRunner.WORK, DownloadRunner.HELD), runners())
            assertEquals(listOf(101L, 102L), scheduled())
        }

    @Test fun `leaving while the job is being asked for leaves no item owned by a job that is not there`() =
        runBlocking {
            val plan = a.downloads.plan(listOf(1, 2, 3))
            cancelledDuring({ caller -> a.scheduler.onScheduleBatch = { caller.cancel() } }) { a.downloads.enqueue(plan) }
            assertEquals(listOf(DownloadRunner.WORK, DownloadRunner.WORK, DownloadRunner.HELD), runners())
            assertEquals(listOf(101L, 102L), scheduled())
        }

    @Test fun `leaving while the Wi-Fi rule is applied still reschedules everything`() =
        runBlocking {
            a.downloads.enqueue(a.downloads.plan(listOf(1, 2, 3)))
            a.scheduler.scheduled.clear()
            cancelledDuring({ caller -> a.scheduler.onCancel = { caller.cancel() } }) { a.downloads.rescheduleWaiting() }
            assertEquals(listOf(DownloadRunner.WORK, DownloadRunner.WORK, DownloadRunner.HELD), runners())
            assertEquals(listOf(101L, 102L), scheduled())
        }

    // ---- removing while it transfers ----

    private fun audiobook(secondFile: CountDownLatch) {
        fun bytes(
            size: Int,
            etag: String,
        ) = MockResponse
            .Builder()
            .code(200)
            .addHeader("ETag", etag)
            .body(Buffer().write(ByteArray(size) { 1 }))
            .build()
        fake.json(
            "GET",
            "/api/v1/works/5",
            """{"id":5,"title":"Work 5","authors":[],"items":[{"id":20,"library_id":1,"kind":"audio","files_count":2,""" +
                """"missing":false,"added_at":1}],"locked_fields":[],"created_at":1,"updated_at":2}""",
        )
        fake.json(
            "GET",
            "/api/v1/items/20",
            """{"id":20,"work_id":5,"work_title":"Work 5","authors":[],"library_id":1,"kind":"audio","files_count":2,"missing":false}""",
        )
        fake.json(
            "GET",
            "/api/v1/items/20/files",
            (1..2).joinToString(",", "[", "]") {
                """{"id":$it,"path":"0$it.mp3","size":3000,"missing":false,"content_type":"audio/mpeg",""" +
                    """"content_url":"/api/v1/files/$it/content"}"""
            },
        )
        fake.json("GET", "/api/v1/items/20/chapters", "[]")
        fake.on("GET", "/api/v1/files/1/content") { bytes(3000, "\"t1\"") }
        fake.on("GET", "/api/v1/files/2/content") {
            secondFile.await(10, TimeUnit.SECONDS)
            bytes(3000, "\"t2\"")
        }
    }

    @Test fun `removing an audiobook while its second file arrives leaves no file and no row`() =
        runBlocking {
            val gate = CountDownLatch(1)
            audiobook(gate)
            a.downloads.enqueue(a.downloads.plan(listOf(5)))
            val run = async(Dispatchers.Default) { a.downloads.run(20) }
            withTimeout(10_000) { while (fake.requests.none { it.url.encodedPath == "/api/v1/files/2/content" }) delay(20) }
            assertTrue(File(dir(20), "f1.mp3").exists())

            withTimeout(10_000) { a.downloads.delete(20) }
            assertNull(row(20))
            assertFalse(dir(20).exists())

            gate.countDown()
            assertEquals(RunResult.Gone, withTimeout(10_000) { run.await() })
            delay(300)
            assertFalse("nothing was written after the removal", dir(20).exists())
            assertNull(row(20))
        }

    @Test fun `removing an audiobook between two files does not bring its directory back`() =
        runBlocking {
            audiobook(CountDownLatch(0))
            a.downloads.enqueue(a.downloads.plan(listOf(5)))
            val between = CompletableDeferred<Unit>()
            val goOn = CompletableDeferred<Unit>()
            val run =
                async(Dispatchers.Default) {
                    a.downloads.run(20) { _, _ ->
                        a.now += 1_000 // every report gets through
                        if (File(dir(20), "f1.mp3").exists() && between.complete(Unit)) goOn.await()
                    }
                }
            withTimeout(10_000) { between.await() }

            withTimeout(10_000) { a.downloads.delete(20) }
            goOn.complete(Unit)

            assertEquals(RunResult.Gone, withTimeout(10_000) { run.await() })
            assertFalse(dir(20).exists())
            assertNull(row(20))
        }

    @Test fun `signing out between two files leaves no file, and nothing starts afterwards`() =
        runBlocking {
            audiobook(CountDownLatch(0))
            a.downloads.enqueue(a.downloads.plan(listOf(5)))
            val between = CompletableDeferred<Unit>()
            val goOn = CompletableDeferred<Unit>()
            val run =
                async(Dispatchers.Default) {
                    a.downloads.run(20) { _, _ ->
                        a.now += 1_000 // every report gets through
                        if (File(dir(20), "f1.mp3").exists() && between.complete(Unit)) goOn.await()
                    }
                }
            withTimeout(10_000) { between.await() }
            val again = a.downloads.plan(listOf(1))

            // What signing out does: the rows, then the transfers, then the files.
            a.db.downloads().deleteAll()
            withTimeout(10_000) { a.downloads.close() }
            DownloadLayout.clear(filesDir)
            goOn.complete(Unit)

            assertEquals(RunResult.Gone, withTimeout(10_000) { run.await() })
            assertFalse(DownloadLayout.root(filesDir).exists())
            assertEquals(EnqueueResult.NothingToDo, a.downloads.enqueue(again))
            assertNull(row(101))
        }

    // ---- a finished book that is still downloading ----

    /** A second item of work 1 (its audiobook), queued, with part of it on disk. */
    private suspend fun queuedSecondItem() {
        val first = row(101)!!
        a.db.downloads().upsert(
            first.copy(itemId = 150, kind = "audio", state = DownloadState.QUEUED, bytes = 500, totalBytes = 1000, completedAt = 0),
        )
        dir(150).mkdirs()
        File(dir(150), "f9.mp3.part").writeBytes(ByteArray(500))
    }

    private suspend fun completeFirst() {
        a.downloads.enqueue(a.downloads.plan(listOf(1)))
        a.downloads.run(101)
    }

    @Test fun `remove finished books keeps what is still downloading`() =
        runBlocking {
            completeFirst()
            queuedSecondItem()
            val size = DownloadLayout.sizeOf(dir(101))
            a.shelf.setStatus(1, ReadStatus.Finished)
            val question = a.finished.ask.value
                .single()
            assertEquals(listOf(101L), question.itemIds)
            assertEquals(size, question.bytes)

            a.downloads.removeFinished()
            assertNull(row(101))
            assertEquals(DownloadState.QUEUED, row(150)!!.state)
            assertTrue(File(dir(150), "f9.mp3.part").exists())
        }

    @Test fun `a download that started again before the removal commits is kept`() =
        runBlocking {
            a.settings = a.settings.copy(afterFinish = app.moreader.data.download.AfterFinish.Remove)
            completeFirst()
            a.shelf.setStatus(1, ReadStatus.Finished)
            val entry = a.finished.undo.value
                .single()
            a.db.downloads().upsert(row(101)!!.copy(state = DownloadState.QUEUED))

            a.finished.commit(entry)
            assertNotNull(row(101))
            assertTrue(dir(101).exists())
        }

    @Test fun `a finished book with nothing complete asks nothing`() =
        runBlocking {
            a.downloads.enqueue(a.downloads.plan(listOf(1)))
            a.shelf.setStatus(1, ReadStatus.Finished)
            assertTrue(
                a.finished.ask.value
                    .isEmpty(),
            )
            assertNotNull(row(101))
        }

    // ---- what a retry is charged ----

    @Test fun `asking again for a cut-off download is charged only for what is missing`() =
        runBlocking {
            completeFirst()
            a.downloads.enqueue(a.downloads.plan(listOf(2)))
            books.serve(2, cutAfter = 80_000)
            a.downloads.run(102)
            a.downloads.giveUp(102)
            val have = DownloadLayout.sizeOf(dir(102))
            // how much of the cut transfer the client had read is a matter of timing
            assertTrue("$have", have in 1 until FakeBooks.SIZE)

            val plan = a.downloads.plan(listOf(2))
            assertEquals(FakeBooks.SIZE - have, plan.totalBytes)
            // Room for the whole of it once, not twice.
            a.settings = a.settings.copy(limitBytes = DownloadLayout.sizeOf(dir(101)) + FakeBooks.SIZE + 2_000)
            assertEquals(EnqueueResult.Queued(1), a.downloads.enqueue(plan))
            assertEquals(have, row(102)!!.bytes)
            assertEquals(FakeBooks.SIZE.toLong(), row(102)!!.totalBytes)
        }
}
