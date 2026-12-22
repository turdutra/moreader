package app.moreader.ui

import androidx.activity.ComponentDialog
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.click
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import app.moreader.R
import app.moreader.data.journal.ClipRefusal
import app.moreader.data.journal.ClipResult
import app.moreader.support.string
import app.moreader.ui.clippings.PendingClip
import app.moreader.ui.clippings.SaveClipSheet
import app.moreader.ui.clippings.SaveSheetTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.CompletableDeferred
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowDialog

@Config(qualifiers = "en-rUS-w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class SaveSheetTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val notes = mutableListOf<String>()
    private var done = 0
    private var result: ClipResult = ClipResult.Saved("id")

    private fun show(clip: PendingClip = PendingClip.Moment(1, 65.0, 30.0)) =
        rule.setContent {
            MoreaderTheme {
                SaveClipSheet(clip, {
                    notes += it
                    CompletableDeferred(result)
                }, onDone = { done++ })
            }
        }

    @Test fun `save is one tap away and takes the note`() {
        show()
        rule.onNodeWithText("1:05 · 30 s").assertIsDisplayed()
        rule.onNodeWithTag(SaveSheetTags.SAVE).performClick()
        rule.waitForIdle()
        assertEquals(listOf(""), notes)
        assertEquals(1, done)
    }

    @Test fun `a refused save keeps the sheet and the words`() {
        result = ClipResult.Refused(ClipRefusal.TooMany)
        show(PendingClip.Page(1, 2))
        rule.onNodeWithTag(SaveSheetTags.NOTE).performTextInput("keep me")
        rule.onNodeWithTag(SaveSheetTags.SAVE).performClick()
        rule.onNodeWithText(string(R.string.clipping_failed_too_many)).assertIsDisplayed()
        rule.onNodeWithTag(SaveSheetTags.NOTE).assertTextContains("keep me")
        assertEquals(0, done)
    }

    @Test fun `cancel asks before it drops typed words`() {
        show()
        rule.onNodeWithTag(SaveSheetTags.NOTE).performTextInput("words")
        rule.onNodeWithTag(SaveSheetTags.CANCEL).performClick()
        rule.onNodeWithText(string(R.string.draft_discard_title)).assertIsDisplayed()
        rule.onNodeWithTag("draft-keep").performClick()
        rule.onNodeWithTag(SaveSheetTags.NOTE).assertTextContains("words")
        rule.onNodeWithTag(SaveSheetTags.CANCEL).performClick()
        rule.onNodeWithTag("draft-discard").performClick()
        assertEquals(1, done)
        assertEquals(emptyList<String>(), notes)
    }

    @Test fun `typed words survive a rotation`() {
        val restore = StateRestorationTester(rule)
        restore.setContent {
            MoreaderTheme { SaveClipSheet(PendingClip.Page(1, 0), { CompletableDeferred(ClipResult.Saved("id")) }, onDone = {}) }
        }
        rule.onNodeWithTag(SaveSheetTags.NOTE).performTextInput("words")
        restore.emulateSavedInstanceStateRestore()
        rule.onNodeWithTag(SaveSheetTags.NOTE).assertTextContains("words")
    }

    private fun back() {
        rule.runOnUiThread { (ShadowDialog.getLatestDialog() as ComponentDialog).onBackPressedDispatcher.onBackPressed() }
        rule.waitForIdle()
    }

    private fun tapOutside() {
        rule.onAllNodes(isRoot()).onLast().performTouchInput { click(Offset(5f, 5f)) }
        rule.waitForIdle()
    }

    private fun swipe() {
        rule.onNodeWithTag(SaveSheetTags.ROOT).performTouchInput { swipeDown() }
        rule.waitForIdle()
    }

    @Test fun `back closes an empty sheet`() {
        show()
        back()
        assertEquals(1, done)
    }

    @Test fun `a tap outside closes an empty sheet`() {
        show()
        tapOutside()
        assertEquals(1, done)
    }

    @Test fun `a swipe closes an empty sheet`() {
        show()
        swipe()
        assertEquals(1, done)
    }

    @Test fun `back, a tap outside or a swipe leaves a note where it is`() {
        show()
        rule.onNodeWithTag(SaveSheetTags.NOTE).performTextInput("words")
        back()
        tapOutside()
        swipe()
        rule.onNodeWithTag(SaveSheetTags.NOTE).assertIsDisplayed().assertTextContains("words")
        assertEquals(0, done)
    }

    @Test fun `a sheet made again waits for the save that runs and cannot be left meanwhile`() {
        val running = CompletableDeferred<ClipResult>()
        var started = false
        val restore = StateRestorationTester(rule)
        restore.setContent {
            MoreaderTheme {
                SaveClipSheet(
                    PendingClip.Page(1, 0),
                    save = {
                        started = true
                        running
                    },
                    running = { running.takeIf { started } },
                    onDone = { done++ },
                )
            }
        }
        rule.onNodeWithTag(SaveSheetTags.SAVE).performClick()
        restore.emulateSavedInstanceStateRestore()
        rule.onNodeWithTag(SaveSheetTags.SAVE).assertIsNotEnabled()
        rule.onNodeWithTag(SaveSheetTags.CANCEL).assertIsNotEnabled()
        back()
        assertEquals(0, done)
        running.complete(ClipResult.Saved("id"))
        rule.waitForIdle()
        assertEquals(1, done)
    }

    @Config(qualifiers = "en-rUS-w891dp-h360dp-land")
    @Test
    fun `save shows without scrolling on a low screen with a long quote`() {
        val locator = buildJsonObject { put("text", buildJsonObject { put("highlight", "a long line ".repeat(200)) }) }
        show(PendingClip.Quote(1, locator))
        rule.onNodeWithTag(SaveSheetTags.SAVE).assertIsDisplayed()
    }
}
