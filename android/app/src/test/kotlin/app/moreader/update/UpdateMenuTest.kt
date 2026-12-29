package app.moreader.update

import android.content.Context
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.comic.ComicSettingsStore
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.model.Role
import app.moreader.data.model.UserInfo
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LibraryRepository
import app.moreader.feature.reader.prefs.DataStoreReaderPrefsStore
import app.moreader.support.FakePlayback
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.TestHttp
import app.moreader.support.await
import app.moreader.support.string
import app.moreader.ui.SignedInDeps
import app.moreader.ui.SignedInRoot
import app.moreader.ui.theme.MoreaderTheme
import coil3.ImageLoader
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import org.junit.After
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

@RunWith(RobolectricTestRunner::class)
class UpdateMenuTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val fake = FakeServer().start()
    private val db = MoreaderDatabase.inMemory(context)
    private var checks = 0

    // The database is not closed: the library still loads in the background when a test ends, and the app never closes it.
    @After fun tearDown() = fake.stop()

    private fun temporary(name: String) = File.createTempFile(name, ".preferences_pb").also { it.delete() }

    @Test fun `the Menu tab has Check for updates, also without an account`() {
        fake.json("GET", "/api/v1/works", Json.page(0, 0))
        fake.json("GET", "/api/v1/continue", "[]")
        val session = ActiveSession(1, "Test shelf", fake.baseUrl, UserInfo(7, "arthur", Role.User), "Pixel")
        val api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val deps =
            SignedInDeps(
                api = api,
                playback = FakePlayback(),
                comicSettings = ComicSettingsStore(PreferenceDataStoreFactory.create(scope = scope) { temporary("comic") }),
                pageImageLoader = ImageLoader.Builder(context).build(),
                books = BookRepository(api, temporary("books"), onUnauthorized = {}),
                readerPrefs = DataStoreReaderPrefsStore(PreferenceDataStoreFactory.create(scope = scope) { temporary("reader") }),
                saveScope = scope,
                onUnauthorized = {},
                checkForUpdates = { checks++ },
            )
        rule.setContent {
            MoreaderTheme {
                SignedInRoot(
                    session = session,
                    createRepository = { LibraryRepository(session, api, db, onUnauthorized = {}) },
                    onSignOut = {},
                    deps = deps,
                )
            }
        }
        rule.onNodeWithTag("tab-${R.string.tab_menu}").performClick()
        rule.onNodeWithText(string(R.string.menu_check_updates)).performClick()
        rule.await { checks == 1 }
    }
}
