package app.moreader.ui

import android.content.Context
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.model.Role
import app.moreader.data.model.UserInfo
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.LibraryRepository
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.TestHttp
import app.moreader.support.await
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.detail.DetailTags
import app.moreader.ui.theme.MoreaderTheme
import org.junit.After
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The signed-in app on a scripted server: phone navigation and the tablet's list-detail layout. */
@RunWith(RobolectricTestRunner::class)
class SignedInRootTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val fake = FakeServer()
    private lateinit var db: MoreaderDatabase
    private var signOuts = 0

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
        fake.json("GET", "/api/v1/works", Json.page(2, 0, Json.work(1, "Dune", "Frank Herbert"), Json.work(2, "Emma", "Jane Austen")))
        fake.json("GET", "/api/v1/continue", "[]")
        fake.json("GET", "/api/v1/works/1", detail(1, "Dune"))
        fake.json("GET", "/api/v1/works/2", detail(2, "Emma"))
        fake.start()
    }

    @After fun tearDown() {
        db.close()
        fake.stop()
    }

    private fun detail(
        id: Int,
        title: String,
    ) = """{"id":$id,"title":"$title","authors":[{"id":1,"name":"Someone","role":"author"}],"items":[],"locked_fields":[],""" +
        """"created_at":1,"updated_at":2,"description":"About $title."}"""

    private fun show() {
        val session = ActiveSession(1, "Test shelf", fake.baseUrl, UserInfo(7, "arthur", Role.Admin), "Pixel")
        val http = TestHttp(listOf(fake.baseUrl))
        rule.setContent {
            MoreaderTheme {
                SignedInRoot(
                    session = session,
                    createRepository = { LibraryRepository(session, http.api(fake.baseUrl), db, onUnauthorized = {}) },
                    onSignOut = { signOuts++ },
                )
            }
        }
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `on a phone a tap opens the detail full screen and back returns to the grid`() {
        show()
        rule.waitForText("Dune")
        rule.onNodeWithText(string(R.string.select_book)).assertDoesNotExist()
        rule.onNodeWithTag("work-1").performClick()

        rule.waitForText("About Dune.")
        rule.onNodeWithTag(DetailTags.TITLE).assertIsDisplayed()
        rule.onNodeWithText("Emma").assertDoesNotExist() // the grid is not on screen any more

        rule.onNodeWithContentDescription(string(R.string.back)).performClick()
        rule.waitForText("Emma")
    }

    @Test
    @Config(qualifiers = "w1000dp-h700dp")
    fun `on a tablet the list and the detail are side by side`() {
        show()
        rule.waitForText("Dune")
        rule.onNodeWithText(string(R.string.select_book)).assertIsDisplayed()

        rule.onNodeWithTag("work-1").performClick()
        rule.waitForText("About Dune.")
        // the grid is still there, so the next book is one tap away
        rule.onNodeWithText("Emma").assertIsDisplayed()
        rule.onNodeWithContentDescription(string(R.string.back)).assertDoesNotExist()

        rule.onNodeWithTag("work-2").performClick()
        rule.waitForText("About Emma.")
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `the account menu signs out`() {
        show()
        rule.waitForText("Dune")
        rule.onNodeWithContentDescription(string(R.string.menu_account)).performClick()
        rule.onNodeWithText(string(R.string.menu_signed_in_as, "arthur")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.menu_sign_out)).performClick()
        rule.await { signOuts == 1 }
    }
}
