package app.moreader.work

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.moreader.MoreaderApplication
import app.moreader.data.sync.SyncResult
import java.util.concurrent.TimeUnit

/** Pulls the server's changes (ADR 0015) when the app is not running: periodically, and once the network is back. */
class SyncWorker(
    context: Context,
    params: WorkerParameters,
) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val container = (applicationContext as MoreaderApplication).container
        container.awaitAccount() ?: return Result.success()
        // The process this job started syncs as it starts: that round is this one.
        return when (container.syncSoon()) {
            is SyncResult.Done, null -> Result.success()
            SyncResult.Offline -> Result.retry()
            is SyncResult.Failed -> Result.success() // the next period tries again
        }
    }
}

object SyncScheduler {
    private const val PERIODIC = "sync-periodic"
    private const val ONCE = "sync-once"
    private val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

    /** Every few hours while signed in (WorkManager's minimum is 15 minutes; battery matters more than speed here). */
    fun periodic(context: Context) {
        val request = PeriodicWorkRequestBuilder<SyncWorker>(PERIOD_HOURS, TimeUnit.HOURS).setConstraints(online).build()
        WorkManager.getInstance(context).enqueueUniquePeriodicWork(PERIODIC, ExistingPeriodicWorkPolicy.KEEP, request)
    }

    /** One sync as soon as there is a network (also when the process is gone by then). */
    fun onceWhenOnline(context: Context) {
        val request = OneTimeWorkRequestBuilder<SyncWorker>().setConstraints(online).build()
        WorkManager.getInstance(context).enqueueUniqueWork(ONCE, ExistingWorkPolicy.KEEP, request)
    }

    fun cancelAll(context: Context) {
        val manager = WorkManager.getInstance(context)
        manager.cancelUniqueWork(PERIODIC)
        manager.cancelUniqueWork(ONCE)
    }

    private const val PERIOD_HOURS = 3L
}
