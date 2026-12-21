package app.moreader.ui

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.test.core.app.ApplicationProvider
import app.moreader.MainActivity
import app.moreader.R
import app.moreader.data.api.MoreaderApi
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.net.AuthState
import app.moreader.data.net.CleartextPolicy
import app.moreader.data.net.HttpClientFactory
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.SessionState
import app.moreader.inviteLinkOf
import app.moreader.support.FakeServer
import app.moreader.support.InMemoryTokenStore
import app.moreader.support.Json
import app.moreader.support.await
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.onboarding.InviteTags
import app.moreader.ui.onboarding.OnboardingTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The invite flow of onboarding (ADR 0021) against a scripted server. */
@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class InviteUiTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val fake = FakeServer()
    private val tokens = InMemoryTokenStore()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var db: MoreaderDatabase
    private lateinit var sessions: SessionManager
    private val code = "c".repeat(43)

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
        fake.json("GET", "/api/v1/info", Json.SERVER_INFO)
        fake.json("POST", "/api/v1/invite/check", """{"expires_at":4102444800}""")
        fake.json(
            "POST",
            "/api/v1/invite/redeem",
            """{"token":"tok-new","user":{"id":9,"username":"newbie","role":"user"}}""",
            201,
        )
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

    private fun webLink() = "${fake.baseUrl}invite/$code"

    private fun show(pending: String? = null) {
        rule.setContent {
            MoreaderTheme { OnboardingRoute(sessions, SessionState.SignedOut(null), pendingInvite = pending) }
        }
    }

    private fun click(tag: String) = rule.onNodeWithTag(tag).performScrollTo().performClick()

    private fun type(
        tag: String,
        text: String,
    ) = rule.onNodeWithTag(tag).performScrollTo().performTextInput(text)

    /** From the link field to the account form, over plain http (the test server). */
    private fun openAccountForm() {
        click(InviteTags.CHECK)
        rule.onNodeWithText(string(R.string.cleartext_confirm)).performClick()
        rule.waitForText(string(R.string.invite_account_title))
    }

    private fun fillAccount(
        name: String = "newbie",
        password: String = "a long passphrase",
        again: String = password,
    ) {
        type(InviteTags.USERNAME, name)
        type(InviteTags.PASSWORD, password)
        type(InviteTags.AGAIN, again)
    }

    private fun redeems() = fake.requests.filter { it.url.encodedPath == "/api/v1/invite/redeem" }

    @Test fun `pasting a link creates the account and signs in`() {
        show()
        click(OnboardingTags.HAVE_INVITE)
        type(InviteTags.LINK_FIELD, webLink())
        openAccountForm()
        val check = fake.requests.single { it.url.encodedPath == "/api/v1/invite/check" }
        assertEquals("""{"code":"$code"}""", check.body!!.utf8())
        fillAccount()
        click(InviteTags.CREATE)

        rule.await { sessions.state.value is SessionState.SignedIn }
        val session = (sessions.state.value as SessionState.SignedIn).session
        assertEquals("newbie", session.user.username)
        assertEquals(fake.baseUrl, session.baseUrl)
        assertTrue(tokens.tokens.containsValue("tok-new"))
        val body = redeems().single().body!!.utf8()
        assertTrue(body, body.contains(""""code":"$code""""))
        assertTrue(body, body.contains(""""username":"newbie""""))
        assertNull(redeems().single().headers["Authorization"])
    }

    @Test fun `a link from another app is only filled in, nothing is sent`() {
        val server = Uri.encode(fake.baseUrl.toString())
        show("moreader://invite?server=$server&code=$code")
        rule.waitForText(string(R.string.invite_link_title))
        rule.onNodeWithTag(InviteTags.LINK_FIELD).assertTextContains("moreader://invite", substring = true)
        rule.waitForIdle()
        assertEquals(0, fake.requests.size)
        openAccountForm()
    }

    @Test fun `something that is not an invite link is said so, and nothing is sent`() {
        show()
        click(OnboardingTags.HAVE_INVITE)
        type(InviteTags.LINK_FIELD, "https://example.com/elsewhere")
        click(InviteTags.CHECK)
        rule.waitForText(string(R.string.invite_error_link))
        assertEquals(0, fake.requests.size)
    }

    @Test fun `a used or expired invite is reported`() {
        fake.json("POST", "/api/v1/invite/check", """{"error":"not_found","message":"gone"}""", 404)
        show()
        click(OnboardingTags.HAVE_INVITE)
        type(InviteTags.LINK_FIELD, webLink())
        click(InviteTags.CHECK)
        rule.onNodeWithText(string(R.string.cleartext_confirm)).performClick()
        rule.waitForText(string(R.string.invite_error_not_valid))
        rule.onNodeWithTag(InviteTags.USERNAME).assertDoesNotExist()
    }

    @Test fun `passwords that differ are not sent, and a taken name keeps the form`() {
        fake.json("POST", "/api/v1/invite/redeem", """{"error":"username_taken","message":"taken"}""", 409)
        show()
        click(OnboardingTags.HAVE_INVITE)
        type(InviteTags.LINK_FIELD, webLink())
        openAccountForm()
        fillAccount(again = "a long passphrasf")
        click(InviteTags.CREATE)
        rule.waitForText(string(R.string.invite_error_passwords_differ))
        assertEquals(0, redeems().size)

        // Retype: the field is cleared by replacing its text.
        rule.onNodeWithTag(InviteTags.AGAIN).performScrollTo().performTextReplacement("a long passphrase")
        click(InviteTags.CREATE)
        rule.waitForText(string(R.string.invite_error_username_taken))
        rule.onNodeWithTag(InviteTags.USERNAME).assertExists()
        assertTrue(sessions.state.value is SessionState.SignedOut)
    }

    @Test fun `an account whose session cannot be stored says so`() {
        tokens.failOnSave = true
        fake.json("POST", "/api/v1/auth/logout", "", 204)
        show()
        click(OnboardingTags.HAVE_INVITE)
        type(InviteTags.LINK_FIELD, webLink())
        openAccountForm()
        fillAccount()
        click(InviteTags.CREATE)
        rule.waitForText(string(R.string.invite_error_not_stored))
        assertTrue(sessions.state.value is SessionState.SignedOut)
        // The session the server made is ended.
        rule.await { fake.requests.any { it.url.encodedPath == "/api/v1/auth/logout" } }
    }

    @Test fun `the invite link of an intent is taken only from our scheme`() {
        val link = "moreader://invite?server=https%3A%2F%2Fnas&code=$code"

        fun view(uri: String) = Intent(Intent.ACTION_VIEW, Uri.parse(uri))
        assertEquals(link, inviteLinkOf(view(link)))
        assertNull(inviteLinkOf(view("https://nas/invite/$code")))
        assertNull(inviteLinkOf(view("moreader://other?code=$code")))
        assertNull(inviteLinkOf(Intent(Intent.ACTION_MAIN)))
        assertNull(inviteLinkOf(view(link).addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY)))
        assertNull(inviteLinkOf(null))
        // An enormous link from another app is dropped before it reaches the saved screen state.
        assertNull(inviteLinkOf(view(link + "&pad=" + "x".repeat(5000))))
    }

    @Test fun `the manifest opens moreader invite links, and no web links`() {
        val context = ApplicationProvider.getApplicationContext<Context>()

        fun opens(uri: String): List<String> =
            context.packageManager
                .queryIntentActivities(
                    Intent(Intent.ACTION_VIEW, Uri.parse(uri))
                        .addCategory(Intent.CATEGORY_BROWSABLE)
                        .setPackage(context.packageName),
                    PackageManager.MATCH_DEFAULT_ONLY,
                ).map { it.activityInfo.name }
        assertEquals(listOf(MainActivity::class.java.name), opens("moreader://invite?code=$code"))
        assertEquals(emptyList<String>(), opens("https://nas.example/invite/$code"))
    }
}
