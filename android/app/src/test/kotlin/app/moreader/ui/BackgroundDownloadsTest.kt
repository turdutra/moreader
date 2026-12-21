package app.moreader.ui

import android.Manifest
import android.app.Application
import android.content.Context
import android.provider.Settings
import androidx.activity.compose.LocalActivityResultRegistryOwner
import androidx.activity.result.ActivityResultRegistry
import androidx.activity.result.ActivityResultRegistryOwner
import androidx.activity.result.contract.ActivityResultContract
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.core.app.ActivityOptionsCompat
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.support.PlainTestApplication
import app.moreader.support.string
import app.moreader.ui.downloads.BackgroundDownloadsCard
import app.moreader.ui.downloads.BackgroundDownloadsSection
import app.moreader.ui.downloads.BackgroundState
import app.moreader.ui.downloads.BackgroundTags
import app.moreader.ui.downloads.NotificationPrompt
import app.moreader.ui.downloads.NotificationPromptDialog
import app.moreader.ui.downloads.rememberNotificationPrompt
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** The notification question before the first download, and the "Background downloads" section. */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class) // no AppContainer: its background work would outlive the test
class BackgroundDownloadsTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val app: Application = ApplicationProvider.getApplicationContext()
    private val asked = mutableListOf<String>()
    private var downloads = 0
    private lateinit var prompt: NotificationPrompt

    private val registry =
        object : ActivityResultRegistryOwner {
            override val activityResultRegistry =
                object : ActivityResultRegistry() {
                    override fun <I, O> onLaunch(
                        requestCode: Int,
                        contract: ActivityResultContract<I, O>,
                        input: I,
                        options: ActivityOptionsCompat?,
                    ) {
                        asked += input.toString()
                    }
                }
        }

    @Before fun setUp() {
        app
            .getSharedPreferences("download_prompts", Context.MODE_PRIVATE)
            .edit()
            .clear()
            .commit()
    }

    private fun showPrompt() {
        rule.setContent {
            CompositionLocalProvider(LocalActivityResultRegistryOwner provides registry) {
                MoreaderTheme {
                    prompt = rememberNotificationPrompt()
                    NotificationPromptDialog(prompt)
                }
            }
        }
    }

    private fun tapDownload() = rule.runOnIdle { prompt.start { downloads++ } }

    @Test fun `the first download explains and asks, and starts after allowing`() {
        showPrompt()
        tapDownload()
        rule.onNodeWithText(string(R.string.download_notifications_body)).assertExists()
        rule.onNodeWithTag(BackgroundTags.ALLOW).performClick()
        rule.runOnIdle {
            assertEquals(listOf(Manifest.permission.POST_NOTIFICATIONS), asked)
            assertEquals(1, downloads)
        }
    }

    @Test fun `saying no still downloads, and the question is not repeated`() {
        showPrompt()
        tapDownload()
        rule.onNodeWithTag(BackgroundTags.NOT_NOW).performClick()
        tapDownload()
        rule.onNodeWithText(string(R.string.download_notifications_body)).assertDoesNotExist()
        rule.runOnIdle {
            assertEquals(2, downloads)
            assertEquals(emptyList<String>(), asked)
        }
    }

    @Test fun `with the permission there is no question`() {
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        showPrompt()
        tapDownload()
        rule.onNodeWithText(string(R.string.download_notifications_body)).assertDoesNotExist()
        rule.runOnIdle { assertEquals(1, downloads) }
    }

    @Test fun `the section says what battery optimisation and missing notifications mean`() {
        rule.setContent {
            MoreaderTheme {
                BackgroundDownloadsCard(BackgroundState(batteryExempt = false, notificationsOn = false), {}, {})
            }
        }
        rule.onNodeWithText(string(R.string.background_optimised)).assertExists()
        rule.onNodeWithText(string(R.string.background_notifications_off)).assertExists()
        rule.onNodeWithText(string(R.string.background_manufacturers)).assertExists()
    }

    @Test fun `an exempt app with notifications says so and warns of nothing`() {
        rule.setContent {
            MoreaderTheme { BackgroundDownloadsCard(BackgroundState(batteryExempt = true, notificationsOn = true), {}, {}) }
        }
        rule.onNodeWithText(string(R.string.background_exempt)).assertExists()
        rule.onNodeWithTag(BackgroundTags.NOTIFICATIONS).assertDoesNotExist()
    }

    @Test fun `the button opens the system's battery list, not the exemption dialog`() {
        rule.setContent { MoreaderTheme { BackgroundDownloadsSection() } }
        rule.onNodeWithTag(BackgroundTags.BATTERY).performClick()
        rule.runOnIdle {
            assertEquals(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS, shadowOf(app).nextStartedActivity.action)
        }
    }
}
