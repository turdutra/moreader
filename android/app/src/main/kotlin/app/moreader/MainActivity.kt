package app.moreader

import android.content.Context
import android.content.Intent
import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.fragment.app.FragmentActivity
import app.moreader.data.net.InviteLink
import app.moreader.feature.reader.SafeFragmentFactory
import app.moreader.i18n.AppLocales
import app.moreader.ui.AppRoot
import app.moreader.ui.theme.MoreaderTheme
import app.moreader.update.UpdateHost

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
        // At most once a day, and quiet unless there is a newer version.
        container.updates.checkAutomatically()
        setContent {
            MoreaderTheme {
                AppRoot(container)
                UpdateHost(container.updates)
            }
        }
    }

    override fun onStart() {
        super.onStart()
        // Back in front: whatever the network did meanwhile, ask the server again.
        (application as MoreaderApplication).container.reachability.retryNow()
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
