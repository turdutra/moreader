package app.moreader.ui

import android.content.Context
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.outbox.GivenUp
import app.moreader.support.PlainTestApplication
import app.moreader.support.await
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.common.GivenUpNotice
import app.moreader.ui.common.GivenUpTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class)
class GivenUpNoticeTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    // Left open: the screen may still read it on Room's own thread when the test ends.
    private val db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
    private val givenUp = GivenUp(db.journal())

    @Test fun `what was given up is said by kind, until it is answered`() {
        rule.setContent { MoreaderTheme { GivenUpNotice(givenUp, 1) } }
        rule.onNodeWithText(string(R.string.given_up_title)).assertDoesNotExist()

        runBlocking { for (kind in listOf("review_put", "read_update", "collection_create")) givenUp.add(1, kind) }

        rule.waitForText(string(R.string.given_up_line, string(R.string.given_up_reviews), 2))
        rule.onNodeWithText(string(R.string.given_up_line, string(R.string.tab_folders), 1)).assertIsDisplayed()
        rule.onNodeWithTag(GivenUpTags.OK).performClick()
        rule.await { rule.onAllNodesWithText(string(R.string.given_up_title)).fetchSemanticsNodes().isEmpty() }
        assertTrue(runBlocking { givenUp.observe(1).first() }.isEmpty())
    }
}
