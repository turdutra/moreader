package app.moreader.work

import android.app.ActivityManager
import android.app.ForegroundServiceStartNotAllowedException
import android.content.Context
import android.os.Build
import android.os.PowerManager
import android.util.Log
import androidx.work.ForegroundInfo
import kotlinx.coroutines.CancellationException
import java.util.concurrent.atomic.AtomicBoolean

/**
 * When a job may start a foreground service. From Android 12 an app in the background may not, except in a few cases, of
 * which two can be true for a download: the app is on screen, or the user exempted it from battery optimisation. Running
 * as expedited work is **not** such a case. Asking when it is not allowed throws, so ask only then.
 */
class ForegroundRules(
    private val appVisible: () -> Boolean,
    private val batteryExempt: () -> Boolean,
    private val sdk: Int = Build.VERSION.SDK_INT,
) {
    fun mayStart(): Boolean = sdk < Build.VERSION_CODES.S || appVisible() || batteryExempt()

    companion object {
        fun of(context: Context) = ForegroundRules(appVisible = ::isAppVisible, batteryExempt = { isBatteryExempt(context) })

        private fun isAppVisible(): Boolean {
            val info = ActivityManager.RunningAppProcessInfo()
            ActivityManager.getMyMemoryState(info)
            return info.importance <= ActivityManager.RunningAppProcessInfo.IMPORTANCE_VISIBLE
        }
    }
}

fun isBatteryExempt(context: Context): Boolean =
    context.getSystemService(PowerManager::class.java)?.isIgnoringBatteryOptimizations(context.packageName) == true

/**
 * Keeps one job's foreground notification: starts it when [rules] allow (asked again on each update until then, so a
 * download becomes a foreground one when the user opens the app), and gives up for this run when the system refuses.
 * The download goes on either way.
 */
class ForegroundPromoter(
    private val rules: ForegroundRules,
    private val promote: suspend (ForegroundInfo) -> Unit,
) {
    private var started = false
    private var refused = false

    suspend fun show(info: () -> ForegroundInfo) {
        if (refused || (!started && !rules.mayStart())) return
        try {
            promote(info())
            started = true
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            refused = true
            logRefusal(e)
        }
    }

    private fun logRefusal(e: Exception) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && e is ForegroundServiceStartNotAllowedException) {
            // Also Android 15+ once the 6 hours a day of dataSync are used up. Once per process is enough.
            if (notAllowedLogged.compareAndSet(false, true)) {
                Log.i(TAG, "No foreground service allowed now, downloading without one: ${e.message}")
            }
        } else {
            Log.w(TAG, "Could not show the download notification", e)
        }
    }

    companion object {
        private const val TAG = "moreader.download"
        internal val notAllowedLogged = AtomicBoolean(false)
    }
}
