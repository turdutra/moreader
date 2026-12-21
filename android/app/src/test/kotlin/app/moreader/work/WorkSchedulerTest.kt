package app.moreader.work

import android.annotation.SuppressLint
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.work.Configuration
import androidx.work.Constraints
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.WorkInfo
import androidx.work.WorkManager
import androidx.work.impl.WorkManagerImpl
import androidx.work.testing.SynchronousExecutor
import androidx.work.testing.WorkManagerTestInitHelper
import app.moreader.support.PlainTestApplication
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What the WorkManager jobs ask for: one job per item, expedited when tapped, a re-check for Wi-Fi, sync needs a network. */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class) // no AppContainer: its background work would outlive the test
class WorkSchedulerTest {
    private val context: Context = ApplicationProvider.getApplicationContext()

    @Before fun setUp() {
        WorkManagerTestInitHelper.initializeTestWorkManager(
            context,
            Configuration.Builder().setExecutor(SynchronousExecutor()).build(),
        )
    }

    private fun infos(name: String) = WorkManager.getInstance(context).getWorkInfosForUniqueWork(name).get()

    @Test fun `a download is one unique job that asks only for a connected network`() {
        val scheduler = WorkDownloadScheduler(context)
        scheduler.schedule(1, 7, 20)
        val job = infos(WorkDownloadScheduler.name(1, 7, 20)).single()
        // Not UNMETERED: Tailscale is a VPN and counts as metered. The worker decides (NetworkPolicyTest).
        assertEquals(NetworkType.CONNECTED, job.constraints.requiredNetworkType)
        assertTrue(job.constraints.requiresStorageNotLow())
        assertEquals(WorkInfo.State.ENQUEUED, job.state)
    }

    @SuppressLint("RestrictedApi") // WorkInfo does not say whether a job is expedited
    @Test
    fun `only what the user just tapped is expedited`() {
        val scheduler = WorkDownloadScheduler(context)
        scheduler.schedule(1, 7, 20, expedited = true)
        scheduler.schedule(1, 7, 21)
        val specs = (WorkManager.getInstance(context) as WorkManagerImpl).workDatabase.workSpecDao()

        fun spec(item: Long) = specs.getWorkSpec(infos(WorkDownloadScheduler.name(1, 7, item)).single().id.toString())!!
        assertTrue(spec(20).expedited)
        assertEquals(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST, spec(20).outOfQuotaPolicy)
        assertFalse(spec(21).expedited)
    }

    @Test fun `a missing job, or one of an earlier version waiting for unmetered, needs scheduling`() =
        runBlocking {
            val scheduler = WorkDownloadScheduler(context)
            assertFalse(scheduler.isScheduled(1, 7, 20))
            val old =
                OneTimeWorkRequestBuilder<DownloadWorker>()
                    .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.UNMETERED).build())
                    .build()
            WorkManager
                .getInstance(context)
                .enqueueUniqueWork(WorkDownloadScheduler.name(1, 7, 20), ExistingWorkPolicy.REPLACE, old)
            assertFalse(scheduler.isScheduled(1, 7, 20))
            scheduler.schedule(1, 7, 20)
            assertTrue(scheduler.isScheduled(1, 7, 20))
        }

    @Test fun `waiting for Wi-Fi is one periodic re-check, cancelled with the downloads`() {
        DownloadWaitWorker.arm(context)
        DownloadWaitWorker.arm(context)
        val job = infos(DownloadWaitWorker.NAME).single()
        assertEquals(NetworkType.CONNECTED, job.constraints.requiredNetworkType)
        assertEquals(15 * 60 * 1000L, job.periodicityInfo!!.repeatIntervalMillis)
        WorkDownloadScheduler(context).cancelAll()
        assertTrue(infos(DownloadWaitWorker.NAME).all { it.state == WorkInfo.State.CANCELLED })
    }

    @Test fun `cancelling a download and cancelling all`() {
        val scheduler = WorkDownloadScheduler(context)
        scheduler.schedule(1, 7, 20)
        scheduler.schedule(1, 7, 21)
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
