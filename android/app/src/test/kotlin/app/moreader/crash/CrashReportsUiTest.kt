package app.moreader.crash

import android.app.Application
import android.content.Intent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.core.content.IntentCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.data.export.AnnotationExporter
import app.moreader.support.await
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.menu.MenuActions
import app.moreader.ui.menu.MenuScreen
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import java.io.File

@RunWith(RobolectricTestRunner::class)
class CrashReportsUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val app = ApplicationProvider.getApplicationContext<Application>()
    private val log = CrashLog(app)

    @Before fun setUp() {
        log.write(Thread.currentThread(), IllegalStateException("boom"))
        log.collectExits()
        rule.setContent {
            MoreaderTheme {
                val count by log.count.collectAsStateWithLifecycle()
                var open by remember { mutableStateOf(false) }
                val onCrashReports: (() -> Unit)? = if (count > 0) ({ open = true }) else null
                MenuScreen("arthur", "nas", null, null, MenuActions(null, null, null, null, null, null, onCrashReports, onSignOut = {}))
                if (open) CrashReportsDialog(log, onDismiss = { open = false })
            }
        }
        rule.onNodeWithText(string(R.string.crash_reports)).performClick()
        rule.waitForText("boom", substring = true)
    }

    @Test fun `deleting the reports removes the menu row`() {
        rule.onNodeWithText(string(R.string.crash_reports_delete)).performClick()
        rule.await { log.count.value == 0 }
        rule.waitForIdle()
        rule.onNodeWithText(string(R.string.crash_reports)).assertDoesNotExist()
    }

    @Test fun `sharing hands over one text file with the reports`() {
        rule.onNodeWithText(string(R.string.export_share)).performClick()
        var chooser: Intent? = null
        rule.await { shadowOf(app).nextStartedActivity?.also { chooser = it } != null }
        val send = IntentCompat.getParcelableExtra(chooser!!, Intent.EXTRA_INTENT, Intent::class.java)!!
        assertEquals("text/plain", send.type)
        assertTrue("boom" in File(AnnotationExporter.dir(app.cacheDir), "moreader-crashes.txt").readText())
        assertEquals(1, log.count.value)
    }
}
