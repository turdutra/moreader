package app.moreader

import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.fragment.app.FragmentActivity
import app.moreader.feature.reader.SafeFragmentFactory
import app.moreader.ui.AppRoot
import app.moreader.ui.theme.MoreaderTheme

/** A FragmentActivity: Readium's EPUB and PDF navigators are fragments (ADR 0013). */
class MainActivity : FragmentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        // Before super: after a rotation or process death the restored fragment manager must not try to
        // re-create a navigator by name (see SafeFragmentFactory).
        supportFragmentManager.fragmentFactory = SafeFragmentFactory()
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val container = (application as MoreaderApplication).container
        setContent {
            MoreaderTheme {
                AppRoot(container)
            }
        }
    }
}
