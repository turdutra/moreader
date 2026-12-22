package app.moreader.account

import android.content.Context
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.account.AccountSettingsRepository
import app.moreader.data.account.AccountSettingsStore
import app.moreader.data.account.DeviceSettings
import app.moreader.data.api.AccountSettingsDto
import app.moreader.data.api.ApiJson
import app.moreader.data.lang.LanguageDownloads
import app.moreader.data.lang.LanguagePrefs
import app.moreader.data.lang.LocalDictionaries
import app.moreader.data.lang.Translation
import app.moreader.data.lang.Translator
import app.moreader.data.sync.OutboxKinds
import app.moreader.i18n.AppLanguage
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.await
import app.moreader.ui.setup.FirstLoginGate
import app.moreader.ui.setup.SetupActions
import app.moreader.ui.setup.SetupScreen
import app.moreader.ui.setup.SetupTags
import app.moreader.ui.setup.SetupViewModel
import app.moreader.ui.theme.AppAppearance
import app.moreader.ui.theme.AppearanceStore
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
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

private const val NEW_ACCOUNT = """{"dictionaries":[],"setup_done":false}"""
private const val DOWN = """{"error":"internal","message":"down"}"""
private const val SET_UP =
    """{"ui_language":"pt-BR","appearance":"dark","translation_target":"fr","dictionaries":["de"],"setup_done":true}"""

/** The settings of the account on this device (ADR 0025): the first-login setup, and what sign-in and sync apply. */
@Config(qualifiers = "en-rUS-w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class FirstLoginTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    @get:Rule val tmp = TemporaryFolder()

    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val fake = FakeServer()
    private lateinit var account: AccountFixture

    /** What the device was told to do. */
    private val applied = mutableListOf<String>()
    private val device =
        object : DeviceSettings {
            override suspend fun language(value: String) {
                applied += "language $value"
            }

            override suspend fun appearance(value: String) {
                applied += "appearance $value"
            }

            override suspend fun translationTarget(code: String) {
                applied += "target $code"
            }
        }

    internal object NoTranslator : Translator {
        /** The models it was asked to fetch. */
        val fetched = java.util.concurrent.CopyOnWriteArrayList<String>()

        override var available = false

        override fun supported() = listOf("en", "fr", "pt")

        override suspend fun downloaded() = emptySet<String>()

        override suspend fun download(
            language: String,
            wifiOnly: Boolean,
        ): Boolean {
            fetched += language
            return true
        }

        override suspend fun delete(language: String) = Unit

        override suspend fun translate(
            text: String,
            source: String,
            target: String,
        ) = Translation.Unavailable
    }

    private val store by lazy {
        AccountSettingsStore(
            PreferenceDataStoreFactory.create(scope = scope) { tmp.newFile("account.preferences_pb").also { it.delete() } },
        )
    }

    private fun repository() =
        AccountSettingsRepository(
            api = account.api,
            store = store,
            writer = account.writer,
            device = device,
            // The gate may still ask in the background while tearDown closes the database: then nothing waits.
            waiting = { runCatching { queued() }.getOrDefault(emptyList()).isNotEmpty() },
        )

    private fun queued() =
        runBlocking { account.db.outbox().all(account.serverId, account.userId) }
            .filter { it.kind == OutboxKinds.SETTINGS_PATCH }

    @Before fun setUp() {
        NoTranslator.available = false
        fake.start()
        account = AccountFixture(fake, tmp.newFolder("files"))
    }

    @After fun tearDown() {
        scope.cancel()
        account.close()
        fake.stop()
    }

    @Test fun `sign-in applies what the account chose, and later only what changed`() =
        runBlocking {
            fake.json("GET", "/api/v1/me/settings", SET_UP)
            val repository = repository()

            assertTrue(repository.refresh())
            assertEquals(listOf("language pt-BR", "appearance dark", "target fr"), applied)
            assertEquals(listOf("de"), repository.current()!!.dictionaries)

            // Nothing new: what the user did in the phone's own settings meanwhile is left alone.
            applied.clear()
            repository.refresh()
            assertEquals(emptyList<String>(), applied)

            fake.json("GET", "/api/v1/me/settings", SET_UP.replace("\"dark\"", "\"light\""))
            repository.refresh()
            assertEquals(listOf("appearance light"), applied)
        }

    @Test fun `a choice made here is queued, and the server's older answer does not undo it`() =
        runBlocking {
            fake.json("GET", "/api/v1/me/settings", SET_UP)
            fake.json("PATCH", "/api/v1/me/settings", SET_UP.replace("\"dark\"", "\"system\""))
            val repository = repository()
            repository.refresh()
            applied.clear()

            repository.save(
                app.moreader.data.account
                    .SettingsChange(appearance = "system"),
            )
            assertEquals(listOf("appearance system"), applied)
            assertEquals("system", repository.current()!!.appearance)
            assertEquals(1, queued().size)

            // Not sent yet: the server still says dark.
            repository.refresh()
            assertEquals("system", repository.current()!!.appearance)

            account.drain()
            assertEquals(0, queued().size)
            val sent = fake.requests.single { it.method == "PATCH" }
            assertEquals("""{"appearance":"system"}""", sent.body!!.utf8())
        }

    @Test fun `the changes feed brings the settings of another device`() =
        runBlocking {
            val feed =
                """{"server_time":1,"reviews":[],"reads":[],"collections":[],"collection_works":[],"hidden_works":[],""" +
                    """"annotations":[],"hidden_libraries":[],"settings":$SET_UP}"""
            fake.json("GET", "/api/v1/me/changes", feed)
            fake.json("GET", "/api/v1/progress", """{"server_time":1,"progress":[]}""")
            val repository = repository()
            val sync =
                app.moreader.data.sync.SyncRepository(
                    api = account.api,
                    db = account.db,
                    serverId = account.serverId,
                    userId = account.userId,
                    settings = repository,
                )

            sync.sync()

            assertEquals(listOf("language pt-BR", "appearance dark", "target fr"), applied)
            assertTrue(repository.current()!!.setupDone)
        }

    @Test fun `a new account sees the setup once, and its choices are applied and saved`() {
        fake.json("GET", "/api/v1/me/settings", NEW_ACCOUNT)
        fake.json(
            "GET",
            "/api/v1/dictionaries",
            """[{"lang":"en","size":1000,"entries":1,"forms":0,"phrases":0,"translations":0,"targets":["pt"],""" +
                """"built_at":1,"source":"x","license":"l","attribution":"a"}]""",
        )
        val repository = repository()
        val appearance = AppearanceStore(context)
        val dictionaries = LocalDictionaries(tmp.newFolder("dictionaries"))
        val downloads = LanguageDownloads(scope, dictionaries, NoTranslator) { true }
        val prefs =
            LanguagePrefs(
                PreferenceDataStoreFactory.create(scope = scope) { tmp.newFile("lang.preferences_pb").also { it.delete() } },
            )
        NoTranslator.available = true
        NoTranslator.fetched.clear()
        runBlocking { prefs.setTarget("pt") }
        val viewModel =
            SetupViewModel(
                account.api,
                repository,
                dictionaries,
                downloads,
                NoTranslator,
                prefs,
                appearance,
                originalLanguage = AppLanguage.System,
                shownLanguage = AppLanguage.English,
                onUnauthorized = {},
            )
        var login by mutableStateOf(1L)
        rule.setContent {
            MoreaderTheme {
                FirstLoginGate(
                    repository,
                    login,
                    setup = {
                        val state by viewModel.state.collectAsStateWithLifecycle()
                        SetupScreen(
                            state,
                            SetupActions(
                                onLanguage = viewModel::pickLanguage,
                                onAppearance = viewModel::pickAppearance,
                                onTarget = viewModel::pickTarget,
                                onDictionary = viewModel::toggleDictionary,
                                onContinue = viewModel::finish,
                                onSkip = { viewModel.skip {} },
                            ),
                        )
                    },
                    content = { Text("The library") },
                )
            }
        }
        rule.await { rule.onAllNodesWithTag(SetupTags.dictionary("en")).fetchSemanticsNodes().isNotEmpty() }

        // The two things, each with its line.
        rule.onNodeWithText("Translate sentences").assertExists()
        rule.onNodeWithText("Turns the text you select into your language.").assertExists()
        rule.onNodeWithText("Look up words").assertExists()
        rule.onNodeWithText("A dictionary: explains what a word means", substring = true).assertExists()
        // What "Continue" will fetch besides the dictionaries is said on the screen.
        rule.onNodeWithText("translation model", substring = true).assertExists()
        rule.onNodeWithText("Português (Brasil)").performClick()
        rule.onNodeWithText("Dark").performScrollTo().performClick()
        // The preview: applied before anything is saved.
        assertEquals(AppAppearance.Dark, appearance.state.value)
        assertEquals(0, queued().size)
        rule.onNodeWithTag(SetupTags.dictionary("en")).performScrollTo().performClick()
        rule.onNodeWithText("Continue").performScrollTo().performClick()

        rule.await { rule.onAllNodesWithTag(SetupTags.SCREEN).fetchSemanticsNodes().isEmpty() }
        rule.onNodeWithText("The library").assertExists()
        rule.await { queued().size == 1 }
        val sent = queued().single().payloadJson
        for (expected in listOf(
            "\"ui_language\":\"pt-BR\"",
            "\"appearance\":\"dark\"",
            "\"dictionaries\":[\"en\"]",
            "\"setup_done\":true",
        )) {
            assertTrue("$expected is not in $sent", expected in sent)
        }
        // The device is told after the choice is queued.
        rule.await { "language pt-BR" in applied }
        // The ticked dictionary is being fetched, and the translation model of the chosen language.
        rule.await { fake.requests.any { it.url.encodedPath == "/api/v1/dictionaries/en/file" } }
        rule.await { NoTranslator.fetched.toList() == listOf("pt") }

        // The next sign-in on this device goes straight in, though the server has not heard yet.
        login = 2L
        rule.waitForIdle()
        rule.onNodeWithText("The library").assertExists()
    }

    @Test fun `skipping only marks the setup done, and puts the preview back`() {
        fake.json("GET", "/api/v1/me/settings", NEW_ACCOUNT)
        fake.json("GET", "/api/v1/dictionaries", "[]")
        val repository = repository()
        // Before any view model: blocking the main thread while one is at work would hold it up.
        runBlocking { repository.refresh() }
        val appearance = AppearanceStore(context)
        appearance.set(AppAppearance.System)
        val dictionaries = LocalDictionaries(tmp.newFolder("dictionaries"))
        var restored: AppLanguage? = null
        val viewModel =
            SetupViewModel(
                account.api,
                repository,
                dictionaries,
                LanguageDownloads(scope, dictionaries, NoTranslator) { true },
                NoTranslator,
                LanguagePrefs(
                    PreferenceDataStoreFactory.create(scope = scope) { tmp.newFile("lang.preferences_pb").also { it.delete() } },
                ),
                appearance,
                originalLanguage = AppLanguage.System,
                shownLanguage = AppLanguage.English,
                onUnauthorized = {},
            )
        rule.setContent {
            MoreaderTheme {
                val state by viewModel.state.collectAsStateWithLifecycle()
                SetupScreen(
                    state,
                    SetupActions(
                        viewModel::pickLanguage,
                        viewModel::pickAppearance,
                        viewModel::pickTarget,
                        viewModel::toggleDictionary,
                        viewModel::finish,
                        onSkip = { viewModel.skip { restored = it } },
                    ),
                )
            }
        }
        // No Play services here: there is no "Translate" to offer.
        rule.onNodeWithText("Look up words").assertExists()
        rule.onNodeWithText("Translate sentences").assertDoesNotExist()
        rule.onNodeWithTag(SetupTags.TARGET).assertDoesNotExist()
        rule.onNodeWithText("Light").performScrollTo().performClick()
        rule.onNodeWithText("Skip").performScrollTo().performClick()

        rule.await { queued().size == 1 }
        assertEquals("""{"fields":{"setup_done":true}}""", queued().single().payloadJson)
        assertEquals(AppAppearance.System, appearance.state.value)
        assertEquals(AppLanguage.System, restored)
        assertTrue(runBlocking { repository.current()!!.setupDone })
        assertNull(runBlocking { repository.current()!!.appearance })
    }

    @Test fun `an answer asked for before a choice does not take it back`() =
        runBlocking {
            fake.json("PATCH", "/api/v1/me/settings", SET_UP)
            val repository = repository()
            // Never asked before, so nothing is cached: only the count of choices tells the two apart.
            val asked = repository.snapshot()
            repository.save(
                app.moreader.data.account
                    .SettingsChange(appearance = "light"),
            )
            account.drain()
            assertEquals(0, queued().size)
            applied.clear()

            repository.receive(ApiJson.decodeFromString(AccountSettingsDto.serializer(), SET_UP), asked)

            assertEquals(emptyList<String>(), applied)
            assertNull(repository.current())
        }

    @Test fun `once the app was shown the setup waits for the next sign-in`() {
        fake.json("GET", "/api/v1/me/settings", DOWN, code = 500)
        val repository = repository()
        var login by mutableStateOf(1L)
        rule.setContent {
            MoreaderTheme {
                FirstLoginGate(repository, login, setup = { Text("Setup") }, content = { Text("The library") })
            }
        }
        rule.await { rule.onAllNodesWithText("The library").fetchSemanticsNodes().isNotEmpty() }

        // A later sync brings "not set up".
        val late = ApiJson.decodeFromString(AccountSettingsDto.serializer(), NEW_ACCOUNT)
        runBlocking { repository.receive(late, repository.snapshot()) }
        rule.await { runBlocking { repository.current()?.setupDone == false } }
        rule.waitForIdle()
        rule.onNodeWithText("The library").assertExists()
        rule.onNodeWithText("Setup").assertDoesNotExist()

        login = 2L
        rule.await { rule.onAllNodesWithText("Setup").fetchSemanticsNodes().isNotEmpty() }
    }

    @Test fun `an unreachable server never brings up the setup or holds the app`() {
        fake.json("GET", "/api/v1/me/settings", DOWN, code = 500)
        val repository = repository()
        // Even with "not set up" cached from before.
        val cached = ApiJson.decodeFromString(AccountSettingsDto.serializer(), NEW_ACCOUNT)
        runBlocking { repository.receive(cached, repository.snapshot()) }
        rule.setContent {
            MoreaderTheme {
                FirstLoginGate(
                    repository,
                    1L,
                    setup = { Text("Setup") },
                    online = kotlinx.coroutines.flow.MutableStateFlow(false),
                    content = { Text("The library") },
                )
            }
        }
        rule.await { rule.onAllNodesWithText("The library").fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithText("Setup").assertDoesNotExist()
    }

    @Test fun `skipping after the app was closed during the setup still goes back to what was there before`() {
        fake.json("GET", "/api/v1/me/settings", NEW_ACCOUNT)
        fake.json("GET", "/api/v1/dictionaries", "[]")
        val repository = repository()
        val appearance = AppearanceStore(context)
        appearance.set(AppAppearance.System)
        val dictionaries = LocalDictionaries(tmp.newFolder("dictionaries"))
        val prefs =
            LanguagePrefs(
                PreferenceDataStoreFactory.create(scope = scope) { tmp.newFile("lang.preferences_pb").also { it.delete() } },
            )

        fun visit(
            choice: AppLanguage,
            shown: AppLanguage,
        ) = SetupViewModel(
            account.api,
            repository,
            dictionaries,
            LanguageDownloads(scope, dictionaries, NoTranslator) { true },
            NoTranslator,
            prefs,
            appearance,
            originalLanguage = choice,
            shownLanguage = shown,
            onUnauthorized = {},
        )
        runBlocking { repository.refresh() }
        val first = visit(AppLanguage.System, AppLanguage.English)
        rule.waitForIdle()
        first.pickAppearance(AppAppearance.Dark)

        // The app is closed; what was previewed is what the device now holds.
        val second = visit(AppLanguage.Portuguese, AppLanguage.Portuguese)
        rule.waitForIdle()
        var restored: AppLanguage? = null
        second.skip { restored = it }

        rule.await { queued().size == 1 }
        assertEquals(AppLanguage.System, restored)
        assertEquals(AppAppearance.System, appearance.state.value)
    }
}
