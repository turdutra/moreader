package app.moreader.work

import android.annotation.SuppressLint
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Build
import android.os.PersistableBundle
import android.util.Log
import androidx.annotation.RequiresApi
import app.moreader.data.download.DownloadScheduler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import java.util.concurrent.TimeUnit

/**
 * User-initiated data transfer (UIDT) jobs for requests of several items, Android 14+ (ADR 0015, amendment 2). Such a
 * job is not held to the dataSync foreground-service time limit or the job quotas. WorkManager does not offer them,
 * so this is plain [JobScheduler]; the transfer itself is [BatchTransfer].
 */
class UserInitiatedJobs(
    private val context: Context,
    /** Only an app the user is looking at may ask for such a job. */
    private val appVisible: () -> Boolean,
    private val sdk: Int = Build.VERSION.SDK_INT,
) {
    private val scheduler get() = context.getSystemService(JobScheduler::class.java)
    private val component get() = ComponentName(context, TransferJobService::class.java)

    /** Asks for the job of [spec]; false when this system or this moment does not allow one. */
    fun schedule(
        spec: BatchSpec,
        bytes: Long,
    ): Boolean {
        if (sdk < Build.VERSION_CODES.UPSIDE_DOWN_CAKE || Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return false
        if (!appVisible()) return false
        return try {
            // Asked for again, the job of this request is replaced; another request never is.
            val id = jobOf(spec.batchId)?.id ?: freeId(spec.batchId)
            scheduler.schedule(info(id, spec, bytes)) == JobScheduler.RESULT_SUCCESS
        } catch (e: RuntimeException) {
            // Refused (no permission, too many jobs, a manufacturer's rule): WorkManager takes over.
            Log.w(TAG, "No user-initiated job, using WorkManager", e)
            false
        }
    }

    @SuppressLint("SpecifyJobSchedulerIdRange") // see JOB_ID_BASE
    @RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
    private fun info(
        id: Int,
        spec: BatchSpec,
        bytes: Long,
    ): JobInfo {
        val extras =
            PersistableBundle().apply {
                putLong(KEY_SERVER, spec.serverId)
                putLong(KEY_USER, spec.userId)
                putLong(KEY_BATCH, spec.batchId)
            }
        return JobInfo
            .Builder(id, component)
            .setUserInitiated(true)
            // Not "unmetered": behind a VPN it may never be met. NetworkPolicy decides when the job runs.
            .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
            .setEstimatedNetworkBytes(bytes.coerceAtLeast(1), 0)
            .setRequiresStorageNotLow(true)
            .setBackoffCriteria(TimeUnit.SECONDS.toMillis(30), JobInfo.BACKOFF_POLICY_EXPONENTIAL)
            // Comes back after a reboot.
            .setPersisted(true)
            .setExtras(extras)
            .build()
    }

    private fun ours() = scheduler?.allPendingJobs.orEmpty().filter { it.service == component }

    /** The job of [batchId], waiting or running. Ids are shared by many batches: the extras say whose it is. */
    private fun jobOf(batchId: Long): JobInfo? = ours().firstOrNull { it.extras.getLong(KEY_BATCH) == batchId }

    private fun freeId(batchId: Long): Int {
        val taken = scheduler
            ?.allPendingJobs
            .orEmpty()
            .map { it.id }
            .toSet()
        var id = jobId(batchId)
        while (id in taken) id = jobId((id - JOB_ID_BASE + 1).toLong())
        return id
    }

    /** Whether the job of [batchId] is there, waiting or running. */
    fun isPending(batchId: Long): Boolean = jobOf(batchId) != null

    fun cancel(batchId: Long) {
        jobOf(batchId)?.let { scheduler?.cancel(it.id) }
    }

    fun cancelAll() {
        for (job in ours()) scheduler?.cancel(job.id)
    }

    companion object {
        private const val TAG = "moreader.download"
        private const val KEY_SERVER = "server"
        private const val KEY_USER = "user"
        private const val KEY_BATCH = "batch"

        /**
         * A range of its own. These jobs exist from Android 14 only, where WorkManager keeps its jobs in a namespace
         * (and below that it counts its ids up from 0): they cannot collide.
         */
        private const val JOB_ID_BASE = 0x4D52_0000
        private const val JOB_ID_SPAN = 0x1_0000

        /** The id a batch's job gets when it is free. */
        fun jobId(batchId: Long): Int = JOB_ID_BASE + (batchId.mod(JOB_ID_SPAN))

        fun specOf(extras: PersistableBundle): BatchSpec? {
            if (!extras.containsKey(KEY_SERVER) || !extras.containsKey(KEY_USER) || !extras.containsKey(KEY_BATCH)) return null
            return BatchSpec(extras.getLong(KEY_SERVER), extras.getLong(KEY_USER), extras.getLong(KEY_BATCH))
        }
    }
}

/** The app's scheduler: WorkManager per item, and a user-initiated job for a whole request where one is possible. */
class SystemDownloadScheduler(
    private val work: DownloadScheduler,
    private val jobs: UserInitiatedJobs,
) : DownloadScheduler by work {
    override fun scheduleBatch(
        serverId: Long,
        userId: Long,
        batchId: Long,
        bytes: Long,
    ): Boolean = jobs.schedule(BatchSpec(serverId, userId, batchId), bytes)

    override fun isBatchScheduled(batchId: Long): Boolean = jobs.isPending(batchId)

    override fun cancelBatch(batchId: Long) = jobs.cancel(batchId)

    override fun cancelAll() {
        work.cancelAll()
        jobs.cancelAll()
    }
}

/** The system's side of a transfer job; what it does is in [TransferJobs]. */
@SuppressLint("SpecifyJobSchedulerIdRange") // see UserInitiatedJobs.JOB_ID_BASE
class TransferJobService : JobService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val transfers by lazy {
        TransferJobs(AppDownloadEnvironment(applicationContext), DownloadNotifications(applicationContext), scope)
    }

    override fun onStartJob(params: JobParameters): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return false
        val spec = UserInitiatedJobs.specOf(params.extras) ?: return false
        transfers.start(
            params.jobId,
            spec,
            notify = { setNotification(params, params.jobId, it, JOB_END_NOTIFICATION_POLICY_REMOVE) },
            finished = { again -> jobFinished(params, again) },
        )
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) Log.i("moreader.download", "Transfer job stopped, reason ${params.stopReason}")
        transfers.stop(params.jobId)
        // Run it again (ignored when the user stopped it; the next start of the app picks the items up then).
        return true
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }
}
