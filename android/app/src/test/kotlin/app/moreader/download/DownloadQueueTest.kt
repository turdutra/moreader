package app.moreader.download

import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.DownloadPlan
import app.moreader.data.download.DownloadState
import app.moreader.data.download.PlannedItem
import app.moreader.data.model.ItemKind
import app.moreader.data.net.NetworkPolicy
import app.moreader.support.AccountFixture
import app.moreader.support.FakeNetworks
import app.moreader.support.FakeNetworks.Companion.CELLULAR
import app.moreader.support.FakeNetworks.Companion.VPN_OVER_WIFI
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Which jobs are started, when, and how urgently. */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class) // no AppContainer: its background work would outlive the test
class DownloadQueueTest {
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

    private fun item(id: Long) = PlannedItem(id, id, ItemKind.Epub, "Book $id", null, null, 1000)

    private suspend fun row(id: Long): DownloadEntity = a.db.downloads().get(1, 7, id)!!

    private suspend fun queue(vararg ids: Long) {
        a.downloads.enqueue(DownloadPlan(ids.map(::item)))
    }

    @Test fun `the first item of a tap is expedited, the rest of a batch are not, and retry is a tap again`() =
        runBlocking {
            queue(1, 2, 3)
            assertEquals("two at a time: the third waits", listOf(true, false), a.scheduler.expedited)
            a.downloads.retry(3)
            assertEquals(true, a.scheduler.expedited.last())
        }

    @Test fun `what waits for Wi-Fi starts when the network allows, and not before`() =
        runBlocking {
            queue(1, 2)
            a.downloads.markWaitingForWifi(1)
            a.scheduler.scheduled.clear()
            val networks = FakeNetworks(CELLULAR)

            assertEquals(1, a.downloads.resumeWaiting(NetworkPolicy(networks)))
            assertEquals(emptyList<Long>(), a.scheduler.scheduled.map { it.third })
            assertEquals(DownloadState.WAITING_FOR_WIFI, row(1).error)

            networks.current = VPN_OVER_WIFI
            assertEquals(0, a.downloads.resumeWaiting(NetworkPolicy(networks)))
            assertEquals("only the one that waited", listOf(1L), a.scheduler.scheduled.map { it.third })
            assertNull(row(1).error)
        }

    @Test fun `changing the Wi-Fi rule starts everything unfinished again`() =
        runBlocking {
            queue(1, 2)
            a.downloads.markWaitingForWifi(1)
            a.scheduler.scheduled.clear()
            a.downloads.rescheduleWaiting()
            assertEquals(
                setOf(1L, 2L),
                a.scheduler.scheduled
                    .map { it.third }
                    .toSet(),
            )
            assertNull(row(1).error)
        }

    @Test fun `sign-in schedules only the queued downloads that have no job`() =
        runBlocking {
            queue(1, 2)
            a.scheduler.scheduled.clear()
            a.scheduler.lost += 2L
            a.downloads.repair()
            assertEquals(listOf(2L), a.scheduler.scheduled.map { it.third })
        }
}
