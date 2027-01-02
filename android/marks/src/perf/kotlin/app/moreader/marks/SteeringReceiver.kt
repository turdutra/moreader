package app.moreader.marks

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

/**
 * `adb shell am broadcast -n app.moreader.perf/app.moreader.marks.SteeringReceiver --es do open --el item 12 --es kind epub`.
 * Only the test app has it, and only the shell may send to it (the manifest asks for `DUMP`).
 */
class SteeringReceiver : BroadcastReceiver() {
    override fun onReceive(
        context: Context,
        intent: Intent,
    ) {
        val to = steering
        val what = intent.getStringExtra("do").orEmpty()
        if (to == null) {
            MarkLog.write("steer.refused $what signed out, or no window")
            return
        }
        when (what) {
            "open" -> {
                val item = intent.getLongExtra("item", 0)
                if (!to.open(item, intent.getStringExtra("kind").orEmpty())) MarkLog.write("steer.refused open item=$item")
            }

            "tab" -> {
                to.tab(intent.getStringExtra("name").orEmpty())
            }

            "back" -> {
                to.back()
            }

            "listen" -> {
                if (voice?.listen?.invoke() != true) MarkLog.write("steer.refused listen")
            }

            "voice-toggle" -> {
                voice?.toggle?.invoke()
            }

            "forget" -> {
                val kept = intent.getStringExtra("name").orEmpty()
                scope.launch {
                    to.forget(context.applicationContext, kept)
                    MarkLog.write("steer.forgot $kept")
                }
            }

            "items" -> {
                scope.launch {
                    to.items().forEach { MarkLog.write("item $it") }
                    MarkLog.write("steer.listed")
                }
            }
        }
    }

    companion object {
        /** The app on screen; it stays when its window goes, the test app is started anew for every run. */
        @Volatile
        var steering: Steering? = null

        /** The ebook on screen. */
        @Volatile
        var voice: VoiceSteering? = null

        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    }
}
