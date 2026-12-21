package app.moreader.feature.reader

import androidx.compose.ui.test.assertIsDisplayed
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

    @Test fun `the panel over a selection highlights, takes notes and shows the lookup of exactly the selection`() {
        val picked = mutableListOf<String>()
        rule.setContent {
            SelectionPanel(
                selection = ReaderSelection("kicked the bucket", JsonObject(emptyMap()), lowerHalf = false),
                language = "en",
                onHighlight = { picked += it.wire },
                onNote = { picked += "note" },
                onClose = { picked += "close" },
                lookup = { text, language -> androidx.compose.material3.Text("look up $text in $language") },
            )
        }
        rule.onNodeWithText("look up kicked the bucket in en").assertIsDisplayed()
        rule.onNodeWithTag(SelectionTags.color(HighlightColor.Blue)).performClick()
        rule.onNodeWithTag(SelectionTags.NOTE).performClick()
        rule.onNodeWithTag(SelectionTags.CLOSE).performClick()
        rule.onNodeWithTag(SelectionTags.LOOKUP).performClick()
        rule.onNodeWithText("look up kicked the bucket in en").assertDoesNotExist()
        assertEquals(listOf("blue", "note", "close"), picked)
    }
}
