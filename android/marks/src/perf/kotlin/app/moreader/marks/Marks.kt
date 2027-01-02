package app.moreader.marks

import android.os.Handler
import android.os.Looper
import android.os.Process
import android.os.SystemClock
import android.util.Log
import android.view.Choreographer
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import okhttp3.EventListener
import okhttp3.OkHttpClient
import java.lang.ref.WeakReference
import java.util.concurrent.ConcurrentHashMap

/** The log of the test app: `adb logcat -s moreader.marks`. Every line begins with the phone's uptime in milliseconds. */
object MarkLog {
    const val TAG = "moreader.marks"
    private val main = Handler(Looper.getMainLooper())
    private val seen = ConcurrentHashMap<String, String>()

    init {
        Log.i(TAG, "${Process.getStartUptimeMillis()} process")
    }

    fun now(): Double = SystemClock.elapsedRealtimeNanos() / 1e6 - offset

    /** Uptime is what frames are counted in; the finer clock runs beside it. */
    private val offset = SystemClock.elapsedRealtimeNanos() / 1e6 - SystemClock.uptimeMillis()

    fun write(
        line: String,
        at: Double = now(),
    ) {
        Log.i(TAG, "%.1f %s".format(java.util.Locale.ROOT, at, line))
    }

    /** The next frame draws what the screen says now; when its turn on the main thread is over it has been handed on. */
    fun drawn(line: String) {
        main.post {
            Choreographer.getInstance().postFrameCallback { main.postAtFrontOfQueue { write(line) } }
        }
    }

    private var watched = WeakReference<Lifecycle>(null)

    /** From the main thread. */
    fun resumed(
        line: String,
        lifecycle: Lifecycle,
    ) {
        if (watched.get() === lifecycle) return
        watched = WeakReference(lifecycle)
        lifecycle.addObserver(
            object : LifecycleEventObserver {
                override fun onStateChanged(
                    source: androidx.lifecycle.LifecycleOwner,
                    event: Lifecycle.Event,
                ) {
                    if (event != Lifecycle.Event.ON_RESUME) return
                    lifecycle.removeObserver(this)
                    drawn(line)
                }
            },
        )
    }

    fun changed(
        name: String,
        value: String,
    ): Boolean = seen.put(name, value) != value
}

inline fun mark(line: () -> String) = MarkLog.write(line())

inline fun markDrawn(line: () -> String) = MarkLog.drawn(line())

inline fun markChange(
    name: () -> String,
    value: () -> Any?,
) {
    val word = value().toString()
    val what = name()
    if (MarkLog.changed(what, word)) {
        MarkLog.write("$what.asked $word")
        MarkLog.drawn("$what.drawn $word")
    }
}

inline fun markResumed(
    line: () -> String,
    lifecycle: () -> Lifecycle?,
) {
    lifecycle()?.let { MarkLog.resumed(line(), it) }
}

inline fun <T> timed(
    line: () -> String,
    block: () -> T,
): T {
    val began = MarkLog.now()
    try {
        return block()
    } finally {
        MarkLog.write("%s ms=%.1f".format(java.util.Locale.ROOT, line(), MarkLog.now() - began))
    }
}

inline fun <T : Any> whenMarked(make: () -> T): T? = make()

inline fun steer(make: () -> Steering) {
    SteeringReceiver.steering = make()
}

inline fun steerVoice(make: () -> VoiceSteering) {
    SteeringReceiver.voice = make()
}

/** Marks every request of the client, step by step; [beside] hears of them too. */
fun OkHttpClient.Builder.marked(beside: EventListener.Factory? = null): OkHttpClient.Builder =
    eventListenerFactory { call ->
        val marks = CallMarks.Factory.create(call)
        beside?.let { marks + it.create(call) } ?: marks
    }
