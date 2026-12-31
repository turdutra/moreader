package app.moreader.ui

import androidx.activity.ComponentDialog
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.moreader.R
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.PlainTestApplication
import app.moreader.support.await
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.common.RestoredNotice
import app.moreader.ui.common.RestoredTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowDialog

/** The one question after the server was restored from an older copy (ADR 0038). */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class)
class RestoredNoticeTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))

        fun feed(
            time: Long,
            reviews: String,
            restored: String,
        ) = """{"server_time":$time,"reviews":[$reviews],"reads":[],"collections":[],"collection_works":[],"hidden_works":[],""" +
            """"annotations":[]$restored}"""

        fun review(work: Long) = """{"work_id":$work,"body":"b","private":true,"created_at":1500,"updated_at":1500,"deleted":false}"""
        runBlocking {
            fake.json("GET", "/api/v1/progress", """{"server_time":2000,"progress":[]}""")
            fake.json("GET", "/api/v1/me/changes", feed(2000, review(6) + "," + review(25), ""))
            a.sync.sync()
            fake.json("GET", "/api/v1/me/changes", feed(3000, "", ""","restored":{"known_until":1000,"known_item":50,"known_work":20}"""))
            a.sync.sync()
        }
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private fun show() {
        rule.setContent { MoreaderTheme { RestoredNotice(a.lost) } }
        rule.waitForText(string(R.string.given_up_line, string(R.string.given_up_reviews), 2))
    }

    private fun gone() = rule.await { rule.onAllNodesWithText(string(R.string.restored_title)).fetchSemanticsNodes().isEmpty() }

    @Test fun `it says what only this phone has, and sends it`() {
        show()
        rule.onNodeWithText(string(R.string.restored_title)).assertIsDisplayed()
        rule.onNodeWithTag(RestoredTags.SEND).performClick()
        gone()
        rule.await {
            runBlocking {
                a.db
                    .outbox()
                    .all(1, 7)
                    .any { it.kind == "review_put" }
            }
        }
    }

    @Test fun `or leaves it out`() {
        show()
        rule.onNodeWithTag(RestoredTags.LEAVE).performClick()
        gone()
        assertNull(runBlocking { a.lost.observe().first() })
        assertNull(
            runBlocking {
                a.db
                    .outbox()
                    .all(1, 7)
                    .firstOrNull()
            },
        )
    }

    @Test fun `waved away it answers nothing`() {
        show()
        rule.runOnUiThread { (ShadowDialog.getLatestDialog() as ComponentDialog).onBackPressedDispatcher.onBackPressed() }
        gone()
        assertNotNull(runBlocking { a.lost.observe().first() })
    }
}
