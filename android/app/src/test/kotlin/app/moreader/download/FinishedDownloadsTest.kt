package app.moreader.download

import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.AfterFinish
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadSort
import app.moreader.data.download.DownloadState
import app.moreader.data.download.follow
import app.moreader.data.model.ReadStatus
import app.moreader.data.sync.ReadDraft
import app.moreader.support.AccountFixture
import app.moreader.support.FakeBooks
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import app.moreader.ui.downloads.orderDownloads
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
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

/** "After finishing a book", "Remove finished books", sizes, and never removing what is open. */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class) // no AppContainer: its background work would outlive the test
class FinishedDownloadsTest {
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
        runBlocking {
            a.downloads.enqueue(a.downloads.plan(listOf(1, 2, 3)))
            for (w in 1L..3L) a.downloads.run(books.item(w))
        }
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private suspend fun row(work: Long): DownloadEntity? = a.db.downloads().get(1, 7, books.item(work))

    private fun files(work: Long) = DownloadLayout.itemDir(filesDir, 1, 7, books.item(work))

    private fun size(work: Long) = DownloadLayout.sizeOf(files(work))

    private suspend fun finish(work: Long) = a.shelf.setStatus(work, ReadStatus.Finished)

    private fun prefer(choice: AfterFinish) {
        a.settings = a.settings.copy(afterFinish = choice)
    }

    @Test fun `asking is the default, and says which book and how much it frees`() =
        runBlocking {
            assertEquals(AfterFinish.Ask, DownloadSettings().afterFinish)
            val freed = size(1)
            finish(1)
            val question = a.finished.ask.value
                .single()
            assertEquals("Work 1", question.title)
            assertEquals(freed, question.bytes)
            assertNotNull("nothing goes before the answer", a.downloads.bookFile(101))

            a.finished.answer(remove = true, dontAskAgain = false)
            assertTrue(
                a.finished.ask.value
                    .isEmpty(),
            )
            assertNull(row(1))
            assertFalse(files(1).exists())
            assertEquals(AfterFinish.Ask, a.settings.afterFinish)
        }

    @Test fun `keeping keeps, and not asking again becomes the setting`() =
        runBlocking {
            finish(1)
            a.finished.answer(remove = false, dontAskAgain = true)
            assertNotNull(a.downloads.bookFile(101))
            assertEquals(AfterFinish.Keep, a.settings.afterFinish)
            finish(2)
            assertTrue(
                a.finished.ask.value
                    .isEmpty(),
            )
            assertTrue(
                a.finished.undo.value
                    .isEmpty(),
            )
            assertNotNull(a.downloads.bookFile(102))

            prefer(AfterFinish.Ask)
            finish(3)
            a.finished.answer(remove = true, dontAskAgain = true)
            assertEquals(AfterFinish.Remove, a.settings.afterFinish)
        }

    @Test fun `remove waits for the snackbar, and undo keeps the files`() =
        runBlocking {
            prefer(AfterFinish.Remove)
            finish(1)
            finish(2)
            assertTrue(
                a.finished.ask.value
                    .isEmpty(),
            )
            val (first, second) = a.finished.undo.value
            assertNotNull("nothing is deleted while the snackbar shows", a.downloads.bookFile(101))

            a.finished.undo(first)
            a.finished.commit(first) // a late dismissal of an undone snackbar
            assertNotNull(a.downloads.bookFile(101))

            a.finished.commit(second)
            assertNull(row(2))
            assertFalse(files(2).exists())
            assertTrue(
                a.finished.undo.value
                    .isEmpty(),
            )
        }

    @Test fun `every way of saying finished is noticed, and taking it back cancels`() =
        runBlocking {
            a.shelf.addRead(1, ReadDraft(ReadStatus.Finished, finishedOn = "2020-01-02"))
            assertEquals(
                listOf(1L),
                a.finished.ask.value
                    .map { it.workId },
            )

            a.shelf.addRead(2, ReadDraft(ReadStatus.Reading, startedOn = "2026-01-02"))
            val read = a.db
                .personal()
                .readsOf(1, 2)
                .single()
            a.shelf.updateRead(read.id, ReadDraft(ReadStatus.Finished, startedOn = "2026-01-02", finishedOn = "2026-02-02"))
            assertEquals(
                listOf(1L, 2L),
                a.finished.ask.value
                    .map { it.workId },
            )

            a.shelf.setStatus(1, ReadStatus.Reading, today = "2026-03-01")
            assertEquals(
                "reading it again",
                listOf(2L),
                a.finished.ask.value
                    .map { it.workId },
            )

            a.shelf.deleteRead(
                a.db
                    .personal()
                    .readsOf(1, 2)
                    .single()
                    .id,
            )
            assertTrue(
                a.finished.ask.value
                    .isEmpty(),
            )
        }

    @Test fun `a book without a download asks nothing, and giving up on one neither`() =
        runBlocking {
            a.shelf.setStatus(9, ReadStatus.Finished)
            a.shelf.setStatus(1, ReadStatus.Abandoned)
            assertTrue(
                a.finished.ask.value
                    .isEmpty(),
            )
        }

    @Test fun `a book open in a reader goes only when it is closed`() =
        runBlocking {
            val close = a.openBooks.hold(101)
            finish(1)
            a.finished.answer(remove = true, dontAskAgain = false)
            assertTrue(row(1)!!.removeWhenClosed)
            assertNotNull("the reader keeps its file", a.downloads.bookFile(101))
            a.downloads.removePending()
            assertNotNull(a.downloads.bookFile(101))

            close()
            close() // closing twice is once
            a.downloads.removePending()
            assertNull(row(1))
            assertFalse(files(1).exists())
        }

    @Test fun `the book loaded in the player counts as open, and following what is open removes it`() =
        runBlocking {
            a.openBooks.player(101)
            val following = launch(Dispatchers.Default) { a.openBooks.follow { a.downloads } }
            withTimeout(10_000) { while (row(1)!!.openedAt == 0L) delay(20) }
            assertEquals(a.now, row(1)!!.openedAt)

            a.downloads.delete(101) // "Remove" on the Downloads tab while it plays
            assertTrue(row(1)!!.removeWhenClosed)
            a.openBooks.player(null)
            withTimeout(10_000) { while (row(1) != null) delay(20) }
            assertFalse(files(1).exists())
            following.cancel()
        }

    @Test fun `a changed file is not replaced while the book is open`() =
        runBlocking {
            fake.on("GET", books.filePath(1)) {
                mockwebserver3.MockResponse
                    .Builder()
                    .code(200)
                    .addHeader("ETag", "\"changed\"")
                    .body("new")
                    .build()
            }
            val close = a.openBooks.hold(101)
            assertEquals(emptyList<Long>(), a.downloads.checkForUpdates())
            assertNotNull(a.downloads.bookFile(101))
            close()
            assertEquals(listOf(101L), a.downloads.checkForUpdates())
        }

    @Test fun `asking for a book again cancels its pending removal`() =
        runBlocking {
            val close = a.openBooks.hold(101)
            a.downloads.delete(101)
            a.downloads.plan(listOf(1))
            assertFalse(row(1)!!.removeWhenClosed)
            close()
            a.downloads.removePending()
            assertNotNull(a.downloads.bookFile(101))
        }

    @Test fun `remove finished books takes the finished ones only`() =
        runBlocking {
            prefer(AfterFinish.Keep)
            finish(1)
            finish(2)
            a.shelf.setStatus(2, ReadStatus.Reading, today = "2030-01-01") // being read again
            a.shelf.setStatus(3, ReadStatus.Reading)

            assertEquals(setOf(1L), a.downloads.finishedWorkIds())
            assertEquals(setOf(1L), a.downloads.observeFinishedWorkIds().first())
            val removal = a.downloads.removalOf(setOf(1))
            assertEquals(listOf(101L), removal.itemIds)
            assertEquals(size(1), removal.bytes)

            a.downloads.removeFinished()
            assertNull(row(1))
            assertNotNull(a.downloads.bookFile(102))
            assertNotNull(a.downloads.bookFile(103))
        }

    @Test fun `the sizes add up to what is on the disk`() =
        runBlocking {
            val rows = a.db.downloads().all(1, 7)
            assertEquals((1L..3L).sumOf { size(it) }, rows.sumOf { it.bytes })
            assertEquals(a.downloads.usedBytes(), rows.sumOf { it.bytes })
            assertEquals((1L..3L).sumOf { size(it) }, a.downloads.removalOf(setOf(1, 2, 3)).bytes)
        }

    @Test fun `removing all leaves what is open until it is closed`() =
        runBlocking {
            val close = a.openBooks.hold(102)
            a.downloads.deleteAll()
            assertEquals(
                listOf(102L),
                a.db
                    .downloads()
                    .all(1, 7)
                    .map { it.itemId },
            )
            assertTrue(files(2).exists())
            close()
            a.downloads.removePending()
            assertTrue(
                a.db
                    .downloads()
                    .all(1, 7)
                    .isEmpty(),
            )
        }

    @Test fun `the list sorts by last opened, size or title, with what is on its way first`() {
        fun row(
            id: Long,
            title: String,
            bytes: Long,
            state: String = DownloadState.COMPLETE,
            completedAt: Long = 0,
            openedAt: Long = 0,
            queuePos: Int = 0,
        ) = DownloadEntity(
            1,
            7,
            id,
            id,
            "epub",
            title,
            null,
            null,
            state,
            bytes,
            bytes,
            0,
            null,
            1,
            completedAt,
            5,
            queuePos,
            "work",
            openedAt,
        )

        val items =
            listOf(
                row(1, "banana", 30, completedAt = 100),
                row(2, "Apple", 10, completedAt = 50, openedAt = 500),
                row(3, "cherry", 20, completedAt = 200),
                row(4, "Zed", 0, DownloadState.FAILED),
                row(5, "Second", 0, DownloadState.QUEUED, queuePos = 1),
                row(6, "First", 5, DownloadState.RUNNING, queuePos = 0),
            )

        fun order(sort: DownloadSort) = orderDownloads(items, sort).map { it.itemId }
        assertEquals(listOf(6L, 5L, 4L, 2L, 3L, 1L), order(DownloadSort.LastOpened))
        assertEquals(listOf(6L, 5L, 4L, 1L, 3L, 2L), order(DownloadSort.Size))
        assertEquals(listOf(6L, 5L, 4L, 2L, 1L, 3L), order(DownloadSort.Title))
    }
}
