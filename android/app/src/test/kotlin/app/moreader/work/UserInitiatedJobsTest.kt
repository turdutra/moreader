package app.moreader.work

import android.app.job.JobInfo
import android.app.job.JobScheduler
import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import androidx.test.core.app.ApplicationProvider
import androidx.work.Configuration
import androidx.work.WorkManager
import androidx.work.testing.SynchronousExecutor
import androidx.work.testing.WorkManagerTestInitHelper
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadRunner
import app.moreader.data.download.DownloadSettings
import app.moreader.support.AccountFixture
import app.moreader.support.FakeBooks
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** When a request becomes a user-initiated data transfer job, what that job asks of the system, and the manifest. */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class, sdk = [34]) // the first Android with user-initiated jobs
class UserInitiatedJobsTest {
    @get:Rule val folder = TemporaryFolder()
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val fake = FakeServer()
    private val books = FakeBooks(fake)
    private lateinit var a: AccountFixture
    private var visible = true

    private val system get() = context.getSystemService(JobScheduler::class.java)
    private val service = ComponentName(context, TransferJobService::class.java)

    private fun ours() = system.allPendingJobs.filter { it.service == service }

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        books.add(1, 2, 3)
        WorkManagerTestInitHelper.initializeTestWorkManager(context, Configuration.Builder().setExecutor(SynchronousExecutor()).build())
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private fun downloads(sdk: Int = 34): DownloadManager {
        val jobs = UserInitiatedJobs(context, appVisible = { visible }, sdk = sdk)
        return DownloadManager(
            folder.newFolder(),
            a.db,
            a.api,
            a.fetcher,
            1,
            7,
            SystemDownloadScheduler(WorkDownloadScheduler(context), jobs),
            { DownloadSettings() },
            {},
            { Long.MAX_VALUE / 2 },
            { a.now },
        )
    }

    private fun workJobs(item: Long) =
        WorkManager
            .getInstance(context)
            .getWorkInfosForUniqueWork(WorkDownloadScheduler.name(1, 7, item))
            .get()
            .filter { !it.state.isFinished }

    private suspend fun queueAll(manager: DownloadManager) = manager.enqueue(manager.plan(listOf(1, 2, 3)))

    private suspend fun runners() = a.db
        .downloads()
        .all(1, 7)
        .map { it.runner }

    @Test fun `on Android 14 with the app on screen the request is one user-initiated job`() =
        runBlocking {
            queueAll(downloads())
            val job = ours().single()
            assertTrue(job.isUserInitiated)
            assertTrue(job.isPersisted)
            assertTrue(job.isRequireStorageNotLow)
            // Any network, also a VPN: the Wi-Fi rule is checked when it runs.
            assertEquals(JobInfo.NETWORK_TYPE_ANY, job.networkType)
            assertEquals(3L * FakeBooks.SIZE, job.estimatedNetworkDownloadBytes)
            assertEquals(
                a.db
                    .downloads()
                    .get(1, 7, 101)!!
                    .batchId,
                UserInitiatedJobs.specOf(job.extras)!!.batchId,
            )
            assertEquals(List(3) { DownloadRunner.JOB }, runners())
            assertTrue((101L..103L).all { workJobs(it).isEmpty() })
        }

    @Test fun `with the app not on screen it is WorkManager, two jobs at first`() =
        runBlocking {
            visible = false
            queueAll(downloads())
            assertTrue(ours().isEmpty())
            assertEquals(listOf(1, 1, 0), (101L..103L).map { workJobs(it).size })
        }

    @Test fun `below Android 14 it is WorkManager`() =
        runBlocking {
            queueAll(downloads(sdk = 33))
            assertTrue(ours().isEmpty())
            assertEquals(listOf(1, 1, 0), (101L..103L).map { workJobs(it).size })
        }

    @Test fun `a job the system refuses falls back to WorkManager`() =
        runBlocking {
            shadowOf(system).failOnJob(UserInitiatedJobs.jobId(a.now))
            queueAll(downloads())
            assertTrue(ours().isEmpty())
            assertEquals(listOf(DownloadRunner.WORK, DownloadRunner.WORK, DownloadRunner.HELD), runners())
        }

    @Test fun `a restart leaves a job that survived, and takes over when it is gone`() =
        runBlocking {
            val manager = downloads()
            queueAll(manager)
            manager.repair()
            assertEquals(1, ours().size)
            assertTrue((101L..103L).all { workJobs(it).isEmpty() })

            system.cancel(ours().single().id)
            manager.repair()
            assertEquals(listOf(1, 1, 0), (101L..103L).map { workJobs(it).size })
        }

    @Test fun `removing everything cancels the job`() =
        runBlocking {
            val manager = downloads()
            queueAll(manager)
            manager.deleteAll()
            assertTrue(ours().isEmpty())
            queueAll(manager)
            SystemDownloadScheduler(WorkDownloadScheduler(context), UserInitiatedJobs(context, { true }, 34)).cancelAll()
            assertTrue(ours().isEmpty())
        }

    @Test fun `two requests whose ids fall together get a job each, and are told apart`() {
        val jobs = UserInitiatedJobs(context, appVisible = { true }, sdk = 34)
        val first = 5L
        val second = first + 0x1_0000
        assertTrue(jobs.schedule(BatchSpec(1, 7, first), 10))
        assertFalse(jobs.isPending(second))
        jobs.cancel(second)
        assertTrue("another request's job is not cancelled", jobs.isPending(first))

        assertTrue(jobs.schedule(BatchSpec(1, 7, second), 10))
        assertEquals(2, ours().size)
        jobs.cancel(first)
        assertFalse(jobs.isPending(first))
        assertTrue(jobs.isPending(second))
        // asked for again, the same job is replaced
        assertTrue(jobs.schedule(BatchSpec(1, 7, second), 10))
        assertEquals(1, ours().size)
    }

    @Test fun `extras that are not ours start nothing`() {
        assertNull(UserInitiatedJobs.specOf(android.os.PersistableBundle()))
    }

    @Test fun `the manifest declares the permission and a service only the system can bind`() {
        val manager = context.packageManager
        val requested = manager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS).requestedPermissions!!
        assertTrue("android.permission.RUN_USER_INITIATED_JOBS" in requested)
        assertTrue("android.permission.RECEIVE_BOOT_COMPLETED" in requested)
        val info = manager.getServiceInfo(service, 0)
        assertEquals("android.permission.BIND_JOB_SERVICE", info.permission)
        assertFalse(info.exported)
    }
}
