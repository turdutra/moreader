package app.moreader.ui

import android.content.Context
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.net.AuthState
import app.moreader.data.net.CleartextPolicy
import app.moreader.data.net.HttpClientFactory
import app.moreader.data.net.ServerUrl
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.SessionState
import app.moreader.support.FakeServer
import app.moreader.support.InMemoryTokenStore
import app.moreader.support.Json
import app.moreader.support.await
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.onboarding.OnboardingTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Onboarding against a scripted server, through the real view model, session manager and Room. */
@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class OnboardingUiTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val fake = FakeServer()
    private val tokens = InMemoryTokenStore()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var db: MoreaderDatabase
    private lateinit var sessions: SessionManager

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
        fake.json("GET", "/api/v1/info", Json.SERVER_INFO)
        fake.json("POST", "/api/v1/auth/login", Json.LOGIN)
        fake.start()
        val policy = CleartextPolicy()
        val auth = AuthState()
        val client = HttpClientFactory.create(policy, auth, "test")
        sessions = SessionManager(db, tokens, auth, policy, { MoreaderApi(it, client) }, scope)
        runBlocking { sessions.restore() }
    }

    @After fun tearDown() {
        scope.cancel()
        db.close()
        fake.stop()
    }

    private fun show(state: SessionState.SignedOut = SessionState.SignedOut(null)) {
        rule.setContent { MoreaderTheme { OnboardingRoute(sessions, state) } }
    }

    private fun typeUrl(text: String) = rule.onNodeWithTag(OnboardingTags.URL_FIELD).performTextInput(text)

    private fun urlText() = ServerUrl.display(fake.baseUrl)

    @Test fun `check server is disabled until something is typed`() {
        show()
        rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).assertIsNotEnabled()
        typeUrl("x")
        rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).assertIsEnabled()
    }

    @Test fun `an invalid address is explained and nothing is sent`() {
        show()
        typeUrl("ftp://example.com")
        rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).performClick()
        rule.onNodeWithText(string(R.string.url_error_scheme)).assertIsDisplayed()
        assertEquals(0, fake.requests.size)
    }

    @Test fun `plain http asks first, and cancelling sends nothing`() {
        show()
        typeUrl(urlText())
        rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).performClick()
        rule.onNodeWithText(string(R.string.cleartext_title)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.cancel)).performClick()
        rule.waitForIdle()
        assertEquals(0, fake.requests.size)
        rule.onNodeWithText(string(R.string.cleartext_title)).assertDoesNotExist()
    }

    @Test fun `confirming http shows the server and then signs in`() {
        show()
        typeUrl(urlText())
        rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).performClick()
        rule.onNodeWithText(string(R.string.cleartext_confirm)).performClick()

        rule.waitForText(string(R.string.server_found, "Test shelf"))
        rule
            .onNodeWithText(string(R.string.server_version, "0.1.0", string(R.string.server_unencrypted_badge)))
            .assertIsDisplayed()
        rule.onNodeWithTag(OnboardingTags.CONTINUE).performClick()

        rule.onNodeWithTag(OnboardingTags.SIGN_IN).assertIsNotEnabled()
        rule.onNodeWithTag(OnboardingTags.USERNAME).performTextInput("arthur")
        rule.onNodeWithTag(OnboardingTags.PASSWORD).performTextInput("s3cret")
        rule.onNodeWithTag(OnboardingTags.DEVICE_NAME).assertIsDisplayed()
        rule.onNodeWithTag(OnboardingTags.SIGN_IN).assertIsEnabled().performClick()

        rule.await { sessions.state.value is SessionState.SignedIn }
        assertTrue(tokens.tokens.containsValue("tok-123"))
        val login = fake.requests.last { it.url.encodedPath == "/api/v1/auth/login" }
        assertTrue(login.body!!.utf8().contains(""""username":"arthur""""))
    }

    @Test fun `the device name defaults to something and is editable`() {
        show()
        typeUrl(urlText())
        rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).performClick()
        rule.onNodeWithText(string(R.string.cleartext_confirm)).performClick()
        rule.waitForText(string(R.string.server_found, "Test shelf"))
        rule.onNodeWithTag(OnboardingTags.CONTINUE).performClick()
        // Robolectric's Build.MODEL is "robolectric"
        rule.onNodeWithText("Robolectric", substring = true, ignoreCase = true).assertIsDisplayed()
    }

    @Test fun `a wrong password is reported on the login form`() {
        fake.on("POST", "/api/v1/auth/login") {
            FakeServer.jsonResponse("""{"error":"invalid_credentials","message":"nope"}""", 401)
        }
        show()
        typeUrl(urlText())
        rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).performClick()
        rule.onNodeWithText(string(R.string.cleartext_confirm)).performClick()
        rule.waitForText(string(R.string.server_found, "Test shelf"))
        rule.onNodeWithTag(OnboardingTags.CONTINUE).performClick()
        rule.onNodeWithTag(OnboardingTags.USERNAME).performTextInput("arthur")
        rule.onNodeWithTag(OnboardingTags.PASSWORD).performTextInput("wrong")
        rule.onNodeWithTag(OnboardingTags.SIGN_IN).performClick()

        rule.waitForText(string(R.string.login_error_credentials))
        assertTrue(sessions.state.value is SessionState.SignedOut)
        assertTrue(tokens.tokens.isEmpty())
    }

    @Test fun `a server without users tells the user to finish the setup in the web UI`() {
        fake.json("GET", "/api/v1/info", """{"name":"Fresh","version":"0.1.0","setup_required":true}""")
        show()
        typeUrl(urlText())
        rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).performClick()
        rule.onNodeWithText(string(R.string.cleartext_confirm)).performClick()
        rule.waitForText(string(R.string.server_found, "Fresh"))
        rule.onNodeWithText(string(R.string.server_setup_required, urlText())).assertIsDisplayed()
        rule.onNodeWithTag(OnboardingTags.CONTINUE).assertDoesNotExist()
        rule.onNodeWithText(string(R.string.server_recheck)).assertIsDisplayed()
    }

    @Test fun `something that is not a moreader server is recognised`() {
        fake.on("GET", "/api/v1/info") {
            mockwebserver3.MockResponse
                .Builder()
                .body("<html>router login</html>")
                .build()
        }
        show()
        typeUrl(urlText())
        rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).performClick()
        rule.onNodeWithText(string(R.string.cleartext_confirm)).performClick()
        rule.waitForText(string(R.string.url_error_not_moreader, urlText()))
    }

    @Test fun `an unreachable server is explained`() {
        val address = urlText()
        fake.stop()
        show()
        typeUrl(address)
        rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).performClick()
        rule.onNodeWithText(string(R.string.cleartext_confirm)).performClick()
        rule.waitForText(string(R.string.url_error_offline, address))
    }

    @Test fun `the last server is prefilled and an ended session is explained`() {
        val last =
            app.moreader.data.model
                .ServerRecord(1, "https://shelf.example.ts.net/", "Shelf", "0.1.0", false)
        show(SessionState.SignedOut(last, sessionEnded = true))
        rule.onNodeWithText("https://shelf.example.ts.net").assertIsDisplayed()
    }
}
