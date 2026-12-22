package app.moreader.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.moreader.R
import app.moreader.data.model.Candidate
import app.moreader.data.repo.LoadError
import app.moreader.support.string
import app.moreader.ui.identify.IdentifyActions
import app.moreader.ui.identify.IdentifyScreen
import app.moreader.ui.identify.IdentifyState
import app.moreader.ui.identify.IdentifyTags
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The "Identify" screen: what it shows of a result, the confirmations and the errors in words. */
@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class IdentifyUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val log = mutableListOf<String>()
    private val dune = Candidate("openlibrary", "A", "Dune", null, listOf("Frank Herbert"), 1965, null)
    private var state by mutableStateOf(IdentifyState(candidates = listOf(dune), busy = false))

    private val actions =
        IdentifyActions(
            onTitle = { log += "title=$it" },
            onAuthor = {},
            onIsbn = {},
            onSearch = { log += "search" },
            onChoose = { state = state.copy(confirm = it) },
            onApply = { log += "apply=${state.confirm?.externalId}" },
            onAskNoMatch = { state = state.copy(confirmNoMatch = true) },
            onNoMatch = { log += "no-match" },
            onDismiss = { state = state.copy(confirm = null, confirmNoMatch = false) },
        )

    private fun show() =
        rule.setContent {
            MoreaderTheme { IdentifyScreen(state, "Dune", "Frank Herbert", "", actions, onBack = { log += "back" }) }
        }

    @Test fun `the form is filled in and a result shows its title, author, year and source`() {
        show()
        rule.onNodeWithTag(IdentifyTags.TITLE).assertTextContains("Dune")
        rule.onNodeWithTag(IdentifyTags.AUTHOR).assertTextContains("Frank Herbert")
        rule.onNodeWithTag(IdentifyTags.ISBN).assertTextContains(string(R.string.identify_field_isbn))
        rule.onNodeWithText(string(R.string.identify_suggested)).assertIsDisplayed()
        rule.onNodeWithText("1965 · Open Library", useUnmergedTree = true).assertIsDisplayed()
        rule.onNodeWithTag(IdentifyTags.SEARCH).performClick()
        assertEquals(listOf("search"), log)
    }

    @Test fun `a result is applied only after confirming`() {
        show()
        rule.onNodeWithTag(IdentifyTags.candidate(dune)).performClick()
        rule.onNodeWithText(string(R.string.identify_confirm_body, "Dune")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.cancel)).performClick()
        rule.onNodeWithTag(IdentifyTags.CONFIRM).assertDoesNotExist()
        assertEquals(emptyList<String>(), log)
        rule.onNodeWithTag(IdentifyTags.candidate(dune)).performClick()
        rule.onNodeWithTag(IdentifyTags.CONFIRM).performClick()
        assertEquals(listOf("apply=A"), log)
    }

    @Test fun `none of these asks first`() {
        show()
        rule.onNodeWithTag(IdentifyTags.NO_MATCH).performClick()
        rule.onNodeWithText(string(R.string.identify_none_body)).assertIsDisplayed()
        rule.onNodeWithTag(IdentifyTags.NO_MATCH_CONFIRM).performClick()
        assertEquals(listOf("no-match"), log)
    }

    @Test fun `nothing found and errors are said in words`() {
        state = IdentifyState(candidates = emptyList(), searched = true, busy = false, problems = listOf("googlebooks: down"))
        show()
        rule.onNodeWithText(string(R.string.identify_nothing)).assertIsDisplayed()
        rule.onNodeWithText("googlebooks: down").assertIsDisplayed()

        state = state.copy(error = LoadError.Server(429, "rate_limited", "x", 42))
        rule.onNodeWithTag(IdentifyTags.ERROR).assertTextContains("42 seconds", substring = true)
        state = state.copy(error = LoadError.Server(409, "lookups_disabled", "x", null))
        rule.onNodeWithTag(IdentifyTags.ERROR).assertTextContains(string(R.string.identify_error_lookups_disabled))
        state = state.copy(error = LoadError.Offline)
        rule.onNodeWithTag(IdentifyTags.ERROR).assertTextContains(string(R.string.error_offline))
    }

    @Test fun `a comic in a series has no ISBN and says the change is for all volumes`() {
        state = state.copy(comic = true, inSeries = true)
        show()
        rule.onNodeWithTag(IdentifyTags.ISBN).assertDoesNotExist()
        rule.onNodeWithText("This changes all volumes of the series.").assertIsDisplayed()
    }
}
