package app.moreader.work

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.work.Configuration
import androidx.work.NetworkType
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.testing.SynchronousExecutor
import androidx.work.testing.WorkManagerTestInitHelper
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** What the WorkManager jobs ask for: a download waits for Wi-Fi when the user said so, one job per item, sync needs a network. */
@RunWith(RobolectricTestRunner::class)
class WorkSchedulerTest {
    private val context: Context = ApplicationProvider.getApplicationContext()

    @Before fun setUp() {
        WorkManagerTestInitHelper.initializeTestWorkManager(
            context,
            Configuration.Builder().setExecutor(SynchronousExecutor()).build(),
        )
    }

    private fun infos(name: String) = WorkManager.getInstance(context).getWorkInfosForUniqueWork(name).get()

    @Test fun `a download is one unique job that waits for an unmetered network when Wi-Fi only is on`() {
        val scheduler = WorkDownloadScheduler(context)
        scheduler.schedule(1, 7, 20, wifiOnly = true)
        val job = infos(WorkDownloadScheduler.name(1, 7, 20)).single()
        assertEquals(NetworkType.UNMETERED, job.constraints.requiredNetworkType)
        assertTrue(job.constraints.requiresStorageNotLow())
        assertEquals(WorkInfo.State.ENQUEUED, job.state)
    }

    @Test fun `turning Wi-Fi only off replaces the waiting job with one that needs any network`() {
        val scheduler = WorkDownloadScheduler(context)
        scheduler.schedule(1, 7, 20, wifiOnly = true)
        scheduler.schedule(1, 7, 20, wifiOnly = false)
        val all = infos(WorkDownloadScheduler.name(1, 7, 20))
        val live = all.filter { it.state == WorkInfo.State.ENQUEUED }
        assertEquals(1, live.size)
        assertEquals(NetworkType.CONNECTED, live.single().constraints.requiredNetworkType)
    }

    @Test fun `cancelling a download and cancelling all`() {
        val scheduler = WorkDownloadScheduler(context)
        scheduler.schedule(1, 7, 20, true)
        scheduler.schedule(1, 7, 21, true)
        scheduler.cancel(1, 7, 20)
        assertEquals(WorkInfo.State.CANCELLED, infos(WorkDownloadScheduler.name(1, 7, 20)).single().state)
        scheduler.cancelAll()
        assertEquals(WorkInfo.State.CANCELLED, infos(WorkDownloadScheduler.name(1, 7, 21)).single().state)
    }

    @Test fun `the periodic sync is one job that needs a network, and signing out cancels it`() {
        SyncScheduler.periodic(context)
        SyncScheduler.periodic(context) // a second sign-in does not stack another
        SyncScheduler.onceWhenOnline(context)
        val periodic = infos("sync-periodic").single()
        assertEquals(NetworkType.CONNECTED, periodic.constraints.requiredNetworkType)
        assertEquals(WorkInfo.State.ENQUEUED, periodic.state)
        assertEquals(NetworkType.CONNECTED, infos("sync-once").single().constraints.requiredNetworkType)

        SyncScheduler.cancelAll(context)
        assertTrue(infos("sync-periodic").all { it.state == WorkInfo.State.CANCELLED })
        assertTrue(infos("sync-once").all { it.state == WorkInfo.State.CANCELLED })
    }
}
