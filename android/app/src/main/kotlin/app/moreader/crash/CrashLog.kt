package app.moreader.crash

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build
import android.util.Log
import androidx.annotation.RequiresApi
import androidx.core.content.edit
import app.moreader.BuildConfig
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.io.File
import java.io.IOException
import java.time.Instant
import java.util.concurrent.ConcurrentHashMap

/**
 * Why the app stopped, kept on this phone as text files (`filesDir/crashes`) until the user shares or deletes them.
 * Nothing is sent by itself.
 *
 * - Exceptions nobody caught are written by [install]'s handler while the process dies, those that the app survives by
 *   [caught].
 * - What the process cannot write itself (a crash in native code such as PDFium, "app not responding", killed for memory
 *   while in use) Android remembers: [collectExits] reads that at the next start (Android 11+).
 */
class CrashLog(
    private val context: Context,
    private val now: () -> Long = System::currentTimeMillis,
) {
    private val dir = File(context.filesDir, "crashes")
    private val prefs by lazy { context.getSharedPreferences("moreader_crashes", Context.MODE_PRIVATE) }
    private val startedAt = now()

    @Volatile private var screen: String? = null

    /** The places [caught] has reported in this run. */
    private val reported = ConcurrentHashMap.newKeySet<String>()

    private val _count = MutableStateFlow(0)

    /** How many reports there are; 0 until [collectExits] looked. */
    val count: StateFlow<Int> = _count.asStateFlow()

    /** The handler that was there before runs afterwards: Android's own shows its dialog and ends the process. */
    fun install() {
        val current = Thread.getDefaultUncaughtExceptionHandler()
        // Tests start the application many times in one process: replace our handler instead of stacking them.
        val previous = if (current is Handler) current.previous else current
        Thread.setDefaultUncaughtExceptionHandler(Handler(this, previous))
    }

    private class Handler(
        private val log: CrashLog,
        val previous: Thread.UncaughtExceptionHandler?,
    ) : Thread.UncaughtExceptionHandler {
        override fun uncaughtException(
            thread: Thread,
            error: Throwable,
        ) {
            try {
                log.write(thread, error)
            } catch (_: Throwable) {
                // Out of memory or a full disk: the crash itself must still take its course.
            } finally {
                previous?.uncaughtException(thread, error)
            }
        }
    }

    /**
     * The screen in use, as the route's pattern (`book/{id}`): it never says which book. Android keeps it with the
     * process, for the crashes this class cannot write itself.
     */
    fun visited(route: String) {
        screen = route
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return
        val summary = "${BuildConfig.VERSION_NAME} $route".toByteArray().let { it.copyOf(minOf(it.size, MAX_SUMMARY)) }
        runCatching { context.getSystemService(ActivityManager::class.java).setProcessStateSummary(summary) }
    }

    /**
     * An exception that nobody expected but that did not end the app (work in the background, whose failure the user at
     * most notices later). Kept like a crash, once for each place in a run: what fails with every page turned must not
     * push out the other reports.
     */
    fun caught(error: Throwable) {
        Log.e(TAG, "something went wrong, the app goes on", error)
        val at = error.stackTrace.firstOrNull { it.className.startsWith("app.moreader") } ?: error.stackTrace.firstOrNull()
        if (!reported.add("${error.javaClass.name} $at")) return
        try {
            write(Thread.currentThread(), error, "background-error")
            recount()
        } catch (_: IOException) {
            // A full disk, perhaps the very reason: the log line above is all there is then.
        }
    }

    internal fun write(
        thread: Thread,
        error: Throwable,
        kind: String = "exception",
    ) {
        val at = now()
        val memory = Runtime.getRuntime()
        val used = (memory.totalMemory() - memory.freeMemory()) / MB
        val body =
            """
            |App: ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE}, ${BuildConfig.BUILD_TYPE})
            |Screen: ${screen ?: "none"}
            |Thread: ${thread.name}
            |Running for: ${(at - startedAt) / 1000} s
            |Memory: $used of ${memory.maxMemory() / MB} MB
            |
            |
            """.trimMargin() + error.stackTraceToString()
        save(at, kind, body)
    }

    /** Reads what Android noted about earlier runs since the last look. Call off the main thread. */
    fun collectExits() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) runCatching { readExits() }
        recount()
    }

    @RequiresApi(Build.VERSION_CODES.R)
    private fun readExits() {
        val seen = prefs.getLong(SEEN, 0)
        val exits =
            context
                .getSystemService(ActivityManager::class.java)
                .getHistoricalProcessExitReasons(null, 0, 0)
                .filter { it.timestamp > seen }
        // Other processes are WebView's.
        for (exit in exits.filter { it.processName == context.packageName }) {
            val kind = kindOf(exit) ?: continue
            val ran = exit.processStateSummary?.decodeToString()
            val trace = runCatching { traceOf(exit) }.getOrNull()
            val body =
                """
                |App and screen: ${ran ?: "unknown"}
                |Reason: ${exit.reason}, status ${exit.status}, importance ${exit.importance}
                |Description: ${exit.description ?: "none"}
                |Memory: ${exit.pss / 1024} MB
                |
                |
                """.trimMargin() + (trace ?: "No trace.")
            save(exit.timestamp, kind, body)
        }
        exits.maxOfOrNull { it.timestamp }?.let { prefs.edit { putLong(SEEN, it) } }
    }

    /** Every report, the newest first. */
    fun text(): String = files().joinToString("\n\n") { it.readText() }

    /** The start of the newest report, or null when there is none. */
    fun preview(): String? = files().firstOrNull()?.readText()?.take(PREVIEW)

    /** Copies every report into the folder the share sheet may read (export_paths.xml). */
    fun export(directory: File): File {
        directory.mkdirs()
        return File(directory, "moreader-crashes.txt").apply { writeText(text()) }
    }

    fun clear() {
        dir.deleteRecursively()
        recount()
    }

    private fun files(): List<File> = dir.listFiles().orEmpty().sortedByDescending { it.name }

    private fun recount() {
        _count.value = files().size
    }

    private fun save(
        at: Long,
        kind: String,
        body: String,
    ) {
        dir.mkdirs()
        val head =
            """
            |==== $kind, ${Instant.ofEpochMilli(at)} ====
            |Phone: ${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})
            |
            """.trimMargin()
        File(dir, "%013d-%s.txt".format(java.util.Locale.ROOT, at, kind)).writeText(head + clip(body))
        files().drop(KEPT).forEach { it.delete() }
    }

    internal companion object {
        const val KEPT = 20
        private const val TAG = "CrashLog"
        private const val MB = 1024 * 1024
        private const val SEEN = "seen"
        private const val PREVIEW = 3000

        /** What Android accepts in setProcessStateSummary. */
        private const val MAX_SUMMARY = 128
        private const val HEAD = 80_000
        private const val TAIL = 20_000

        /** A long trace keeps its start and its end, where the last "Caused by" is. */
        fun clip(text: String): String =
            if (text.length <= HEAD + TAIL) text else text.take(HEAD) + "\n[...]\n" + text.takeLast(TAIL)

        /** What is worth a report. An exception ([ApplicationExitInfo.REASON_CRASH]) has one already, from the handler. */
        @RequiresApi(Build.VERSION_CODES.R)
        fun kindOf(exit: ApplicationExitInfo): String? {
            // Android ends apps in the background all the time; only one that was in use, or playing, is a problem.
            val inUse = exit.importance <= ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND_SERVICE
            return when (exit.reason) {
                ApplicationExitInfo.REASON_CRASH_NATIVE -> "native-crash"
                ApplicationExitInfo.REASON_ANR -> "not-responding"
                ApplicationExitInfo.REASON_LOW_MEMORY -> "low-memory".takeIf { inUse }
                ApplicationExitInfo.REASON_SIGNALED -> "killed".takeIf { inUse }
                else -> null
            }
        }

        @RequiresApi(Build.VERSION_CODES.R)
        private fun traceOf(exit: ApplicationExitInfo): String? {
            val bytes = exit.traceInputStream?.use { it.readBytes() } ?: return null
            return if (exit.reason == ApplicationExitInfo.REASON_CRASH_NATIVE) Tombstone.summary(bytes) else bytes.decodeToString()
        }
    }
}
