package app.moreader.update

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.support.string
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class UpdateDialogTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val update =
        AvailableUpdate(SemanticVersion(0, 2, 0), "Faster covers.", GitHubAsset("a.apk", downloadUrl = "https://example.org"))
    private val clicks = mutableListOf<String>()
    private val actions = UpdateActions(onUpdate = { clicks += "update" }, onLater = { clicks += "later" })

    private fun show(state: UpdateState) = rule.setContent { UpdateDialog(state, actions) }

    @Test fun `a newer version is offered with its notes, Update and Later`() {
        show(UpdateState.Available(update))
        rule.onNodeWithText(string(R.string.update_available_title, "0.2.0")).assertIsDisplayed()
        rule.onNodeWithText("Faster covers.").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.update_now)).performClick()
        rule.onNodeWithText(string(R.string.update_later)).performClick()
        assertEquals(listOf("update", "later"), clicks)
    }

    @Test fun `a refusal is told in words, with what Android said`() {
        show(UpdateState.Failed(UpdateError.Install, "INSTALL_FAILED_X"))
        rule.onNodeWithText(string(R.string.update_error_install) + "\n\nINSTALL_FAILED_X").assertIsDisplayed()
    }

    @Test fun `a download shows how far it is`() {
        show(UpdateState.Downloading(update, 25, 100))
        rule.onNodeWithText("25%").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.cancel)).assertIsDisplayed()
    }

    @Test fun `the app may ask to install, and only the system reaches the status receiver`() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val info = context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_PERMISSIONS)
        assertTrue("android.permission.REQUEST_INSTALL_PACKAGES" in info.requestedPermissions!!)
        val receiver = context.packageManager.getReceiverInfo(ComponentName(context, UpdateInstallReceiver::class.java), 0)
        assertFalse(receiver.exported)
        val settings = unknownSourcesSettings(context)
        assertEquals("package:${context.packageName}", settings.dataString)
        assertEquals("android.settings.MANAGE_UNKNOWN_APP_SOURCES", settings.action)
        assertTrue(Intent(context, UpdateInstallReceiver::class.java).component != null)
    }
}
