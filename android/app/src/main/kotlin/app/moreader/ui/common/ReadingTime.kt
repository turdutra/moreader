package app.moreader.ui.common

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import app.moreader.R
import kotlin.math.roundToInt

/** Seconds left in the chapter and the book; either may be unknown. */
data class TimeLeft(
    val chapter: Double?,
    val book: Double?,
)

/** "12 min", "1 h 20 min", or whole hours from three hours on. The same rule as the web's `duration`. */
@Composable
internal fun durationText(seconds: Double): String {
    val minutes = (seconds / 60).roundToInt().coerceAtLeast(1)
    return when {
        minutes < 60 -> stringResource(R.string.time_minutes, minutes.toString())
        minutes >= 180 || minutes % 60 == 0 -> stringResource(R.string.time_hours, (minutes / 60.0).roundToInt().toString())
        else -> stringResource(R.string.time_hours_minutes, (minutes / 60).toString(), (minutes % 60).toString())
    }
}

/** "12 min left in chapter · 3 h in book", or null when there is nothing to say. */
@Composable
internal fun timeLeftText(left: TimeLeft?): String? {
    val chapter = left?.chapter?.takeIf { it > 0 }?.let { durationText(it) }
    val book = left?.book?.takeIf { it > 0 }?.let { durationText(it) }
    return when {
        chapter != null && book != null -> stringResource(R.string.time_left_chapter_book, chapter, book)
        chapter != null -> stringResource(R.string.time_left_chapter, chapter)
        book != null -> stringResource(R.string.time_left_book, book)
        else -> null
    }
}

/** The reading clock stops when the screen goes away, and goes on when it is back. */
@Composable
internal fun ReadingClock(
    onHidden: () -> Unit,
    onShown: () -> Unit,
) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val observer =
            LifecycleEventObserver { _, event ->
                if (event == Lifecycle.Event.ON_STOP) onHidden()
                if (event == Lifecycle.Event.ON_START) onShown()
            }
        lifecycle.addObserver(observer)
        onDispose { lifecycle.removeObserver(observer) }
    }
}
