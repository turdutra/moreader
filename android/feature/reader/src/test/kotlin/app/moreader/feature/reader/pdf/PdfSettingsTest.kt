package app.moreader.feature.reader.pdf

import androidx.activity.ComponentActivity
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.ReaderSettingsContent
import app.moreader.feature.reader.ReaderSettingsTags
import app.moreader.feature.reader.ReaderTags
import app.moreader.feature.reader.SimplePdfNotice
import app.moreader.feature.reader.prefs.DataStoreReaderPrefsStore
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReadingFlow
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PdfSettingsTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    private val picked = mutableListOf<Boolean>()

    private fun show(simple: Boolean?) {
        compose.setContent {
            ReaderSettingsContent(ReaderPrefs(), BookFormat.Pdf, false, {}, simplePdf = simple, onSimplePdf = { picked += it })
        }
    }

    private val flow = ReaderSettingsTags.flow(ReadingFlow.Scrolled)

    @Test
    fun `a phone without the new view sees no switch`() {
        show(null)
        compose.onNodeWithTag(ReaderSettingsTags.SIMPLE_PDF).assertDoesNotExist()
        compose.onNodeWithTag(flow).assertExists()
    }

    @Test
    fun `the new view is the default, which has no pages to flip through`() {
        show(false)
        compose.onNodeWithTag(flow).assertDoesNotExist()
        compose
            .onNodeWithTag(ReaderSettingsTags.SIMPLE_PDF)
            .performScrollTo()
            .assertIsOff()
            .performClick()
        assertEquals(listOf(true), picked)
        assertEquals(false, ReaderPrefs().simplePdfView)
        assertEquals(false, DataStoreReaderPrefsStore.decode("""{"theme":"Sepia"}""").simplePdfView)
    }

    @Test
    fun `the simple view keeps its settings, and the way back`() {
        show(true)
        compose.onNodeWithTag(flow).assertExists()
        compose
            .onNodeWithTag(ReaderSettingsTags.SIMPLE_PDF)
            .performScrollTo()
            .assertIsOn()
            .performClick()
        assertEquals(listOf(false), picked)
    }

    @Test
    fun `the notice offers the new view again`() {
        var again = 0
        compose.setContent { SimplePdfNotice(onTryAgain = { again++ }, onClose = {}) }
        compose.onNodeWithTag(ReaderTags.TRY_NEW_PDF).performClick()
        assertEquals(1, again)
    }
}
