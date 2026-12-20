package app.moreader.feature.comic

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.provider.Settings
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

private tailrec fun Context.findActivity(): Activity? =
    when (this) {
        is Activity -> this
        is ContextWrapper -> baseContext.findActivity()
        else -> null
    }

/**
 * Hides the status and navigation bars while the reader's own bars are hidden (swipe from the edge
 * brings them back for a moment), and keeps the screen on if asked. Everything is put back when the
 * reader leaves.
 */
@Composable
internal fun SystemBarsEffect(hidden: Boolean, keepScreenOn: Boolean) {
    val view = LocalView.current
    val controller =
        remember(view) {
            view.context.findActivity()?.window?.let { WindowCompat.getInsetsController(it, view) }
        }
    DisposableEffect(controller, hidden) {
        controller?.let {
            if (hidden) {
                it.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                it.hide(WindowInsetsCompat.Type.systemBars())
            } else {
                it.show(WindowInsetsCompat.Type.systemBars())
            }
        }
        onDispose {}
    }
    DisposableEffect(controller) {
        onDispose { controller?.show(WindowInsetsCompat.Type.systemBars()) }
    }
    DisposableEffect(view, keepScreenOn) {
        val before = view.keepScreenOn
        view.keepScreenOn = keepScreenOn
        onDispose { view.keepScreenOn = before }
    }
}

/** True when the user turned animations off in the system settings (animator duration scale 0). */
@Composable
internal fun rememberReducedMotion(): Boolean {
    val context = LocalContext.current
    return remember(context) {
        val scale =
            try {
                Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
            } catch (_: SecurityException) {
                1f
            }
        isReducedMotion(scale)
    }
}
