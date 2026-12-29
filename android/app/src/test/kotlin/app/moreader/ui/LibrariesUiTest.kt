package app.moreader.ui

import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.isOff
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.moreader.R
import app.moreader.data.repo.LoadError
import app.moreader.data.sync.MyLibrary
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.await
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.settings.LibrariesScreen
import app.moreader.ui.settings.LibrariesState
import app.moreader.ui.settings.LibrariesTags
import app.moreader.ui.settings.LibrariesViewModel
import app.moreader.ui.theme.MoreaderTheme
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class LibrariesUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    @Test fun `every library has a box, a tap flips it`() {
        val toggled = mutableListOf<Pair<Long, Boolean>>()
        val libraries = listOf(MyLibrary(1, "Books", 2, shown = true), MyLibrary(2, "Comics", 1, shown = false))
        rule.setContent {
            MoreaderTheme { LibrariesScreen(LibrariesState(libraries, loading = false), {}, { id, on -> toggled += id to on }) }
        }
        rule.onNodeWithTag(LibrariesTags.library(1)).assertIsOn().performClick()
        rule.onNodeWithTag(LibrariesTags.library(2)).assertIsOff().performClick()
        assertEquals(listOf(1L to false, 2L to true), toggled)
    }

    @Test fun `a failed refresh says so and keeps the saved list usable`() {
        rule.setContent {
            MoreaderTheme {
                LibrariesScreen(LibrariesState(listOf(MyLibrary(1, "Books", 2, true)), false, LoadError.Offline), {}, { _, _ -> })
            }
        }
        rule.onNodeWithText(string(R.string.libraries_refresh_failed, string(R.string.error_offline))).assertIsDisplayed()
        rule.onNodeWithText("Books").assertIsDisplayed()
    }

    @Test fun `unticking on the screen is saved on the device and queued for the server`() {
        fake.json("GET", "/api/v1/libraries/summary", """[{"id":1,"name":"Books","work_count":0,"hidden":false}]""")
        fake.json("GET", "/api/v1/me/libraries", """{"hidden_library_ids":[]}""")
        fake.json("GET", "/api/v1/works", """{"total":0,"limit":200,"offset":0,"items":[]}""")
        val viewModel = LibrariesViewModel(a.libraries)
        rule.setContent {
            val state by viewModel.state.collectAsState()
            MoreaderTheme { LibrariesScreen(state, {}, viewModel::toggle) }
        }
        rule.waitForText("Books")
        rule.onNodeWithTag(LibrariesTags.library(1)).performClick()
        rule.await { runBlocking { a.db.outbox().all(1, 7) }.size == 1 }
        assertEquals(listOf(1L), runBlocking { a.db.visibility().hiddenLibraries(1) })
        // Room tells the screen of the change on a thread of its own, a moment after it is saved.
        rule.await { rule.onAllNodes(hasTestTag(LibrariesTags.library(1)) and isOff()).fetchSemanticsNodes().size == 1 }
    }
}
