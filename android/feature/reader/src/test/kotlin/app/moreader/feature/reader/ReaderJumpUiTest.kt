package app.moreader.feature.reader

import androidx.activity.ComponentActivity
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.web.TocEntry
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The way back in the bottom bar and the sheet of a note, with an engine that only says where it is. */
@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class ReaderJumpUiTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createAndroidComposeRule<ComponentActivity>()

    private fun at(fraction: Double) = BookPosition("ch1.xhtml", totalProgression = fraction)

    private val session =
        ReaderSession(BookFormat.Epub, "A Book").apply {
            position = at(0.1)
            fraction = 0.1f
            commands =
                object : ReaderCommands {
                    override fun next() = Unit

                    override fun previous() = Unit

                    override fun goTo(entry: TocEntry) = Unit

                    override fun goToFraction(fraction: Float) = goTo(at(fraction.toDouble()))

                    override fun goTo(position: BookPosition) {
                        this@apply.position = position
                        fraction = position.totalProgression!!.toFloat()
                    }
                }
        }

    @Test fun `the slider jumps, and the bar offers the way back until it is taken`() {
        rule.setContent { BottomBar(session, onSearch = null, onMarks = null, onReadAloud = null) }
        rule.onNodeWithTag(ReaderTags.WAY_BACK).assertDoesNotExist()
        rule.onNodeWithTag(ReaderTags.SLIDER).performSemanticsAction(SemanticsActions.SetProgress) { assertTrue(it(0.95f)) }
        rule.waitForIdle()
        assertTrue("moved: ${session.position}", session.position!!.totalProgression!! > 0.9)
        rule.onNodeWithTag(ReaderTags.WAY_BACK).assertIsDisplayed().performClick()
        rule.waitForIdle()
        assertEquals(at(0.1), session.position)
        rule.onNodeWithTag(ReaderTags.WAY_BACK).assertDoesNotExist()
    }

    @Test fun `a note is read in place, or gone to when it has a place`() {
        var closed = 0
        var gone = 0
        rule.setContent { NoteSheet(BookNote("The note.", go = { gone++ }), onClose = { closed++ }) }
        rule.onNodeWithText("The note.").assertIsDisplayed()
        rule.onNodeWithTag(ReaderTags.GO_TO_NOTE).performClick()
        assertEquals(1, gone)
        assertEquals(1, closed)
    }

    @Test fun `a note the page does not show has no place to go to`() {
        rule.setContent { NoteSheet(BookNote("The note.", go = null), onClose = {}) }
        rule.onNodeWithText("The note.").assertIsDisplayed()
        rule.onNodeWithTag(ReaderTags.GO_TO_NOTE).assertDoesNotExist()
    }

    @Test fun `a clipping is gone to once, not again when the reader is drawn anew`() {
        val gone = mutableListOf<String>()
        session.loading = false
        session.commands =
            object : ReaderCommands by session.commands!! {
                override fun goToMark(mark: ReaderMark) {
                    gone += mark.id
                }
            }
        val spot = Json.parseToJsonElement("""{"href":"ch1.xhtml","text":{"highlight":"a fine line"}}""") as JsonObject
        val drawn = StateRestorationTester(rule)
        drawn.setContent { spotMark(session, spot) }
        rule.waitUntil(5_000) { gone.isNotEmpty() }
        rule.mainClock.advanceTimeBy(5_000)
        // The phone is turned, or another screen came and went: who read on from there stays where they are.
        drawn.emulateSavedInstanceStateRestore()
        rule.mainClock.advanceTimeBy(5_000)
        rule.waitForIdle()
        assertEquals(1, gone.size)
    }
}
