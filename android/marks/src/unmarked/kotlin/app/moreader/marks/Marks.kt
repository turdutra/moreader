@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")

package app.moreader.marks

import androidx.lifecycle.Lifecycle
import okhttp3.EventListener
import okhttp3.OkHttpClient

// The marks of every build type but `perf`: nothing. The functions are inline and do not use what they are given, so
// neither the text of a mark nor the work of making it is compiled into the app.

/** Writes a line to the log of the test app: a name, then `key=value` pairs. Ids are fine, names of books and people are not. */
inline fun mark(line: () -> String) = Unit

/** [mark], once the next frame is on its way to the screen. */
inline fun markDrawn(line: () -> String) = Unit

/** [markDrawn] when [value] is another one than at the last call for this [name]. */
inline fun markChange(
    name: () -> String,
    value: () -> Any?,
) = Unit

/** A mark when [lifecycle] is resumed, once for each: a screen is when its way in (the fade) is over. */
inline fun markResumed(
    line: () -> String,
    lifecycle: () -> Lifecycle?,
) = Unit

/** Marks how long [block] takes. */
inline fun <T> timed(
    line: () -> String,
    block: () -> T,
): T = block()

/** What [make] makes, only where there are marks. */
inline fun <T : Any> whenMarked(make: () -> T): T? = null

/** Lets `tools/perf.py` steer the test app. */
inline fun steer(make: () -> Steering) = Unit

/** The same for "Listen" of the ebook on screen. */
inline fun steerVoice(make: () -> VoiceSteering) = Unit

/** Marks every request of the client, step by step. */
inline fun OkHttpClient.Builder.marked(beside: EventListener.Factory? = null): OkHttpClient.Builder =
    if (beside == null) this else eventListenerFactory(beside)
