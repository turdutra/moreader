package app.moreader.feature.reader

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.fragment.app.FragmentActivity
import app.moreader.feature.reader.marks.HighlightColor
import app.moreader.feature.reader.marks.ReaderMark
import app.moreader.feature.reader.marks.ReaderNotes
import app.moreader.feature.reader.marks.ReaderSelection
import app.moreader.feature.reader.prefs.ReaderPrefs
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private class FakeNotes : ReaderNotes {
    override val marks = MutableStateFlow<List<ReaderMark>>(emptyList())
    val calls = mutableListOf<String>()

    override suspend fun highlight(
        locator: JsonObject,
        color: HighlightColor,
        note: String?,
    ): String? {
        calls += "highlight ${color.wire} $note"
        return null
    }

    override suspend fun bookmark(locator: JsonObject): String? {
        calls += "bookmark"
        marks.value = marks.value + ReaderMark("bm-1", false, locator, HighlightColor.Yellow, null)
        return null
    }

    override suspend fun edit(
        id: String,
        color: HighlightColor?,
        note: String?,
    ) {
        calls += "edit $id ${color?.wire} $note"
    }

    override suspend fun remove(id: String) {
        calls += "remove $id"
        marks.value = marks.value.filterNot { it.id == id }
    }

    override fun export() {
        calls += "export"
    }
}

@Config(qualifiers = "w411dp-h891dp")
// Without native graphics a text field in a dialog never lets Compose go idle under Robolectric.
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@RunWith(RobolectricTestRunner::class)
class Reader2UiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createAndroidComposeRule<FragmentActivity>()

    private val notes = FakeNotes()

    private fun show() {
        rule.setContent {
            BookReader(
                book = ReaderBook(TestFiles.resource("fixtures/mini.epub"), BookFormat.Epub, "Mini Book"),
                start = null,
                prefs = ReaderPrefs(),
                onPrefsChange = {},
                onPosition = {},
                onFlush = {},
                onExit = {},
                notes = notes,
            )
        }
    }

    private fun exists(tag: String) = rule.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()

    @Test fun `bookmarks are toggled from the top bar and listed with export`() {
        show()
        rule.waitUntil(10_000) { exists(ReaderTags.BOOKMARK) }
        rule.onNodeWithTag(ReaderTags.BOOKMARK).performClick()
        rule.waitUntil(5_000) { notes.marks.value.isNotEmpty() }
        rule.onNodeWithTag(ReaderTags.MARKS).performClick()
        rule.onNodeWithTag(MarkTags.row("bm-1")).assertIsDisplayed()
        rule.onNodeWithTag(MarkTags.EXPORT).performClick()
        assertEquals("export", notes.calls.last())
    }

    @Test fun `a mark is edited and deleted from the list`() {
        notes.marks.value =
            listOf(
                ReaderMark(
                    "hl-1",
                    true,
                    Json.parseToJsonElement("""{"href":"OEBPS/ch1.xhtml","text":{"highlight":"a fine line"}}""") as JsonObject,
                    HighlightColor.Pink,
                    null,
                ),
            )
        show()
        rule.waitUntil(10_000) { exists(ReaderTags.MARKS) }
        rule.onNodeWithTag(ReaderTags.MARKS).performClick()
        rule.onNodeWithText("a fine line").assertIsDisplayed()
        rule.onNodeWithTag(MarkTags.edit("hl-1")).performClick()
        rule.onNodeWithTag(MarkTags.color(HighlightColor.Green)).performClick()
        rule.onNodeWithTag(MarkTags.NOTE_FIELD).performTextInput("why")
        rule.onNodeWithTag(MarkTags.SAVE).performClick()
        rule.waitUntil(5_000) { notes.calls.isNotEmpty() }
        assertEquals("edit hl-1 green why", notes.calls.last())
        rule.onNodeWithTag(MarkTags.remove("hl-1")).performClick()
        rule.waitUntil(5_000) { notes.calls.last() == "remove hl-1" }
    }

    @Test fun `a book can be searched from the bottom bar`() {
        show()
        rule.waitUntil(10_000) { exists(ReaderTags.SEARCH) }
        rule.onNodeWithTag(ReaderTags.SEARCH).performClick()
        rule.onNodeWithTag(SearchTags.FIELD).performTextInput("chapter")
        rule.onNodeWithTag(SearchTags.GO).performClick()
        rule.waitUntil(15_000) { exists(SearchTags.hit(0)) }
    }

    private val asked = mutableListOf<String>()

    private fun selection(text: String) = ReaderSelection(text, JsonObject(emptyMap()), lowerHalf = false)

    private fun lookup(translatable: Boolean = true) =
        SelectionLookup(canTranslate = { translatable }) { translate, text, language ->
            val answer = "${if (translate) "translate" else "look up"} $text in $language"
            LaunchedEffect(answer) { asked += answer }
            androidx.compose.material3.Text(answer)
        }

    @Test fun `the panel over a selection highlights, takes notes and opens nothing by itself`() {
        val picked = mutableListOf<String>()
        rule.setContent {
            SelectionPanel(
                selection = selection("kicked the bucket"),
                language = "en",
                onHighlight = { picked += it.wire },
                onNote = { picked += "note" },
                onClose = { picked += "close" },
                lookup = lookup(),
            )
        }
        rule.onNodeWithTag(SelectionTags.color(HighlightColor.Blue)).performClick()
        rule.onNodeWithTag(SelectionTags.NOTE).performClick()
        rule.onNodeWithTag(SelectionTags.CLOSE).performClick()
        rule.waitForIdle()
        assertEquals(listOf("blue", "note", "close"), picked)
        assertEquals(emptyList<String>(), asked)
        rule.onNodeWithTag(SelectionTags.LOOKUP).assert(SemanticsMatcher.keyIsDefined(SemanticsActions.Expand))
    }

    @Test fun `look up and translate open one at a time and the next selection starts closed`() {
        var text by mutableStateOf("bucket")
        rule.setContent {
            SelectionPanel(selection(text), "en", onHighlight = null, onNote = null, onClose = {}, lookup = lookup())
        }
        rule.onNodeWithTag(SelectionTags.LOOKUP).performClick()
        rule.onNodeWithText("look up bucket in en").assertIsDisplayed()
        rule.onNodeWithTag(SelectionTags.LOOKUP).assert(SemanticsMatcher.keyIsDefined(SemanticsActions.Collapse))

        rule.onNodeWithTag(SelectionTags.TRANSLATE).performClick()
        rule.onNodeWithText("translate bucket in en").assertIsDisplayed()
        rule.onNodeWithText("look up bucket in en").assertDoesNotExist()
        rule.onNodeWithTag(SelectionTags.LOOKUP).assert(SemanticsMatcher.keyIsDefined(SemanticsActions.Expand))

        rule.onNodeWithTag(SelectionTags.TRANSLATE).performClick()
        rule.onNodeWithText("translate bucket in en").assertDoesNotExist()

        rule.onNodeWithTag(SelectionTags.TRANSLATE).performClick()
        rule.runOnIdle { text = "kick the bucket" }
        rule.onNodeWithText("translate", substring = true).assertDoesNotExist()
        rule.onNodeWithText("look up", substring = true).assertDoesNotExist()
        assertEquals(listOf("look up bucket in en", "translate bucket in en", "translate bucket in en"), asked)
    }

    @Test fun `a long selection has translate and no look up`() {
        var text by mutableStateOf("bucket")
        rule.setContent {
            val app = lookup()
            val short = SelectionLookup(app.canTranslate, { words, _ -> words.split(" ").size <= 3 }, panel = app.panel)
            SelectionPanel(selection(text), "en", onHighlight = null, onNote = null, onClose = {}, lookup = short)
        }
        rule.onNodeWithTag(SelectionTags.LOOKUP).assertIsDisplayed()
        rule.runOnIdle { text = "he kicked the bucket" }
        rule.onNodeWithTag(SelectionTags.LOOKUP).assertDoesNotExist()
        rule.onNodeWithTag(SelectionTags.TRANSLATE).assertIsDisplayed()
        rule.onNodeWithTag(SelectionTags.COPY).assertIsDisplayed()
    }

    @Test fun `the pressed button stays where it is when its result opens`() {
        var lowerHalf by mutableStateOf(false)
        rule.setContent {
            Box(Modifier.fillMaxSize()) {
                SelectionPanel(
                    selection("bucket").copy(lowerHalf = lowerHalf),
                    "en",
                    onHighlight = null,
                    onNote = null,
                    onClose = {},
                    modifier = Modifier.align(if (lowerHalf) Alignment.TopCenter else Alignment.BottomCenter),
                    lookup = lookup(),
                )
            }
        }
        for (low in listOf(false, true)) {
            rule.runOnIdle { lowerHalf = low }
            val before = rule.onNodeWithTag(SelectionTags.LOOKUP).getBoundsInRoot().top
            rule.onNodeWithTag(SelectionTags.LOOKUP).performClick()
            rule.onNodeWithText("look up bucket in en").assertIsDisplayed()
            assertEquals(before, rule.onNodeWithTag(SelectionTags.LOOKUP).getBoundsInRoot().top)
            rule.onNodeWithTag(SelectionTags.LOOKUP).performClick()
        }
    }

    @Test fun `translate is left out where it cannot work`() {
        rule.setContent {
            SelectionPanel(selection("bucket"), "pt", null, null, onClose = {}, lookup = lookup(translatable = false))
        }
        rule.onNodeWithTag(SelectionTags.LOOKUP).assertIsDisplayed()
        rule.onNodeWithTag(SelectionTags.TRANSLATE).assertDoesNotExist()
    }
}
