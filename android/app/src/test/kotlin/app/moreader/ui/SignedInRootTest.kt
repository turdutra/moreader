package app.moreader.ui

import android.content.Context
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.test.core.app.ApplicationProvider
import app.moreader.AccountServices
import app.moreader.R
import app.moreader.audio.PlayerStatus
import app.moreader.audio.PlayerUiState
import app.moreader.comic.ComicSettingsStore
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.ReadEntity
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadSettingsStore
import app.moreader.data.export.AnnotationExporter
import app.moreader.data.model.Role
import app.moreader.data.model.UserInfo
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneImporter
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LibraryRepository
import app.moreader.feature.reader.prefs.DataStoreReaderPrefsStore
import app.moreader.support.AccountFixture
import app.moreader.support.FakePlayback
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.PhoneFixtures
import app.moreader.support.TestHttp
import app.moreader.support.await
import app.moreader.support.services
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.detail.DetailTags
import app.moreader.ui.detail.PersonalTags
import app.moreader.ui.downloads.DownloadSettingsTags
import app.moreader.ui.downloads.DownloadsTags
import app.moreader.ui.journal.JournalTags
import app.moreader.ui.library.FilterTags
import app.moreader.ui.library.LibraryTags
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.VolatileViewStore
import app.moreader.ui.phone.PhoneBadgeTags
import app.moreader.ui.phone.PhoneBookTags
import app.moreader.ui.player.PlayerTags
import app.moreader.ui.theme.MoreaderTheme
import coil3.ImageLoader
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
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
import java.io.File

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

    @get:Rule val folder = TemporaryFolder()
    private var fixture: AccountFixture? = null
    private val views = VolatileViewStore()
    private val playback = FakePlayback()

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
        fake.json("GET", "/api/v1/works", Json.page(2, 0, Json.work(1, "Dune", "Frank Herbert"), Json.work(2, "Emma", "Jane Austen")))
        fake.json("GET", "/api/v1/continue", "[]")
        fake.json("GET", "/api/v1/works/1", detail(1, "Dune"))
        fake.json("GET", "/api/v1/works/2", detail(2, "Emma"))
        fake.start()
    }

    @After fun tearDown() {
        fixture?.close()
        db.close()
        fake.stop()
    }

    private fun detail(
        id: Int,
        title: String,
    ) = """{"id":$id,"title":"$title","authors":[{"id":1,"name":"Someone","role":"author"}],"items":[],"locked_fields":[],""" +
        """"created_at":1,"updated_at":2,"description":"About $title."}"""

    private fun show(
        withDownloads: Boolean = false,
        phone: PhoneBooks? = null,
    ) {
        val session = ActiveSession(1, "Test shelf", fake.baseUrl, UserInfo(7, "arthur", Role.Admin), "Pixel")
        val http = TestHttp(listOf(fake.baseUrl))
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val context = ApplicationProvider.getApplicationContext<Context>()
        // With an account there is a Downloads tab (and its settings).
        val account = if (withDownloads) fixture().services(phone) else null
        val libraryDb = fixture?.db ?: db
        val downloadSettings =
            DownloadSettingsStore(
                PreferenceDataStoreFactory.create(scope = scope) {
                    File.createTempFile("downloads", ".preferences_pb").also { it.delete() }
                },
            )
        val deps =
            SignedInDeps(
                api = http.api(fake.baseUrl),
                playback = playback,
                comicSettings = ComicSettingsStore(
                    PreferenceDataStoreFactory.create(scope = scope) {
                        File.createTempFile("comic", ".preferences_pb").also { it.delete() }
                    },
                ),
                pageImageLoader = ImageLoader.Builder(context).build(),
                books = BookRepository(http.api(fake.baseUrl), File.createTempFile("books", "").also { it.delete() }, onUnauthorized = {}),
                readerPrefs = DataStoreReaderPrefsStore(
                    PreferenceDataStoreFactory.create(scope = scope) {
                        File.createTempFile("reader", ".preferences_pb").also { it.delete() }
                    },
                ),
                saveScope = scope,
                onUnauthorized = {},
                account = account,
                phoneImporter = phone?.let { PhoneImporter(scope, it, { DownloadSettings() }, { 0 }, { null }, { null }) },
                viewStore = views,
                downloadSettings = downloadSettings.takeIf { withDownloads },
            )
        rule.setContent {
            MoreaderTheme {
                SignedInRoot(
                    session = session,
                    createRepository = {
                        LibraryRepository(session, http.api(fake.baseUrl), libraryDb, onUnauthorized = {})
                    },
                    onSignOut = { signOuts++ },
                    deps = deps,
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

    /** The offline services of one login on the scripted server (also what the tests below put into Room). */
    private fun fixture(): AccountFixture = fixture ?: AccountFixture(fake, folder.newFolder("files")).also { fixture = it }

    private fun account(): AccountServices = fixture().services()

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `the gear of the Downloads tab and the account menu open the download settings`() {
        show(withDownloads = true)
        rule.waitForText("Dune")

        rule.onNodeWithTag("tab-${R.string.tab_downloads}").performClick()
        rule.waitForText(string(R.string.downloads_empty))
        rule.onNodeWithTag(DownloadSettingsTags.SCREEN).assertDoesNotExist()
        rule.onNodeWithTag(DownloadsTags.GEAR).performClick()
        rule.onNodeWithTag(DownloadSettingsTags.SCREEN).assertIsDisplayed()
        rule.onNodeWithTag(DownloadsTags.WIFI).assertIsDisplayed()
        rule.onNodeWithTag(DownloadSettingsTags.BACK).performClick()
        rule.onNodeWithTag(DownloadSettingsTags.SCREEN).assertDoesNotExist()

        rule.onNodeWithTag("tab-${R.string.tab_library}").performClick()
        rule.waitForText("Dune")
        rule.onNodeWithContentDescription(string(R.string.menu_account_of, "arthur")).performClick()
        rule.onNodeWithText(string(R.string.downloads_settings)).performClick()
        rule.onNodeWithTag(DownloadSettingsTags.SCREEN).assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `a phone book is in the Library with its badge, the plus adds, the filter lists it, and it opens its page`() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val phone = PhoneBooks(fixture().filesDir, fixture().db, Media3AudioTags(context), pdfCover = { null })
        val added = runBlocking { phone.import(listOf(PhoneFixtures.source("book.epub")), 0, 0, false).added.single() }
        show(withDownloads = true, phone = phone)

        // By title among the server's books, after Emma; the server never had it.
        rule.waitForText("Dune")
        rule.waitForText("The Phone & the Book")
        rule.onNodeWithTag(LibraryTags.ADD_BOOKS).assertIsDisplayed()
        rule.onNodeWithTag(PhoneBadgeTags.BADGE, useUnmergedTree = true).assertIsDisplayed()

        // The filter: only what is here.
        rule.onNodeWithTag(LibraryTags.FILTER).performClick()
        rule.onNodeWithTag(FilterTags.ON_PHONE).performScrollTo().performClick()
        rule.onNodeWithTag(FilterTags.APPLY).performClick()
        rule.onNodeWithTag(FilterTags.LINE).assertIsDisplayed()
        rule.onNodeWithText("Dune").assertDoesNotExist()
        rule.onNodeWithText("The Phone & the Book").assertIsDisplayed()

        rule.onNodeWithTag("work-${-added.id}").performClick()
        // The page reads its book from Room: it has a moment of loading before the Read button is there.
        rule.await { rule.onAllNodesWithTag(PhoneBookTags.PRIMARY).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithTag(PhoneBookTags.SCREEN).assertIsDisplayed()
        rule.onNodeWithTag(PhoneBookTags.PRIMARY).assertIsDisplayed()
        rule.onNodeWithText("The Phone & the Book").assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `the plus is only in the Books view`() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val phone = PhoneBooks(fixture().filesDir, fixture().db, Media3AudioTags(context), pdfCover = { null })
        show(withDownloads = true, phone = phone)
        rule.waitForText("Dune")
        rule.onNodeWithTag(LibraryTags.ADD_BOOKS).assertIsDisplayed()

        rule.onNodeWithTag(LibraryTags.view(LibraryView.Series)).performClick()

        rule.onNodeWithTag(LibraryTags.ADD_BOOKS).assertDoesNotExist()
        rule.onNodeWithTag(LibraryTags.FILTER).assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `the account menu signs out`() {
        show()
        rule.waitForText("Dune")
        // The account button is the user's initial; the menu names the user once, as a label.
        rule.onNodeWithContentDescription(string(R.string.menu_account_of, "arthur")).assertTextEquals("A").performClick()
        rule.onNodeWithText("arthur").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.menu_sign_out)).performClick()
        rule.await { signOuts == 1 }
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `the Series view of the library lists the series and opens one`() {
        fake.json(
            "GET",
            "/api/v1/series",
            """{"total":1,"limit":50,"offset":0,"items":[{"id":4,"name":"Akira","work_count":6,"finished_count":2}]}""",
        )
        fake.json(
            "GET",
            "/api/v1/series/4",
            """{"id":4,"name":"Akira","work_count":1,"finished_count":0,"authors":[],"genres":[],"tags":[],"works":[""" +
                """{"id":1,"title":"Akira v1","kinds":["comic"],"missing":false,"item_id":11,"volume_number":1.0}]}""",
        )
        show()
        rule.waitForText("Dune")
        rule.onNodeWithTag(LibraryTags.view(LibraryView.Series)).performClick()
        rule.waitForText("Akira")
        rule.onNodeWithText("Dune").assertDoesNotExist()
        rule.onNodeWithTag("series-4").performClick()
        rule.waitForText("Vol. 1")
        rule.onNodeWithText(string(R.string.series_start, "Vol. 1")).assertIsDisplayed()
        rule.onNodeWithContentDescription(string(R.string.back)).performClick()
        rule.waitForText("Akira")
        rule.onNodeWithTag(LibraryTags.view(LibraryView.Books)).performClick()
        rule.waitForText("Dune")
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `the mini player is on every screen while a book plays, and opens the full player`() {
        playback.mutable.value =
            PlayerUiState(itemId = 9, title = "Dune audio", status = PlayerStatus.Ready, playing = true, positionS = 60.0, totalS = 600.0)
        show()
        rule.waitForText("Dune")
        rule.onNodeWithTag(PlayerTags.MINI).assertIsDisplayed()
        // it stays when a book is opened...
        rule.onNodeWithTag("work-1").performClick()
        rule.waitForText("About Dune.")
        rule.onNodeWithTag(PlayerTags.MINI).assertIsDisplayed()
        // ...pausing goes through the player...
        rule.onNodeWithTag(PlayerTags.MINI_TOGGLE).performClick()
        assert(playback.calls == listOf("toggle"))
        // ...and a tap opens the full player, which has no mini player on top of it
        rule.onNodeWithText("Dune audio").performClick()
        rule.onNodeWithTag(PlayerTags.FULL).assertIsDisplayed()
        rule.onNodeWithTag(PlayerTags.MINI).assertDoesNotExist()
        rule.onNodeWithContentDescription(string(R.string.player_minimise)).performClick()
        rule.onNodeWithTag(PlayerTags.MINI).assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `no mini player when nothing plays`() {
        show()
        rule.waitForText("Dune")
        rule.onNodeWithTag(PlayerTags.MINI).assertDoesNotExist()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `Listen on an audiobook continues at the saved position and opens the player`() {
        fake.json(
            "GET",
            "/api/v1/works/1",
            """{"id":1,"title":"Dune","authors":[],"items":[{"id":11,"library_id":1,"kind":"audio","files_count":3,"missing":false,""" +
                """"added_at":1,"duration_s":7380.0}],"locked_fields":[],"created_at":1,"updated_at":2,"description":"About Dune.",""" +
                """"genres":[],"tags":[]}""",
        )
        fake.json(
            "GET",
            "/api/v1/items/11/progress",
            """{"item_id":11,"locator":{},"percent":50.0,"updated_at":5,"changed_at":6,"position_s":3725.0}""",
        )
        show()
        rule.waitForText("Dune")
        rule.onNodeWithTag("work-1").performClick()
        rule.waitForText(string(R.string.action_listen_continue, "1:02:05"))
        rule.onNodeWithTag(DetailTags.listen(11)).performClick()
        rule.await { playback.calls == listOf("open 11 true") }
        rule.onNodeWithTag(PlayerTags.FULL).assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `Read on a comic opens the reader`() {
        fake.json(
            "GET",
            "/api/v1/works/1",
            """{"id":1,"title":"Dune","authors":[],"items":[{"id":12,"library_id":1,"kind":"comic","files_count":1,"missing":false,""" +
                """"added_at":1,"pages":100}],"locked_fields":[],"created_at":1,"updated_at":2,"description":"About Dune.","genres":[],"tags":[]}""",
        )
        fake.json("GET", "/api/v1/items/12/progress", "null")
        fake.json(
            "GET",
            "/api/v1/items/12",
            """{"id":12,"work_id":1,"work_title":"Dune","authors":[],"library_id":1,"kind":"comic","files_count":1,"missing":false}""",
        )
        fake.json("GET", "/api/v1/items/12/pages", """{"count":1,"pages":[{"index":0,"name":"1.jpg","width":100,"height":100}]}""")
        show()
        rule.waitForText("Dune")
        rule.onNodeWithTag("work-1").performClick()
        rule.waitForText(string(R.string.read_start))
        rule.onNodeWithTag(DetailTags.read(12)).performClick()
        // the reader (module :feature:comic) takes the whole screen: no tabs, no mini player
        rule.await { fake.requests.any { it.url.encodedPath == "/api/v1/items/12/pages" } }
        rule.onNodeWithTag("tab-${R.string.tab_library}").assertDoesNotExist()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `three tabs, with series and folders inside the library`() {
        fake.json("GET", "/api/v1/series", """{"total":0,"limit":50,"offset":0,"items":[]}""")
        show(withDownloads = true)
        rule.waitForText("Dune")
        for (tab in listOf(R.string.tab_library, R.string.tab_journal, R.string.tab_downloads)) {
            rule.onNodeWithTag("tab-$tab").assertIsDisplayed()
        }
        rule.onNodeWithTag("tab-${R.string.tab_series}").assertDoesNotExist()
        rule.onNodeWithTag("tab-${R.string.tab_folders}").assertDoesNotExist()
        rule.onNodeWithTag(LibraryTags.view(LibraryView.Folders)).performClick()
        rule.waitForText(string(R.string.folders_empty))
        // The view comes back after a restart, and the search says what it searches.
        assertEquals(LibraryView.Folders, views.lastView())
        rule.onNodeWithText(string(R.string.folders_search)).assertIsDisplayed()

        rule.onNodeWithTag("tab-${R.string.tab_journal}").performClick()
        rule.waitForText(string(R.string.journal_empty_title))
        rule.onNodeWithTag("tab-${R.string.tab_library}").performClick()
        rule.waitForText(string(R.string.folders_empty))
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `the book page leads to its journal entry with the editor open, and back returns`() {
        runBlocking { fixture().db.personal().upsertRead(ReadEntity(1, 4, 1, "finished", null, "2026-02-03", null, 1, 1, false)) }
        show(withDownloads = true)
        rule.waitForText("Dune")
        rule.onNodeWithTag("work-1").performClick()
        rule.waitForText("About Dune.")
        rule.onNodeWithTag(PersonalTags.REVIEW_BODY).performClick()

        rule.await { rule.onAllNodesWithTag(JournalTags.EDITOR).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithTag(JournalTags.entry("read-4")).assertIsDisplayed()
        rule.onNodeWithTag("tab-${R.string.tab_library}").assertDoesNotExist()
        rule.onNodeWithContentDescription(string(R.string.back)).performClick()
        rule.waitForText("About Dune.")
    }
}
