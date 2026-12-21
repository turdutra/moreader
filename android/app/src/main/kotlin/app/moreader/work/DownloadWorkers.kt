package app.moreader.work

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.content.pm.ServiceInfo
import android.os.Build
import android.util.Log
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
import androidx.work.OutOfQuotaPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.moreader.MoreaderApplication
import app.moreader.R
import app.moreader.data.download.DownloadManager
import app.moreader.data.download.DownloadScheduler
import app.moreader.data.download.RunResult
import app.moreader.data.net.NetworkPolicy
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.concurrent.TimeUnit

/**
 * The WorkManager side of downloads (ADR 0015 and its amendment): one job per downloaded item ([DownloadWorker]) and,
 * while a download waits for Wi-Fi, a periodic re-check ([DownloadWaitWorker]). A job asks only for a connected network;
 * whether "Wi-Fi only" allows it is decided when it runs ([NetworkPolicy]).
 */
class WorkDownloadScheduler(
    private val context: Context,
) : DownloadScheduler {
    private val manager get() = WorkManager.getInstance(context)

    override fun schedule(
        serverId: Long,
        userId: Long,
        itemId: Long,
        expedited: Boolean,
    ) {
        val builder =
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
                        .setRequiredNetworkType(NetworkType.CONNECTED)
                        .setRequiresStorageNotLow(true)
                        .build(),
                ).setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
                .addTag(TAG_DOWNLOAD)
        // What the user just tapped starts at once, as far as the system's quota for expedited jobs goes.
        if (expedited) builder.setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
        val name = name(serverId, userId, itemId)
        SharedPrefsFailures(context).clear(name)
        // REPLACE: a fresh job (no backoff left over); the bytes already on disk are continued.
        manager.enqueueUniqueWork(name, ExistingWorkPolicy.REPLACE, builder.build())
    }

    override suspend fun isScheduled(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ): Boolean =
        withContext(Dispatchers.IO) {
            manager
                .getWorkInfosForUniqueWork(name(serverId, userId, itemId))
                .get()
                // A job of an earlier version still waits for an unmetered network: behind a VPN it may never run.
                .any { !it.state.isFinished && it.constraints.requiredNetworkType != NetworkType.UNMETERED }
        }

    override fun cancel(
        serverId: Long,
        userId: Long,
        itemId: Long,
    ) {
        val name = name(serverId, userId, itemId)
        SharedPrefsFailures(context).clear(name)
        manager.cancelUniqueWork(name)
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

/**
 * Real failures of a download job (server down, broken transfer). WorkManager's `runAttemptCount` also counts runs that
 * only found no Wi-Fi and runs the system stopped (Android 15's dataSync timeout), which must not use up the attempts.
 */
interface FailureCounter {
    /** Counts one more and returns the number so far. */
    fun add(key: String): Int

    fun clear(key: String)
}

class SharedPrefsFailures(
    context: Context,
) : FailureCounter {
    private val prefs = context.getSharedPreferences("download_failures", Context.MODE_PRIVATE)

    override fun add(key: String): Int {
        val count = prefs.getInt(key, 0) + 1
        prefs.edit().putInt(key, count).apply()
        return count
    }

    override fun clear(key: String) {
        prefs.edit().remove(key).apply()
    }
}

/** What a download job needs from the app; tests give their own. */
interface DownloadEnvironment {
    /** The downloads of this account, or null when it is not the signed-in one. */
    suspend fun downloads(
        serverId: Long,
        userId: Long,
    ): DownloadManager?

    suspend fun wifiOnly(): Boolean

    val network: NetworkPolicy
    val foreground: ForegroundRules
    val failures: FailureCounter

    /** A download waits for Wi-Fi: make sure something looks again, also after this process is gone. */
    fun awaitWifi()
}

private class AppDownloadEnvironment(
    private val context: Context,
) : DownloadEnvironment {
    private val container get() = (context as MoreaderApplication).container

    override suspend fun downloads(
        serverId: Long,
        userId: Long,
    ): DownloadManager? =
        container
            .awaitAccount()
            ?.takeIf { it.session.serverId == serverId && it.session.user.id == userId }
            ?.downloads

    override suspend fun wifiOnly() = container.downloadSettings.current().wifiOnly

    override val network get() = container.networkPolicy
    override val foreground = ForegroundRules.of(context)
    override val failures = SharedPrefsFailures(context)

    override fun awaitWifi() = DownloadWaitWorker.arm(context)
}

/** Downloads one item in the background, with a progress notification when a foreground service is allowed. */
class DownloadWorker(
    context: Context,
    params: WorkerParameters,
    private val environment: DownloadEnvironment,
) : CoroutineWorker(context, params) {
    /** The constructor WorkManager calls. */
    constructor(context: Context, params: WorkerParameters) :
        this(context, params, AppDownloadEnvironment(context.applicationContext))

    private val serverId get() = inputData.getLong(WorkDownloadScheduler.KEY_SERVER, -1)
    private val userId get() = inputData.getLong(WorkDownloadScheduler.KEY_USER, -1)
    private val itemId get() = inputData.getLong(WorkDownloadScheduler.KEY_ITEM, -1)
    private val notifications = DownloadNotifications(context)

    /** Expedited work runs as a foreground service below Android 12: WorkManager asks for its notification first. */
    override suspend fun getForegroundInfo(): ForegroundInfo {
        val title = environment.downloads(serverId, userId)?.titleOf(itemId)
        return notifications.info(itemId.toInt(), title ?: applicationContext.getString(R.string.app_name), 0, 0)
    }

    override suspend fun doWork(): Result {
        // Signed out, or another account: nothing to download for.
        val downloads = environment.downloads(serverId, userId) ?: return Result.failure()
        val title = downloads.titleOf(itemId) ?: return Result.success()
        val key = WorkDownloadScheduler.name(serverId, userId, itemId)
        val wifiOnly = environment.wifiOnly()
        if (!environment.network.allows(wifiOnly)) return waitForWifi(downloads)
        val result =
            try {
                runWhileAllowed(downloads, title, wifiOnly)
            } catch (e: CancellationException) {
                // Stopped by the system (Android 15's dataSync time limit, the job quota, lost constraints) or by the
                // user. The row is queued again and the partial file stays; WorkManager runs a stopped job again, and
                // it continues with a Range request.
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) Log.i(TAG, "Download $itemId stopped, reason $stopReason")
                throw e
            }
        return when (result) {
            null -> {
                waitForWifi(downloads)
            }

            RunResult.Complete, RunResult.AccessLost, RunResult.Gone -> {
                environment.failures.clear(key)
                Result.success()
            }

            is RunResult.Retry -> {
                when {
                    // The transfer broke because Wi-Fi went away: that is waiting, not failing.
                    !environment.network.allows(wifiOnly) -> {
                        waitForWifi(downloads)
                    }

                    environment.failures.add(key) >= MAX_FAILURES -> {
                        environment.failures.clear(key)
                        Result.failure()
                    }

                    else -> {
                        Result.retry()
                    }
                }
            }

            is RunResult.Failed -> {
                environment.failures.clear(key)
                Result.failure()
            }
        }
    }

    /** Runs the download and cancels it when the network stops being allowed (null then). */
    private suspend fun runWhileAllowed(
        downloads: DownloadManager,
        title: String,
        wifiOnly: Boolean,
    ): RunResult? =
        coroutineScope {
            var blocked = false
            val foreground = ForegroundPromoter(environment.foreground) { setForeground(it) }

            suspend fun show(
                bytes: Long,
                total: Long,
            ) = foreground.show { notifications.info(itemId.toInt(), title, bytes, total) }
            val download =
                async {
                    show(0, 0)
                    downloads.run(itemId) { bytes, total ->
                        // The VPN can move to mobile data without breaking the connection: look while bytes arrive.
                        if (!environment.network.allows(wifiOnly)) {
                            blocked = true
                            throw CancellationException("Wi-Fi only")
                        }
                        show(bytes, total)
                    }
                }
            val watcher =
                if (wifiOnly) {
                    launch {
                        environment.network.changes().collect {
                            if (!environment.network.allows(true)) {
                                blocked = true
                                download.cancel()
                            }
                        }
                    }
                } else {
                    null
                }
            try {
                download.await()
            } catch (e: CancellationException) {
                if (!blocked) throw e
                null
            } finally {
                watcher?.cancel()
            }
        }

    private suspend fun waitForWifi(downloads: DownloadManager): Result {
        downloads.markWaitingForWifi(itemId)
        environment.awaitWifi()
        return Result.retry()
    }

    private companion object {
        const val TAG = "moreader.download"
        const val MAX_FAILURES = 8
    }
}

/**
 * Looks every 15 minutes (WorkManager's minimum) whether the downloads waiting for Wi-Fi may start, and cancels itself
 * when none waits. While the app process lives a network callback does the same at once; the download jobs' own backoff
 * grows to hours, too slow on its own.
 */
class DownloadWaitWorker(
    context: Context,
    params: WorkerParameters,
) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val container = (applicationContext as MoreaderApplication).container
        val waiting = container.awaitAccount()?.downloads?.resumeWaiting(container.networkPolicy) ?: 0
        if (waiting == 0) WorkManager.getInstance(applicationContext).cancelUniqueWork(NAME)
        return Result.success()
    }

    companion object {
        const val NAME = "download-wait"

        fun arm(context: Context) {
            val request =
                PeriodicWorkRequestBuilder<DownloadWaitWorker>(15, TimeUnit.MINUTES)
                    .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                    .addTag(WorkDownloadScheduler.TAG_DOWNLOAD)
                    .build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork(NAME, ExistingPeriodicWorkPolicy.KEEP, request)
        }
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
