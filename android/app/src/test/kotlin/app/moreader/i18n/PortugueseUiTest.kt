package app.moreader.i18n

import android.content.Context
import androidx.compose.ui.test.assertIsDisplayed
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
import app.moreader.data.repo.SessionManager
import app.moreader.data.repo.SessionState
import app.moreader.support.InMemoryTokenStore
import app.moreader.ui.OnboardingRoute
import app.moreader.ui.lang.DictionaryRow
import app.moreader.ui.lang.LanguagesActions
import app.moreader.ui.lang.LanguagesScreen
import app.moreader.ui.lang.LanguagesState
import app.moreader.ui.lang.LanguagesTags
import app.moreader.ui.onboarding.OnboardingTags
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * The app on a phone set to Brazilian Portuguese: screens, plurals and arguments come out of values-pt-rBR.
 *
 * SDK 32 gives these Compose tests a Robolectric sandbox of their own: the classes run one after another in one JVM, and
 * a Compose test followed by one that swaps `Dispatchers.Main` left later Compose tests' dialogs not appearing.
 */
@Config(sdk = [32], qualifiers = "pt-rBR-w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class PortugueseUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val context = ApplicationProvider.getApplicationContext<Context>()

    @Test fun `the first screen is in Portuguese, also the error about the address`() {
        val db = MoreaderDatabase.inMemory(context)
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        try {
            val policy = CleartextPolicy()
            val auth = AuthState()
            val client = HttpClientFactory.create(policy, auth, "test")
            val sessions = SessionManager(db, InMemoryTokenStore(), auth, policy, { MoreaderApi(it, client) }, scope)
            runBlocking { sessions.restore() }
            rule.setContent { MoreaderTheme { OnboardingRoute(sessions, SessionState.SignedOut(null)) } }

            rule.onNodeWithText("Conecte-se ao seu servidor").assertIsDisplayed()
            rule.onNodeWithTag(OnboardingTags.URL_FIELD).performTextInput("ftp://example.com")
            rule.onNodeWithTag(OnboardingTags.CHECK_SERVER).performClick()
            rule.onNodeWithText("Só funcionam endereços http:// e https://.").assertIsDisplayed()
        } finally {
            scope.cancel()
            db.close()
        }
    }

    @Test fun `the Languages screen offers the app's language, in Portuguese`() {
        rule.setContent {
            MoreaderTheme {
                LanguagesScreen(
                    LanguagesState(loading = false, dictionaries = listOf(DictionaryRow("en", 2_000_000, null, null))),
                    LanguagesActions({}, {}, {}, {}, {}, {}, {}),
                )
            }
        }
        rule.onNodeWithText("Idiomas").assertIsDisplayed()
        rule.onNodeWithText("Idioma do app").assertIsDisplayed()
        rule.onNodeWithText("Traduzir para").assertIsDisplayed()
        rule.onNodeWithText("Dicionários").assertIsDisplayed()
        rule.onNodeWithText("Baixar").assertIsDisplayed()
        rule.onNodeWithTag(LanguagesTags.APP_LANGUAGE).performClick()
        rule.onNodeWithText("English").assertIsDisplayed()
        rule.onNodeWithText("Português (Brasil)").assertIsDisplayed()
    }

    @Test fun `plurals and arguments follow the Portuguese sentences`() {
        val resources = context.resources
        assertEquals("1 página", resources.getQuantityString(R.plurals.detail_pages, 1, 1))
        assertEquals("12 páginas", resources.getQuantityString(R.plurals.detail_pages, 12, 12))
        assertEquals("1 h 05 min", context.getString(R.string.duration_hours_minutes, 1, 5))
        assertEquals("40%", context.getString(R.string.continue_item_percent, 40))
        assertEquals("Baixando 2 MB de 5 MB", context.getString(R.string.download_progress, "2 MB", "5 MB"))
    }

    @Test fun `the books from the phone are in Portuguese in the Library`() {
        rule.setContent {
            MoreaderTheme {
                androidx.compose.foundation.layout.Column {
                    app.moreader.ui.library.LibraryTop(
                        view = app.moreader.ui.library.LibraryView.Books,
                        onViewChange = {},
                        query = "",
                        onQueryChange = {},
                        kind = null,
                        onKindChange = {},
                        onPhoneChange = {},
                        actions = {
                            app.moreader.ui.library
                                .AddBooksButton {}
                        },
                    )
                    app.moreader.ui.library
                        .LocalBooksContent(emptyList(), filtering = false, selectedWorkId = null, onOpenWork = {})
                }
            }
        }

        rule.onNodeWithText("Neste aparelho").assertIsDisplayed()
        rule.onNodeWithText("Nada neste aparelho ainda").assertIsDisplayed()
        assertEquals("Adicionar livros deste celular", context.getString(R.string.phone_add))
        assertEquals("Página 3", context.getString(R.string.phone_clipping_page, 3))
    }
}
