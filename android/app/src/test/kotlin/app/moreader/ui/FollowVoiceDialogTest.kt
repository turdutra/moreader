package app.moreader.ui

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.moreader.R
import app.moreader.data.api.AlignmentDto
import app.moreader.data.api.VoiceModelDto
import app.moreader.support.string
import app.moreader.ui.detail.FollowVoiceActions
import app.moreader.ui.detail.FollowVoiceDialog
import app.moreader.ui.detail.FollowVoiceState
import app.moreader.ui.detail.FollowVoiceTags
import app.moreader.ui.detail.GearEntry
import app.moreader.ui.detail.gearSections
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class FollowVoiceDialogTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val calls = mutableListOf<String>()
    private val actions =
        FollowVoiceActions(
            onInstall = { calls += "install" },
            onCancelInstall = { calls += "cancel" },
            onStart = { calls += "start" },
            onAccept = { calls += "accept" },
            onRemove = { calls += "remove" },
            onRefresh = { calls += "refresh" },
            onClose = { calls += "close" },
        )

    private fun alignment(
        state: String,
        installed: Boolean = true,
        progress: Double? = null,
        matched: Double? = null,
    ) = AlignmentDto(state, progress, matched, "en", modelInstalled = installed, possible = true)

    private fun show(
        state: FollowVoiceState,
        running: Boolean = false,
    ) {
        // Something that runs keeps asking, and its bar moves: the clock is then moved by hand.
        if (running) rule.mainClock.autoAdvance = false
        rule.setContent { FollowVoiceDialog(state, actions) }
        if (running) rule.mainClock.advanceTimeByFrame()
    }

    private fun model(installing: Boolean) =
        VoiceModelDto("en", "QuartzNet", "CC BY 4.0", "https://example.org", "https://example.org", 20_000_000, false, installing)

    @Test fun `the missing model is named with its licence and size, and installed`() {
        show(FollowVoiceState(open = true, alignment = alignment("none", installed = false), model = model(installing = false)))
        rule.onNodeWithText(string(R.string.follow_licence, "CC BY 4.0")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.follow_model, "QuartzNet", "20.0 MB")).assertIsDisplayed()
        rule.onNodeWithTag(FollowVoiceTags.INSTALL).performClick()
        assertEquals(listOf("install"), calls)
    }

    @Test fun `nothing yet offers Start`() {
        show(FollowVoiceState(open = true, alignment = alignment("none")))
        rule.onNodeWithTag(FollowVoiceTags.START).performClick()
        assertEquals(listOf("start"), calls)
    }

    @Test fun `a running job shows how far it is, is asked about again, and stops`() {
        show(FollowVoiceState(open = true, alignment = alignment("running", progress = 0.4)), running = true)
        rule.onNodeWithText(string(R.string.follow_percent, string(R.string.follow_running), 40)).assertIsDisplayed()
        rule.mainClock.advanceTimeBy(3_100)
        assertTrue("refresh" in calls)
        rule.onNodeWithTag(FollowVoiceTags.STOP).performClick()
        rule.mainClock.advanceTimeByFrame()
        assertTrue("remove" in calls)
    }

    @Test fun `a doubtful result can be used all the same or removed`() {
        show(FollowVoiceState(open = true, alignment = alignment("doubtful", matched = 0.62)))
        rule.onNodeWithText(string(R.string.follow_doubtful, 62)).assertIsDisplayed()
        rule.onNodeWithTag(FollowVoiceTags.ACCEPT).performClick()
        rule.onNodeWithTag(FollowVoiceTags.REMOVE).performClick()
        assertEquals(listOf("accept", "remove"), calls)
    }

    @Test fun `a button is off while its action is on the way`() {
        show(FollowVoiceState(open = true, alignment = alignment("done", matched = 0.97), busy = true))
        rule.onNodeWithTag(FollowVoiceTags.REMOVE).assertIsNotEnabled()
    }

    @Test fun `the entry is among the admin's tools`() {
        val sections = gearSections(admin = true, personal = true, hidden = false, hasReview = false, followVoice = true)
        assertTrue(GearEntry.FollowVoice in sections.admin)
    }
}
