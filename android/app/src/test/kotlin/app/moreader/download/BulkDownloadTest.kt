package app.moreader.download

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.db.CollectionEntity
import app.moreader.data.db.CollectionWorkEntity
import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadRunner
import app.moreader.data.download.DownloadState
import app.moreader.data.download.EnqueueResult
import app.moreader.data.download.RunResult
import app.moreader.data.download.waitsItsTurn
import app.moreader.data.repo.SeriesRepository
import app.moreader.support.AccountFixture
import app.moreader.support.FakeBooks
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import app.moreader.ui.downloads.DownloadPrompt
import app.moreader.ui.downloads.DownloadRequester
import app.moreader.ui.folders.FolderViewModel
import app.moreader.ui.series.SeriesDetailViewModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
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

/** A request for several items: its reading order, two at a time, asking again, and who owns each item. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class) // no AppContainer: its background work would outlive the test
class BulkDownloadTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val books = FakeBooks(fake)
    private lateinit var a: AccountFixture
    private val models = mutableListOf<ViewModel>()
    private lateinit var filesDir: File

    @Before fun setUp() {
        Dispatchers.setMain(Dispatchers.Unconfined)
        fake.start()
        filesDir = folder.newFolder("files")
        a = AccountFixture(fake, filesDir)
        books.add(1, 2, 3, 4, 5)
    }

    /** A view model still collecting on Main while Main is reset fails the test: stop them first. */
    private fun <T : ViewModel> tracked(model: T): T = model.also { models += it }

    @After fun tearDown() {
        runBlocking {
            models.forEach {
                it.viewModelScope.coroutineContext.job
                    .cancelAndJoin()
            }
        }
        Dispatchers.resetMain()
        a.close()
        fake.stop()
    }

    private suspend fun queue(vararg works: Long) = a.downloads.enqueue(a.downloads.plan(works.toList()))

    private suspend fun row(work: Long): DownloadEntity = a.db.downloads().get(1, 7, books.item(work))!!

    private suspend fun rows() = a.db.downloads().all(1, 7)

    private fun scheduledWorks() = a.scheduler.scheduled.map { it.third - 100 }

    private suspend fun DownloadRequester.confirmed() {
        withTimeout(10_000) { prompt.first { it is DownloadPrompt.Confirm } }
        confirm()
        withTimeout(10_000) { prompt.first { it is DownloadPrompt.Done } }
    }

    @Test fun `a series is fetched in the order of its volumes, not of their ids`() =
        runBlocking {
            fake.json(
                "GET",
                "/api/v1/series/4",
                """{"id":4,"name":"Saga","work_count":3,"finished_count":0,"authors":[],"genres":[],"tags":[],"works":[""" +
                    listOf(3 to 1, 1 to 2, 2 to 3).joinToString(",") { (work, volume) ->
                        """{"id":$work,"title":"Saga $volume","kinds":["epub"],"missing":false,"item_id":${100 + work},""" +
                            """"volume_number":$volume.0}"""
                    } + "]}",
            )
            val vm = tracked(SeriesDetailViewModel(SeriesRepository(a.api) {}, 4, a.downloads))
            withTimeout(10_000) { vm.state.first { it.series != null } }
            vm.downloadAll()
            val asked = withTimeout(10_000) { vm.downloadPrompt.first { it != null && it !is DownloadPrompt.Planning } }
            assertTrue("$asked", asked is DownloadPrompt.Confirm)
            vm.confirmDownload()
            withTimeout(10_000) { vm.downloadPrompt.first { it is DownloadPrompt.Done } }

            assertEquals(listOf(3L, 1L, 2L), rows().sortedBy { it.queuePos }.map { it.workId })
            assertEquals("volumes 1 and 2 go first", listOf(3L, 1L), scheduledWorks())
            assertEquals(listOf(true, false), a.scheduler.expedited)
        }

    @Test fun `a folder is fetched in its reading order, also the works this device has not cached`() =
        runBlocking {
            a.db.personal().upsertCollection(
                CollectionEntity(1, 9, null, "List", null, "folder", true, "private", null, null, 0, 1, 1, false),
            )
            listOf(4L, 1L, 3L).forEachIndexed { position, work ->
                a.db.personal().upsertCollectionWork(CollectionWorkEntity(1, 9, work, position.toLong(), 1, 1, false))
            }
            val requester = DownloadRequester(a.downloads, CoroutineScope(Dispatchers.Unconfined))
            val vm = tracked(FolderViewModel(a.folders, 9, requester))
            vm.downloadAll() // nothing is cached: the titles are not even known
            requester.confirmed()

            assertEquals(listOf(4L, 1L, 3L), rows().sortedBy { it.queuePos }.map { it.workId })
            assertEquals(listOf(4L, 1L), scheduledWorks())
        }

    @Test fun `two at a time, the next starts as one ends, fails for good or is removed`() =
        runBlocking {
            assertEquals(EnqueueResult.Queued(5), queue(1, 2, 3, 4, 5))
            assertEquals(listOf(1L, 2L), scheduledWorks())
            assertEquals(listOf(3L, 4L, 5L), rows().filter { waitsItsTurn(it, rows()) }.map { it.workId }.sorted())

            assertEquals(RunResult.Complete, a.downloads.run(books.item(1)))
            assertEquals(listOf(1L, 2L, 3L), scheduledWorks())

            a.downloads.delete(books.item(2))
            assertEquals(listOf(1L, 2L, 3L, 4L), scheduledWorks())

            a.downloads.giveUp(books.item(3))
            assertEquals(listOf(1L, 2L, 3L, 4L, 5L), scheduledWorks())
            assertEquals(DownloadState.FAILED, row(3).state)
            assertTrue(rows().none { waitsItsTurn(it, rows()) })
        }

    @Test fun `a failure that will be retried keeps its place, nothing overtakes it`() =
        runBlocking {
            queue(1, 2, 3)
            books.serve(1, cutAfter = 50_000)
            assertTrue(a.downloads.run(books.item(1)) is RunResult.Retry)
            assertEquals(listOf(1L, 2L), scheduledWorks())
            assertEquals(DownloadRunner.HELD, row(3).runner)
        }

    @Test fun `download all again fetches only what is missing - the missing bytes and nothing that is done`() =
        runBlocking {
            queue(1, 2, 3)
            books.serve(2, cutAfter = 80_000)
            assertEquals(RunResult.Complete, a.downloads.run(books.item(1)))
            assertTrue(a.downloads.run(books.item(2)) is RunResult.Retry)
            assertEquals(RunResult.Complete, a.downloads.run(books.item(3)))
            a.downloads.giveUp(books.item(2)) // the eighth failure

            val dir = DownloadLayout.itemDir(filesDir, 1, 7, books.item(2))
            val have = File(dir, "f202.epub.part").length()
            assertTrue("a failed item's files stay ($have)", have in 1 until FakeBooks.SIZE)
            assertEquals(DownloadState.FAILED, row(2).state)

            books.serve(2)
            fake.requests.clear()
            val plan = a.downloads.plan(listOf(1, 2, 3))
            assertEquals(listOf(books.item(2)), plan.items.map { it.itemId })
            assertEquals(2, plan.alreadyThere)
            assertEquals(EnqueueResult.Queued(1), a.downloads.enqueue(plan))
            assertEquals(RunResult.Complete, a.downloads.run(books.item(2)))

            assertEquals("bytes=$have-", books.fileRequests(2).single().headers["Range"])
            assertTrue(books.fileRequests(1).isEmpty())
            assertTrue(books.fileRequests(3).isEmpty())
            assertArrayEquals(
                books.bytes(2),
                a.downloads
                    .bookFile(books.item(2))!!
                    .file
                    .readBytes(),
            )
        }

    @Test fun `what is queued or running is not queued again`() =
        runBlocking {
            queue(1, 2, 3)
            a.scheduler.scheduled.clear()
            val again = a.downloads.plan(listOf(1, 2, 3))
            assertTrue(again.items.isEmpty())
            assertEquals(3, again.alreadyThere)
            assertEquals(EnqueueResult.NothingToDo, a.downloads.enqueue(again))
            assertTrue(a.scheduler.scheduled.isEmpty())
        }

    @Test fun `one book that is gone does not stop the rest of a series`() =
        runBlocking {
            fake.json("GET", "/api/v1/works/2", """{"error":"not_found","message":"gone"}""", 404)
            assertEquals(
                listOf(101L, 103L),
                a.downloads
                    .plan(listOf(1, 2, 3))
                    .items
                    .map { it.itemId },
            )
        }

    @Test fun `a user-initiated job takes the whole request and WorkManager none of it`() =
        runBlocking {
            a.scheduler.takesBatches = true
            queue(1, 2, 3)
            assertEquals(1, a.scheduler.batches.size)
            assertTrue(a.scheduler.scheduled.isEmpty())
            assertTrue(rows().all { it.runner == DownloadRunner.JOB })
            // a single tap stays with WorkManager
            queue(4)
            assertEquals(listOf(4L), scheduledWorks())
            assertEquals(1, a.scheduler.batches.size)
        }

    @Test fun `changing the Wi-Fi rule keeps the order and the two at a time`() =
        runBlocking {
            queue(1, 2, 3, 4)
            a.scheduler.scheduled.clear()
            a.downloads.rescheduleWaiting()
            assertEquals(listOf(1L, 2L), scheduledWorks())
        }

    @Test fun `changing the Wi-Fi rule asks for the user-initiated job anew`() =
        runBlocking {
            a.scheduler.takesBatches = true
            queue(1, 2)
            val batch = row(1).batchId
            a.downloads.rescheduleWaiting()
            assertEquals(listOf(batch), a.scheduler.cancelledBatches)
            assertEquals(listOf(batch, batch), a.scheduler.batches)
        }

    @Test fun `after a restart a surviving job is left alone and a lost one goes to WorkManager`() =
        runBlocking {
            a.scheduler.takesBatches = true
            queue(1, 2, 3)
            a.downloads.repair()
            assertTrue("the persisted job is there", a.scheduler.scheduled.isEmpty())

            a.scheduler.pendingBatches.clear()
            a.downloads.repair()
            assertEquals(listOf(1L, 2L), scheduledWorks())
            assertEquals(listOf("work", "work", ""), rows().sortedBy { it.queuePos }.map { it.runner })
        }

    @Test fun `after a restart a request interrupted between two items goes on`() =
        runBlocking {
            queue(1, 2, 3)
            // The process died after item 1 was marked complete and before the next one was scheduled.
            a.db.downloads().upsert(row(1).copy(state = DownloadState.COMPLETE))
            a.scheduler.scheduled.clear()
            a.downloads.repair()
            assertEquals(listOf(3L), scheduledWorks())
            assertFalse(rows().any { waitsItsTurn(it, rows()) })
        }
}
