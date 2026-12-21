package app.moreader.ui

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.AfterFinish
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadSort
import app.moreader.data.download.DownloadState
import app.moreader.support.PlainTestApplication
import app.moreader.support.string
import app.moreader.ui.downloads.BackgroundDownloadsCard
import app.moreader.ui.downloads.BackgroundState
import app.moreader.ui.downloads.BackgroundTags
import app.moreader.ui.downloads.DownloadSettingsActions
import app.moreader.ui.downloads.DownloadSettingsScreen
import app.moreader.ui.downloads.DownloadSettingsTags
import app.moreader.ui.downloads.DownloadsActions
import app.moreader.ui.downloads.DownloadsBlocked
import app.moreader.ui.downloads.DownloadsScreen
import app.moreader.ui.downloads.DownloadsState
import app.moreader.ui.downloads.DownloadsTags
import app.moreader.ui.downloads.blockedBy
import app.moreader.ui.downloads.orderDownloads
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

private const val GB = 1_000_000_000L

/** The Downloads tab opens on the books; its settings have a screen of their own, on a small phone. */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class, qualifiers = "w320dp-h480dp")
class DownloadsLayoutTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val calls = mutableListOf<String>()

    private val actions =
        DownloadsActions(
            onDelete = {},
            onRetry = {},
            onOpen = {},
            onSort = {},
            onOpenSettings = { calls += "settings" },
        )

    private fun row(
        item: Long,
        state: String = DownloadState.COMPLETE,
        error: String? = null,
    ) = DownloadEntity(1, 7, item, item, "epub", "Book $item", null, null, state, 10, 10, 0, error, item, item)

    private fun state(
        vararg items: DownloadEntity,
        settings: DownloadSettings = DownloadSettings(),
        used: Long = 10,
        free: Long = 8 * GB,
    ) = DownloadsState(orderDownloads(items.toList(), DownloadSort.Title), settings, used, freeBytes = free)

    private fun show(
        state: DownloadsState,
        restricted: Boolean = false,
    ) {
        rule.setContent { MoreaderTheme { DownloadsScreen(state, { null }, actions, backgroundRestricted = restricted) } }
    }

    @Test fun `the first thing on the screen is a book, under one row`() {
        show(state(row(1), row(2), row(3), row(4), row(5)))

        rule.onNodeWithTag(DownloadsTags.row(1)).assertIsDisplayed()
        val top = rule.onNodeWithTag(DownloadsTags.row(1)).getUnclippedBoundsInRoot().top
        assertTrue("the first book starts at $top", top <= 72.dp)
        rule.onNodeWithTag(DownloadsTags.WIFI).assertDoesNotExist()
        rule.onNodeWithTag(BackgroundTags.BATTERY).assertDoesNotExist()
        rule.onNodeWithTag(DownloadsTags.BLOCKED).assertDoesNotExist()
    }

    @Test fun `a failed download says so without scrolling`() {
        show(state(row(1), row(2, DownloadState.RUNNING), row(3, DownloadState.FAILED, "no room")))

        rule.onNodeWithText(string(R.string.download_failed, "no room")).assertIsDisplayed()
    }

    @Test fun `every setting works on the settings screen`() {
        val settings =
            DownloadSettingsActions(
                onWifiOnly = { calls += "wifi=$it" },
                onLimitGb = { calls += "limit=$it" },
                onComicWidth = { calls += "width=$it" },
                onAfterFinish = { calls += "after=${it.key}" },
                onCheckPhoneBooks = { calls += "check=$it" },
            )
        rule.setContent {
            MoreaderTheme {
                DownloadSettingsScreen(DownloadSettings(), settings, onBack = { calls += "back" }) {
                    BackgroundDownloadsCard(
                        BackgroundState(batteryExempt = false, notificationsOn = false, restricted = true),
                        onBatterySettings = { calls += "battery" },
                        onNotificationSettings = { calls += "notifications" },
                        onAppSettings = { calls += "app" },
                    )
                }
            }
        }

        rule.onNodeWithTag(DownloadsTags.WIFI).performScrollTo().performClick()
        rule.onNodeWithText(string(R.string.downloads_no_limit)).performScrollTo().performClick()
        rule.onNodeWithText("5 GB").performClick()
        rule.onNodeWithText(string(R.string.downloads_comic_px, 1600)).performScrollTo().performClick()
        rule.onNodeWithText(string(R.string.downloads_comic_px, 1200)).performClick()
        rule.onNodeWithTag(DownloadsTags.AFTER_FINISH).performScrollTo().performClick()
        rule.onNodeWithText(string(R.string.downloads_after_finish_keep)).performClick()
        rule.onNodeWithTag(DownloadsTags.CHECK_PHONE).performScrollTo().performClick()
        rule.onNodeWithTag(BackgroundTags.APP).performScrollTo().performClick()
        rule.onNodeWithTag(BackgroundTags.BATTERY).performScrollTo().performClick()
        rule.onNodeWithTag(BackgroundTags.NOTIFICATIONS).performScrollTo().performClick()
        rule.onNodeWithTag(DownloadSettingsTags.BACK).performClick()

        assertEquals(
            listOf("wifi=false", "limit=5", "width=1200", "after=${AfterFinish.Keep.key}", "check=false") +
                listOf("app", "battery", "notifications", "back"),
            calls,
        )
    }

    @Test fun `something is in the way only when downloads are stopped`() {
        val waiting = row(1, DownloadState.QUEUED, DownloadState.WAITING_FOR_WIFI)
        val queued = row(1, DownloadState.QUEUED)
        assertNull(blockedBy(state(row(1)), backgroundRestricted = true))
        assertNull(blockedBy(state(row(1), free = 0), backgroundRestricted = false))
        assertNull(blockedBy(state(queued), backgroundRestricted = false))
        assertEquals(DownloadsBlocked.WaitingForWifi, blockedBy(state(waiting), false))
        assertEquals(DownloadsBlocked.Restricted, blockedBy(state(queued), true))
        assertEquals(DownloadsBlocked.StorageFull, blockedBy(state(queued, free = 0), false))
        assertEquals(DownloadsBlocked.StorageFull, blockedBy(state(row(1), settings = DownloadSettings(limitBytes = 10)), false))
    }

    @Test fun `the line above the books opens the settings and can be dismissed`() {
        show(state(row(1, DownloadState.QUEUED, DownloadState.WAITING_FOR_WIFI), row(2)))

        rule.onNodeWithText(string(R.string.downloads_blocked_wifi)).assertIsDisplayed()
        rule.onNodeWithTag(DownloadsTags.BLOCKED).performClick()
        assertEquals(listOf("settings"), calls)
        rule.onNodeWithTag(DownloadsTags.BLOCKED_DISMISS).performClick()
        rule.onNodeWithTag(DownloadsTags.BLOCKED).assertDoesNotExist()
        rule.onNodeWithTag(DownloadsTags.row(1)).assertIsDisplayed()
    }
}
