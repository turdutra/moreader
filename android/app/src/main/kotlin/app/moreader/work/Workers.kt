package app.moreader.work

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.Data
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.moreader.MoreaderApplication
import app.moreader.R
import app.moreader.data.download.DownloadScheduler
import app.moreader.data.download.RunResult
import app.moreader.data.sync.SyncResult
import kotlinx.coroutines.CancellationException
import java.util.concurrent.TimeUnit

/**
 * The WorkManager side of phase 7 (ADR 0015): one job per downloaded item ([DownloadWorker]) and the periodic and
 * connectivity-triggered sync ([SyncWorker]). Both run the same code as the app does in the foreground
 * ([app.moreader.data.download.DownloadManager.run], [app.moreader.data.sync.SyncRepository.sync]); a job only
 * finds the signed-in account of the app container, and does nothing when it is another one than the job was
 * queued for (another user on the same device must not continue someone else's download).
 */
class WorkDownloadScheduler(
    private val context: Context,
) : DownloadScheduler {
    private val manager get() = WorkManager.getInstance(context)

    override fun schedule(
        serverId: Long,
        userId: Long,
        itemId: Long,
        wifiOnly: Boolean,
    ) {
        val request =
            OneTimeWorkRequestBuilder<DownloadWorker>()
                .setInputData(
                    Data
                        .Builder()
                        .putLong(KEY_SERVER, serverId)
                        .putLong(KEY_USER, userId)
                        .putLong(KEY_ITEM, itemId)
                        .build(),
                ).setConstraints(
                    Constraints
                        .Builder()
                        .setRequiredNetworkType(if (wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED)
                        .setRequiresStorageNotLow(true)
                        .build(),
                ).setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
                .addTag(TAG_DOWNLOAD)
                .build()
        // REPLACE: a changed Wi-Fi rule applies to a job that is waiting; the bytes already on disk are continued.
        manager.enqueueUniqueWork(name(serverId, userId, itemId), ExistingWorkPolicy.REPLACE, request)
    }

    override fun cancel(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ) {
        manager.cancelUniqueWork(name(serverId, userId, itemId))
    }

    override fun cancelAll() {
        manager.cancelAllWorkByTag(TAG_DOWNLOAD)
    }

    companion object {
        const val TAG_DOWNLOAD = "download"
        const val KEY_SERVER = "server"
        const val KEY_USER = "user"
        const val KEY_ITEM = "item"

        fun name(
            serverId: Long,
            userId: Long,
            itemId: Long,
        ) = "download-$serverId-$userId-$itemId"
    }
}

/** Downloads one item in the background with a progress notification. */
class DownloadWorker(
    context: Context,
    params: WorkerParameters,
) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val server = inputData.getLong(WorkDownloadScheduler.KEY_SERVER, -1)
        val user = inputData.getLong(WorkDownloadScheduler.KEY_USER, -1)
        val item = inputData.getLong(WorkDownloadScheduler.KEY_ITEM, -1)
        val container = (applicationContext as MoreaderApplication).container
        val account = container.awaitAccount() ?: return Result.failure() // signed out: nothing to download for
        if (account.session.serverId != server || account.session.user.id != user) return Result.failure()
        val title = account.downloads.titleOf(item) ?: return Result.success()
        val notifications = DownloadNotifications(applicationContext)
        var foreground = true

        suspend fun show(
            bytes: Long,
            total: Long,
        ) {
            if (!foreground) return
            try {
                setForeground(notifications.info(item.toInt(), title, bytes, total))
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // Not allowed to start a foreground service right now (Android 12+ background limits): download without one.
                foreground = false
            }
        }
        show(0, 0)
        return when (val result = account.downloads.run(item, onProgress = ::show)) {
            RunResult.Complete, RunResult.AccessLost, RunResult.Gone -> Result.success()
            is RunResult.Retry -> if (runAttemptCount >= MAX_ATTEMPTS) Result.failure() else Result.retry()
            is RunResult.Failed -> Result.failure()
        }
    }

    private companion object {
        const val MAX_ATTEMPTS = 8
    }
}

/** The progress notification of a running download (channel "Downloads", low importance, no sound). */
class DownloadNotifications(
    private val context: Context,
) {
    fun info(
        id: Int,
        title: String,
        bytes: Long,
        total: Long,
    ): ForegroundInfo {
        ensureChannel()
        val builder =
            NotificationCompat
                .Builder(context, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_sys_download)
                .setContentTitle(context.getString(R.string.download_notification_title, title))
                .setOnlyAlertOnce(true)
                .setOngoing(true)
                .setProgress(if (total > 0) 100 else 0, if (total > 0) (bytes * 100 / total).toInt().coerceIn(0, 100) else 0, total <= 0)
        val notification = builder.build()
        return if (Build.VERSION.SDK_INT >= 29) {
            ForegroundInfo(NOTIFICATION_BASE + id, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            ForegroundInfo(NOTIFICATION_BASE + id, notification)
        }
    }

    private fun ensureChannel() {
        if (Build.VERSION.SDK_INT < 26) return
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (manager.getNotificationChannel(CHANNEL) == null) {
            manager.createNotificationChannel(
                NotificationChannel(CHANNEL, context.getString(R.string.download_channel), NotificationManager.IMPORTANCE_LOW),
            )
        }
    }

    private companion object {
        const val CHANNEL = "downloads"
        const val NOTIFICATION_BASE = 7_000
    }
}

/** Pulls the server's changes (ADR 0015) when the app is not running: periodically, and once the network is back. */
class SyncWorker(
    context: Context,
    params: WorkerParameters,
) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val container = (applicationContext as MoreaderApplication).container
        val account = container.awaitAccount() ?: return Result.success()
        return when (account.sync.sync()) {
            is SyncResult.Done -> Result.success()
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
