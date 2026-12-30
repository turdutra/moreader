package app.moreader.ui

import android.content.Context
import androidx.activity.ComponentActivity
import androidx.compose.runtime.Composer
import androidx.compose.runtime.CompositionTracer
import androidx.compose.runtime.InternalComposeTracingApi
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.test.core.app.ApplicationProvider
import app.moreader.AccountServices
import app.moreader.R
import app.moreader.account.FirstLoginTest
import app.moreader.ahead.AheadConditions
import app.moreader.ahead.AheadLine
import app.moreader.ahead.ContinueAhead
import app.moreader.ahead.PreparedPages
import app.moreader.audio.PlayerStatus
import app.moreader.audio.PlayerUiState
import app.moreader.comic.ComicSettingsStore
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.api.PutProgressRequestDto
import app.moreader.data.db.DownloadEntity
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.ReadEntity
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadSettingsStore
import app.moreader.data.download.DownloadState
import app.moreader.data.lang.LanguageDownloads
import app.moreader.data.lang.LanguagePrefs
import app.moreader.data.lang.LocalDictionaries
import app.moreader.data.model.ItemKind
import app.moreader.data.model.Role
import app.moreader.data.model.UserInfo
import app.moreader.data.net.forImages
import app.moreader.data.net.forTransfers
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneImporter
import app.moreader.data.repo.ActiveSession
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LibraryRepository
import app.moreader.data.repo.RecentFiles
import app.moreader.data.sync.toEntity
import app.moreader.feature.reader.prefs.DataStoreReaderPrefsStore
import app.moreader.support.AccountFixture
import app.moreader.support.FakePlayback
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.PhoneFixtures
import app.moreader.support.TestHttp
import app.moreader.support.await
import app.moreader.support.picture
import app.moreader.support.services
import app.moreader.support.string
import app.moreader.support.waitForText
import app.moreader.ui.detail.BookGroupTags
import app.moreader.ui.detail.DetailTags
import app.moreader.ui.detail.PersonalTags
import app.moreader.ui.downloads.DownloadsTags
import app.moreader.ui.journal.JournalTags
import app.moreader.ui.lang.LanguageServices
import app.moreader.ui.lang.LanguagesTags
import app.moreader.ui.library.FilterTags
import app.moreader.ui.library.LibrarySettingsTags
import app.moreader.ui.library.LibraryTags
import app.moreader.ui.library.LibraryView
import app.moreader.ui.library.SelectionTags
import app.moreader.ui.library.ShelfFilterTags
import app.moreader.ui.library.ShelfOrderTags
import app.moreader.ui.library.SortTags
import app.moreader.ui.library.VolatileViewStore
import app.moreader.ui.menu.MenuTags
import app.moreader.ui.phone.PhoneBadgeTags
import app.moreader.ui.phone.PhoneBookTags
import app.moreader.ui.player.PlayerTags
import app.moreader.ui.settings.LibrariesTags
import app.moreader.ui.theme.AppearanceStore
import app.moreader.ui.theme.MoreaderTheme
import coil3.ImageLoader
import coil3.disk.DiskCache
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import mockwebserver3.MockResponse
import okio.Buffer
import okio.Path.Companion.toOkioPath
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** The signed-in app on a scripted server: phone navigation and the tablet's list-detail layout. */
@RunWith(RobolectricTestRunner::class)
class SignedInRootTest {
    // The v2 rule queues coroutine work instead of running it at once; these tests rely on the v1 behaviour.
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createAndroidComposeRule<ComponentActivity>()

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

    // The databases are not closed: the screens still load in the background when a test ends, and the app never closes its own.
    @After fun tearDown() = fake.stop()

    private fun detail(
        id: Int,
        title: String,
    ) = """{"id":$id,"title":"$title","authors":[{"id":1,"name":"Someone","role":"author"}],"items":[],"locked_fields":[],""" +
        """"created_at":1,"updated_at":2,"description":"About $title."}"""

    private fun show(
        withDownloads: Boolean = false,
        phone: PhoneBooks? = null,
        languages: Boolean = false,
        appearance: Boolean = false,
        checkForUpdates: (() -> Unit)? = null,
        updateWaiting: Flow<String?> = flowOf(null),
        ahead: ContinueAhead? = null,
    ) {
        val session = ActiveSession(1, "Test shelf", fake.baseUrl, UserInfo(7, "arthur", Role.Admin), "Pixel")
        val http = TestHttp(listOf(fake.baseUrl))
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val context = ApplicationProvider.getApplicationContext<Context>()
        // With an account there are the Journal tab and "Downloads and storage".
        val account = if (withDownloads) fixture().services(phone, ahead) else null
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
                languages = if (languages) languageServices(scope) else null,
                appearance = if (appearance) AppearanceStore(context) else null,
                checkForUpdates = checkForUpdates,
                updateWaiting = updateWaiting,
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

    private fun languageServices(scope: CoroutineScope): LanguageServices {
        val dictionaries = LocalDictionaries(folder.newFolder("dictionaries"))
        return LanguageServices(
            dictionaries,
            LanguageDownloads(scope, dictionaries, FirstLoginTest.NoTranslator) { true },
            FirstLoginTest.NoTranslator,
            LanguagePrefs(
                PreferenceDataStoreFactory.create(scope = scope) {
                    File.createTempFile("languages", ".preferences_pb").also { it.delete() }
                },
            ),
        )
    }

    private fun openTab(label: Int) = rule.onNodeWithTag("tab-$label").performClick()

    private fun back() = rule.onNodeWithContentDescription(string(R.string.back)).performClick()

    private fun row(label: Int) = rule.onNodeWithTag("menu-$label").performScrollTo()

    private fun put(
        item: Long,
        state: String,
        bytes: Long = 1_000_000,
        error: String? = null,
    ) = runBlocking {
        fixture().db.downloads().upsert(
            DownloadEntity(1, 7, item, item, "epub", "Stored $item", null, null, state, bytes, bytes, 0, error, item, item),
        )
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `with shelves the Library is one list, a reading list has My order and a book page filters by its shelf`() {
        fake.json(
            "GET",
            "/api/v1/info",
            """{"name":"s","version":"1","setup_required":false,"features":{"library_entries":true,"shelves":true}}""",
        )
        val works = listOf(Json.work(1, "Dune"), Json.work(2, "Emma"))
        fake.json(
            "GET",
            "/api/v1/library",
            """{"total":2,"work_total":2,"limit":50,"offset":0,"items":[${works.joinToString(",") { """{"work":$it}""" }}]}""",
        )
        fake.json("GET", "/api/v1/facets", """{"genres":[],"formats":[],"languages":[]}""")
        fake.json("GET", "/api/v1/library/ids", """{"total":2,"ids":[2,1]}""")
        val shelf =
            runBlocking {
                val folders = fixture().folders
                folders.create("Next", null, ordered = true).also { folders.addWorks(it, listOf(2, 1)) }
            }
        val other = runBlocking { fixture().folders.create("Other", null) }
        show(withDownloads = true)
        rule.waitForText("Dune")
        rule.await { rule.onAllNodesWithTag(LibraryTags.view(LibraryView.Folders)).fetchSemanticsNodes().isEmpty() }

        fun downloadAllOffered(): Boolean {
            rule.onNodeWithTag(SelectionTags.MENU).performClick()
            val there = rule.onAllNodesWithTag(SelectionTags.DOWNLOAD_ALL).fetchSemanticsNodes().isNotEmpty()
            // Any entry closes the menu; "Select" then ✕ leaves nothing behind.
            rule.onNodeWithTag(SelectionTags.SELECT).performClick()
            rule.onNodeWithContentDescription(string(R.string.sel_clear)).performClick()
            return there
        }
        assertTrue("no shelf", !downloadAllOffered())

        rule.onNodeWithTag(LibraryTags.FILTER).performClick()
        rule.await { rule.onAllNodesWithTag(ShelfFilterTags.shelf(other)).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithTag(ShelfFilterTags.shelf(shelf)).performClick()
        rule.onNodeWithTag(ShelfFilterTags.shelf(other)).performClick()
        rule.onNodeWithTag(FilterTags.APPLY).performClick()
        assertTrue("two shelves", !downloadAllOffered())

        rule.onNodeWithTag(LibraryTags.FILTER).performClick()
        rule.await { rule.onAllNodesWithTag(ShelfFilterTags.shelf(shelf)).fetchSemanticsNodes().isNotEmpty() }
        // "Other" off again: one shelf.
        rule.onNodeWithTag(ShelfFilterTags.shelf(other)).performClick()
        rule.onNodeWithTag(FilterTags.APPLY).performClick()
        assertTrue("one shelf", downloadAllOffered())
        rule.onNodeWithTag(LibraryTags.LIST_HEADING).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.library_results)).assertIsDisplayed()
        rule.onNodeWithTag(SortTags.BUTTON).performClick()
        rule.onNodeWithTag(SortTags.choice("shelf")).performClick()
        rule.await { rule.onAllNodesWithTag(ShelfOrderTags.down(2)).fetchSemanticsNodes().isNotEmpty() }
        // "My order" has the line too, or there would be no way back to another order.
        rule.onNodeWithTag(SortTags.BUTTON).assertTextEquals(string(R.string.sort_my_order)).performClick()
        rule.onNodeWithTag(SortTags.choice("title")).performClick()
        rule.await { rule.onAllNodesWithTag(ShelfOrderTags.down(2)).fetchSemanticsNodes().isEmpty() }
        rule.onNodeWithTag(SortTags.BUTTON).performClick()
        rule.onNodeWithTag(SortTags.choice("shelf")).performClick()
        rule.await { rule.onAllNodesWithTag(ShelfOrderTags.down(2)).fetchSemanticsNodes().isNotEmpty() }

        rule.onNodeWithTag("work-2").performClick()
        rule.await { rule.onAllNodesWithTag(BookGroupTags.shelf(shelf)).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithTag(BookGroupTags.shelf(shelf)).performScrollTo().performClick()
        rule.await { rule.onAllNodesWithTag(LibraryTags.FILTER).fetchSemanticsNodes().isNotEmpty() }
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
    @Config(qualifiers = "w411dp-h891dp")
    fun `a double tap on Back leaves the book, not the Library too`() {
        show()
        rule.waitForText("Dune")
        rule.onNodeWithTag("work-1").performClick()
        rule.waitForText("About Dune.")

        rule.mainClock.autoAdvance = false
        val arrow = rule.onNodeWithContentDescription(string(R.string.back))
        arrow.performClick()
        rule.mainClock.advanceTimeBy(60) // the page is still fading out
        arrow.performClick()
        rule.mainClock.autoAdvance = true
        rule.waitForText("Emma")
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `the comic that is being read is made ready while the Library shows, and a tap on a book ends it`() {
        val now = System.currentTimeMillis() / 1000
        fake.json(
            "GET",
            "/api/v1/continue",
            """[{"item_id":50,"work_id":5,"kind":"comic","title":"Vol. 5","authors":[],"percent":20.0,"updated_at":$now}]""",
        )
        fake.json(
            "GET",
            "/api/v1/works/5",
            """{"id":5,"title":"Vol. 5","authors":[],"items":[{"id":50,"library_id":1,"kind":"comic","files_count":1,"missing":false,""" +
                """"added_at":1,"pages":180}],"locked_fields":[],"created_at":1,"updated_at":1}""",
        )
        val pages = CopyOnWriteArrayList<Int>()
        val tapped = CountDownLatch(1)
        for (n in 36..38) {
            fake.on("GET", "/api/v1/items/50/pages/$n") {
                pages += n
                tapped.await(20, TimeUnit.SECONDS)
                MockResponse
                    .Builder()
                    .addHeader("Content-Type", "image/png")
                    .body(Buffer().write(picture()))
                    .build()
            }
        }
        val a = fixture()
        val locator = JsonObject(mapOf("type" to JsonPrimitive("comic"), "page" to JsonPrimitive(37), "pages" to JsonPrimitive(180)))
        runBlocking { a.db.personal().upsertProgress(ProgressInfoDto(50, locator, 20.0, 1, 1, deviceId = 3).toEntity(1)) }
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

        fun store(name: String) = PreferenceDataStoreFactory.create(scope = scope) { folder.root.resolve("$name.preferences_pb") }
        val cache =
            DiskCache
                .Builder()
                .directory(folder.newFolder().toOkioPath())
                .maxSizeBytes(1_000_000)
                .build()
        val loader =
            ImageLoader
                .Builder(a.context)
                .diskCache(cache)
                .build()
        val ahead =
            ContinueAhead(
                a.context,
                a.api,
                a.progress,
                ComicSettingsStore(store("looks")),
                RecentFiles(),
                PreparedPages(store("prepared")),
                AheadLine(
                    a.http.client
                        .forTransfers()
                        .forImages(),
                ),
                { loader },
                { _, _ -> false },
                AheadConditions({ true }, flowOf(Unit), { false }, { true }),
                lookEveryMs = 10,
            )
        show(withDownloads = true, ahead = ahead)
        rule.waitForText("Dune")
        rule.await(20_000) { pages.isNotEmpty() }
        rule.onNodeWithTag("work-1").performClick()
        rule.waitForText("About Dune.")
        tapped.countDown()
        Thread.sleep(500)
        rule.waitForIdle()
        assertEquals("the page on its way was the last", listOf(36), pages.toList())
        back()
        rule.await(20_000) { pages.size == 4 }
        assertEquals("back in the Library it goes on", listOf(36, 36, 37, 38), pages.toList())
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

    @OptIn(InternalComposeTracingApi::class)
    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `a playing book redraws its bar and not the app around it`() {
        playback.mutable.value =
            PlayerUiState(itemId = 5, title = "Playing", status = PlayerStatus.Ready, playing = true, totalS = 3_600.0)
        show()
        rule.waitForText("Emma")
        val composed = CopyOnWriteArrayList<String>()
        rule.runOnIdle {
            Composer.setTracer(
                object : CompositionTracer {
                    override fun isTraceInProgress() = true

                    override fun traceEventStart(
                        key: Int,
                        dirty1: Int,
                        dirty2: Int,
                        info: String,
                    ) {
                        composed += info.substringBefore(' ')
                    }

                    override fun traceEventEnd() = Unit
                },
            )
        }
        try {
            for (tick in 1..20) {
                playback.mutable.update { it.copy(positionS = tick / 2.0) }
                rule.waitForIdle()
            }
        } finally {
            rule.runOnIdle { Composer.setTracer(null) }
        }
        val ours = composed.filter { it.startsWith("app.moreader.") }
        println("recomposed in 20 ticks: ${composed.size} composables, ${ours.size} of the app: ${ours.groupingBy { it }.eachCount()}")
        assertTrue("the bar follows the position", ours.any { "MiniPlayer" in it })
        assertEquals(emptyList<String>(), ours.filter { "SignedInRoot" in it || "LibraryScaffold" in it || "WorkGrid" in it })
    }

    /** The offline services of one login on the scripted server (also what the tests below put into Room). */
    private fun fixture(): AccountFixture = fixture ?: AccountFixture(fake, folder.newFolder("files")).also { fixture = it }

    private fun account(): AccountServices = fixture().services()

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `every row of the Menu opens its page, and back returns to the Menu`() {
        fake.json("GET", "/api/v1/facets", """{"genres":[],"formats":[],"languages":[]}""")
        fake.json("GET", "/api/v1/me/libraries", "[]")
        var checks = 0
        show(withDownloads = true, languages = true, appearance = true, checkForUpdates = { checks++ })
        rule.waitForText("Dune")
        runBlocking { account().filters!!.refresh() }
        openTab(R.string.tab_menu)
        rule.onNodeWithText("arthur").assertIsDisplayed()

        rule.onNodeWithTag(MenuTags.DOWNLOADS).performClick()
        rule.onNodeWithTag(DownloadsTags.STORAGE).assertIsDisplayed()
        rule.onNodeWithTag("tab-${R.string.tab_menu}").assertDoesNotExist()
        rule.onNodeWithTag(DownloadsTags.BOOKS).performClick()
        rule.waitForText(string(R.string.downloads_empty))
        rule.onNodeWithTag(DownloadsTags.BOOKS_BACK).performClick()
        rule.onNodeWithTag(DownloadsTags.STORAGE_BACK).performClick()
        rule.onNodeWithTag(MenuTags.SCREEN).assertIsDisplayed()

        rule.await { rule.onAllNodesWithTag("menu-${R.string.library_settings}").fetchSemanticsNodes().isNotEmpty() }
        row(R.string.library_settings).performClick()
        rule.onNodeWithTag(LibrarySettingsTags.SCREEN).assertIsDisplayed()
        back()
        row(R.string.menu_languages).performClick()
        rule.onNodeWithTag(LanguagesTags.SCREEN).assertIsDisplayed()
        back()
        row(R.string.menu_libraries).performClick()
        rule.onNodeWithTag(LibrariesTags.SCREEN).assertIsDisplayed()
        back()
        row(R.string.menu_appearance).performClick()
        rule.onNodeWithText(string(R.string.appearance_close)).assertIsDisplayed().performClick()
        row(R.string.menu_check_updates).performClick()
        rule.await { checks == 1 }
        rule.onNodeWithTag(MenuTags.SCREEN).assertIsDisplayed()

        // The system's Back on a tab goes to the Library.
        rule.runOnUiThread { rule.activity.onBackPressedDispatcher.onBackPressed() }
        rule.waitForText("Dune")
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `Downloads and storage shows what runs and failed, and the Menu says so with a dot`() {
        put(1, DownloadState.COMPLETE, bytes = 2_000_000)
        show(withDownloads = true)
        rule.waitForText("Dune")
        rule.onNodeWithTag(MenuTags.DOT, useUnmergedTree = true).assertDoesNotExist()
        openTab(R.string.tab_menu)
        rule.waitForText(string(R.string.downloads_status_used, "2.0 MB"))

        put(3, DownloadState.QUEUED)
        rule.waitForText(string(R.string.downloads_status_waiting, 1))
        rule.onNodeWithTag(MenuTags.DOT, useUnmergedTree = true).assertDoesNotExist()
        put(4, DownloadState.FAILED, error = "no room")
        rule.waitForText(
            ApplicationProvider
                .getApplicationContext<Context>()
                .resources
                .getQuantityString(R.plurals.downloads_status_failed, 1, 1),
        )
        rule.onNodeWithTag(MenuTags.DOT, useUnmergedTree = true).assertExists()

        rule.onNodeWithTag(MenuTags.DOWNLOADS).performClick()
        rule.await { rule.onAllNodesWithTag(DownloadsTags.row(4)).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithTag(DownloadsTags.row(3)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.download_failed, "no room")).assertIsDisplayed()
        rule.onNodeWithTag(DownloadsTags.row(1)).assertDoesNotExist()
        rule.onNodeWithText(string(R.string.downloads_books, 1)).assertExists()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `a waiting app update puts the dot on the Menu tab`() {
        show(updateWaiting = flowOf("0.3.0"), checkForUpdates = {})
        rule.waitForText("Dune")
        rule.onNodeWithTag(MenuTags.DOT, useUnmergedTree = true).assertExists()
        // TalkBack reads it on the tab, and the Menu says what it is about.
        rule
            .onNodeWithTag("tab-${R.string.tab_menu}")
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, string(R.string.menu_attention)))
        openTab(R.string.tab_menu)
        rule.waitForText(string(R.string.menu_update_available, "0.3.0"))
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `the Menu and the downloads work without the server`() {
        put(1, DownloadState.COMPLETE)
        show(withDownloads = true)
        rule.waitForText("Dune")
        fake.stop()

        openTab(R.string.tab_menu)
        rule.onNodeWithTag(MenuTags.DOWNLOADS).performClick()
        rule.onNodeWithTag(DownloadsTags.USED).assertIsDisplayed()
        rule.onNodeWithTag(DownloadsTags.WIFI).assertExists()
        rule.onNodeWithTag(DownloadsTags.BOOKS).performClick()
        rule.await { rule.onAllNodesWithTag(DownloadsTags.row(1)).fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `On this phone shows only what is here, and keeps the other filters`() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val phone = PhoneBooks(fixture().filesDir, fixture().db, Media3AudioTags(context), pdfCover = { null })
        runBlocking { phone.import(listOf(PhoneFixtures.source("book.epub")), 0, 0, false) }
        show(withDownloads = true, phone = phone)
        rule.waitForText("Dune")
        rule.onNodeWithTag(LibraryTags.FILTER).performClick()
        rule.onNodeWithTag(FilterTags.format(ItemKind.Epub)).performScrollTo().performClick()
        rule.onNodeWithTag(FilterTags.APPLY).performClick()

        fun toggleOnPhone() {
            rule.onNodeWithTag(LibraryTags.FILTER).performClick()
            rule.onNodeWithTag(FilterTags.ON_PHONE).performScrollTo().performClick()
            rule.onNodeWithTag(FilterTags.APPLY).performClick()
        }
        toggleOnPhone()
        rule.waitForText("The Phone & the Book")
        rule.onNodeWithText("Dune").assertDoesNotExist()
        rule.onNodeWithText(string(R.string.phone_chip), substring = true).assertExists()

        toggleOnPhone()
        rule.onNodeWithTag(FilterTags.LINE).assertIsDisplayed()
        rule.onNodeWithTag(LibraryTags.FILTER).performClick()
        rule.onNodeWithTag(FilterTags.format(ItemKind.Epub)).performScrollTo().assertIsSelected()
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
        rule.onNodeWithTag(SelectionTags.MENU).assertIsDisplayed()
        rule.onNodeWithTag(PhoneBadgeTags.BADGE, useUnmergedTree = true).assertIsDisplayed()

        // The filter: only what is here.
        rule.onNodeWithTag(LibraryTags.FILTER).performClick()
        rule.onNodeWithTag(FilterTags.ON_PHONE).performScrollTo().performClick()
        rule.onNodeWithTag(FilterTags.APPLY).performClick()
        rule.onNodeWithTag(FilterTags.LINE).assertIsDisplayed()
        // The filter is applied in the background.
        rule.await { rule.onAllNodesWithText("Dune").fetchSemanticsNodes().isEmpty() }
        rule.waitForText("The Phone & the Book")

        rule.onNodeWithTag("work-${-added.id}").performClick()
        // The page reads its book from Room: it has a moment of loading before the Read button is there.
        rule.await { rule.onAllNodesWithTag(PhoneBookTags.PRIMARY).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithTag(PhoneBookTags.SCREEN).assertIsDisplayed()
        rule.onNodeWithTag(PhoneBookTags.PRIMARY).assertIsDisplayed()
        rule.onNodeWithText("The Phone & the Book").assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `adding books is in the menu of Books and Series, with nothing selected, and Folders has no menu`() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val phone = PhoneBooks(fixture().filesDir, fixture().db, Media3AudioTags(context), pdfCover = { null })
        show(withDownloads = true, phone = phone)
        rule.waitForText("Dune")
        for (view in listOf(LibraryView.Books, LibraryView.Series)) {
            rule.onNodeWithTag(LibraryTags.view(view)).performClick()
            rule.onNodeWithTag(SelectionTags.MENU).performClick()
            rule.onNodeWithTag(LibraryTags.ADD_BOOKS).assertIsDisplayed()
            rule.onNodeWithTag(SelectionTags.SELECT).performClick()
            rule.onNodeWithTag(SelectionTags.END).performClick()
        }

        rule.onNodeWithTag(LibraryTags.view(LibraryView.Folders)).performClick()

        rule.onNodeWithTag(SelectionTags.MENU).assertDoesNotExist()
        rule.onNodeWithTag(LibraryTags.FILTER).assertIsDisplayed()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `a long press selects, a tap then toggles, and Back ends the selection before anything else`() {
        show(withDownloads = true)
        rule.waitForText("Dune")
        rule.onNodeWithTag(SelectionTags.LINE).assertDoesNotExist()

        rule.onNodeWithTag("work-1").performTouchInput { longClick() }
        rule.onNodeWithTag(SelectionTags.LINE).assertIsDisplayed()
        rule.onNodeWithTag("work-1").assertIsSelected()
        rule.onNodeWithTag("work-2").assertIsNotSelected().performClick()
        rule.onNodeWithTag("work-2").assertIsSelected()
        rule.onNodeWithText(rule.activity.getString(R.string.sel_selected, "2")).assertIsDisplayed()

        rule.runOnUiThread { rule.activity.onBackPressedDispatcher.onBackPressed() }

        rule.onNodeWithTag(SelectionTags.LINE).assertDoesNotExist()
        rule.onNodeWithTag("work-1").performClick()
        rule.waitForText("About Dune.")
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `the Menu signs out, also without an account`() {
        show()
        rule.waitForText("Dune")
        rule.onNodeWithTag("tab-${R.string.tab_journal}").assertDoesNotExist()
        openTab(R.string.tab_menu)
        rule.onNodeWithText("arthur").assertIsDisplayed()
        row(R.string.menu_sign_out).performClick()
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
    fun `a book in the Continue row opens its reader at once, and back returns to the Library`() {
        fake.json(
            "GET",
            "/api/v1/continue",
            """[{"item_id":12,"work_id":1,"kind":"comic","title":"Half read",""" +
                """"authors":[],"percent":50.0,"updated_at":5}]""",
        )
        fake.json("GET", "/api/v1/items/12/progress", "null")
        fake.json(
            "GET",
            "/api/v1/items/12",
            """{"id":12,"work_id":1,"work_title":"Half read","authors":[],"library_id":1,"kind":"comic","files_count":1,"missing":false}""",
        )
        fake.json("GET", "/api/v1/items/12/pages", """{"count":1,"pages":[{"index":0,"name":"1.jpg","width":100,"height":100}]}""")
        show()
        rule.waitForText("Half read")
        rule.onNodeWithTag(LibraryTags.continueItem(12)).performClick()
        rule.await { fake.requests.any { it.url.encodedPath == "/api/v1/items/12/pages" } }
        rule.onNodeWithTag("tab-${R.string.tab_library}").assertDoesNotExist()
        rule.runOnUiThread { rule.activity.onBackPressedDispatcher.onBackPressed() }
        rule.waitForText("Dune")
        rule.onNodeWithTag(DetailTags.TITLE).assertDoesNotExist()
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `what was read is in the Continue row as soon as the server has the place`() {
        fake.json("GET", "/api/v1/items/12/progress", "null")
        fake.json(
            "PUT",
            "/api/v1/items/12/progress",
            """{"item_id":12,"locator":{"page":5},"percent":50.0,"updated_at":5,"changed_at":6}""",
        )

        fun read(
            item: Int,
            title: String,
        ) = """{"item_id":$item,"work_id":1,"kind":"comic","title":"$title","authors":[],"percent":50.0,"updated_at":5}"""
        // More than fit on the screen: the row could keep the first of them in its place.
        val before = (21..26).map { read(it, "Older $it") }
        fake.json("GET", "/api/v1/continue", before.joinToString(",", "[", "]"))
        show(withDownloads = true)
        rule.waitForText("Older 21")
        fake.json("GET", "/api/v1/continue", (listOf(read(12, "Half read")) + before).joinToString(",", "[", "]"))
        rule.onNodeWithText("Half read").assertDoesNotExist()

        runBlocking { fixture().progress.put(12, PutProgressRequestDto(JsonObject(mapOf("page" to JsonPrimitive(5))), 50.0, 5)) }

        rule.waitForText("Half read")
        rule.onNodeWithTag(LibraryTags.continueItem(12)).assertIsDisplayed()
        rule.waitUntil(5_000) { rule.onNodeWithTag(LibraryTags.continueItem(12)).getBoundsInRoot().left >= 0.dp }
    }

    @Test
    @Config(qualifiers = "w411dp-h891dp")
    fun `an audiobook in the Continue row plays at once`() {
        fake.json(
            "GET",
            "/api/v1/continue",
            """[{"item_id":11,"work_id":1,"kind":"audio","title":"Half read",""" +
                """"authors":[],"percent":50.0,"updated_at":5,"position_s":3725.0}]""",
        )
        show()
        rule.waitForText("Half read")
        rule.onNodeWithTag(LibraryTags.continueItem(11)).performClick()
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
        for (tab in listOf(R.string.tab_library, R.string.tab_journal, R.string.tab_menu)) {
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
