package app.moreader.journal

import app.moreader.data.journal.FinishForm
import app.moreader.data.journal.FinishMode
import app.moreader.data.sync.OutboxKinds
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.time.LocalDate
import java.time.YearMonth

/** The dates set on a Journal card, written at once and queued, also offline. */
@Config(application = PlainTestApplication::class)
@RunWith(RobolectricTestRunner::class)
class FinishDatesTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private val day = LocalDate.of(2026, 11, 20)

    private fun form(
        mode: FinishMode,
        started: LocalDate? = null,
    ) = FinishForm(mode, day, YearMonth.of(2026, 3), started)

    private suspend fun reads() = a.db.personal().readsOf(a.serverId, 5)

    private suspend fun queued() = a.db.outbox().all(a.serverId, a.userId)

    @Test fun `a day for a review without a read makes the read and keeps the review`() =
        runBlocking {
            a.shelf.saveReview(5, 8, "Good")

            a.shelf.setReadDates(5, null, form(FinishMode.Day, started = LocalDate.of(2026, 11, 1)))

            val read = reads().single()
            assertEquals("finished", read.status)
            assertEquals("2026-11-20", read.finishedOn)
            assertEquals("2026-11-01", read.startedOn)
            assertNull(read.datePrecision)
            assertEquals(
                "Good",
                a.db
                    .personal()
                    .review(a.serverId, 5)!!
                    .body,
            )
            assertEquals(
                listOf(OutboxKinds.REVIEW_PUT, OutboxKinds.JOURNAL_REVIEW, OutboxKinds.READ_UPDATE),
                queued().map { it.kind },
            )
        }

    @Test fun `changing a date keeps the status, and not remembering clears both`() =
        runBlocking {
            a.shelf.saveReview(5, 8, "")
            a.shelf.setReadDates(5, null, form(FinishMode.Month))
            val id = reads().single().id
            assertEquals("2026-03-01", reads().single().finishedOn)
            assertEquals("month", reads().single().datePrecision)

            a.shelf.setReadDates(5, id, form(FinishMode.Unknown, started = day))

            val read = reads().single()
            assertEquals("finished", read.status)
            assertNull(read.finishedOn)
            assertNull(read.startedOn)
            assertEquals("unknown", read.datePrecision)
            assertTrue(queued().last().payloadJson.contains(""""date_precision":"unknown""""))
        }

    @Test fun `a start after the end is noticed, by month for a month`() {
        assertTrue(form(FinishMode.Day, started = day.plusDays(1)).startsAfterEnd)
        assertTrue(!form(FinishMode.Month, started = LocalDate.of(2026, 3, 31)).startsAfterEnd)
        assertTrue(form(FinishMode.Month, started = LocalDate.of(2026, 4, 1)).startsAfterEnd)
    }
}
