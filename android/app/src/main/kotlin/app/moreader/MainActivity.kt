package app.moreader

import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import app.moreader.data.net.InviteLink
import app.moreader.feature.reader.SafeFragmentFactory
import app.moreader.i18n.AppLocales
import app.moreader.ui.AppRoot
import app.moreader.ui.theme.MoreaderTheme
import app.moreader.update.UpdateHost
import kotlinx.coroutines.launch

/** The scrims `enableEdgeToEdge` uses by default behind a three-button navigation bar. */
private val LIGHT_SCRIM = Color.argb(0xe6, 0xFF, 0xFF, 0xFF)
private val DARK_SCRIM = Color.argb(0x80, 0x1b, 0x1b, 0x1b)

/** A FragmentActivity: Readium's EPUB and PDF navigators are fragments (ADR 0013). */
class MainActivity : FragmentActivity() {
    override fun attachBaseContext(newBase: Context) = super.attachBaseContext(AppLocales.wrap(newBase))

    override fun onCreate(savedInstanceState: Bundle?) {
        // Before super: after a rotation or process death the restored fragment manager must not try to
        // re-create a navigator by name (see SafeFragmentFactory).
        supportFragmentManager.fragmentFactory = SafeFragmentFactory()
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val container = (application as MoreaderApplication).container
        // Not again after a rotation: the screens keep what they took from the intent.
        if (savedInstanceState == null) takeInviteLink(intent)
        lifecycleScope.launch { AppLocales.recreate.collect { recreate() } }
        // At most once a day, and quiet unless there is a newer version.
        container.updates.checkAutomatically()
        setContent {
            val appearance by container.appearance.state.collectAsStateWithLifecycle()
            val dark = appearance.isDark(isSystemInDarkTheme())
            // The icons of the status and navigation bars follow the app's appearance, not the phone's.
            DisposableEffect(dark) {
                enableEdgeToEdge(
                    statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { dark },
                    navigationBarStyle = SystemBarStyle.auto(LIGHT_SCRIM, DARK_SCRIM) { dark },
                )
                onDispose {}
            }
            MoreaderTheme(darkTheme = dark) {
                AppRoot(container)
                UpdateHost(container.updates)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        takeInviteLink(intent)
    }

    private fun takeInviteLink(intent: Intent?) {
        val link = inviteLinkOf(intent) ?: return
        (application as MoreaderApplication).container.pendingInvite.value = link
    }
}

/**
 * The `moreader://invite?...` link an intent carries (ADR 0021), if any. It is another app's words:
 * it only fills the invite form, where it is checked, and nothing is sent until the user presses a
 * button.
 */
internal fun inviteLinkOf(intent: Intent?): String? {
    if (intent?.action != Intent.ACTION_VIEW) return null
    // The task reopened from the recents list is not a new tap on the link.
    if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return null
    val data = intent.data ?: return null
    // Far longer than any real invite link: not worth keeping (it would also be saved with the screen state).
    if (data.toString().length > InviteLink.MAX_LENGTH) return null
    return data.toString().takeIf { data.scheme == InviteLink.APP_SCHEME && data.host == InviteLink.APP_HOST }
}
