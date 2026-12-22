package app.moreader.lang

import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import app.moreader.data.lang.LanguageDownloads
import app.moreader.data.lang.LanguagePack
import app.moreader.data.lang.LocalDictionaries
import app.moreader.data.lang.StoredPendingPacks
import app.moreader.data.lang.Translation
import app.moreader.data.lang.Translator
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.util.concurrent.CopyOnWriteArrayList

/** A download that had to wait for Wi-Fi, or lost the network, starts again by itself, after a restart too. */
@RunWith(RobolectricTestRunner::class)
class PendingDownloadsTest {
    @get:Rule val tmp = TemporaryFolder()

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val fake = FakeServer()
    private val dictionaryPack = LanguagePack(LanguagePack.Kind.Dictionary, "en")
    private val modelPack = LanguagePack(LanguagePack.Kind.Model, "pt")

    private class RecordingTranslator : Translator {
        val fetched = CopyOnWriteArrayList<String>()
        override val available = true

        override fun supported() = listOf("en", "pt")

        override suspend fun downloaded() = setOf("en")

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

    private val translator = RecordingTranslator()
    private val store by lazy {
        StoredPendingPacks(
            PreferenceDataStoreFactory.create(scope = scope) { tmp.newFile("pending.preferences_pb").also { it.delete() } },
        )
    }

    private fun downloads(wifi: () -> Boolean) =
        LanguageDownloads(scope, LocalDictionaries(tmp.newFolder()), translator, store) { wifi() }

    private fun api() = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)

    private suspend fun waitFor(condition: suspend () -> Boolean) = withTimeout(10_000) { while (!condition()) delay(20) }

    @Before fun setUp() {
        fake.start()
    }

    @After fun tearDown() {
        scope.cancel()
        fake.stop()
    }

    @Test fun `what waited for Wi-Fi is fetched when the app starts again on it`() =
        runBlocking {
            // The server does not have the file (any more): asked once, then given up.
            val before = downloads { false }
            before.dictionary(api(), "en") {}
            before.model("pt")
            withTimeout(5_000) { before.state.first { s -> s.size == 2 && s.values.all { it.waitingForWifi } } }
            assertEquals(setOf(dictionaryPack, modelPack), store.all())
            assertEquals(emptyList<String>(), translator.fetched.toList())

            downloads { true }.resume(api()) {}

            waitFor { store.all().isEmpty() }
            assertEquals(listOf("pt"), translator.fetched.toList())
            assertEquals(1, fake.requests.count { it.url.encodedPath == "/api/v1/dictionaries/en/file" })
        }

    @Test fun `a dictionary is kept for later when the server or the network fails`() =
        runBlocking {
            fake.json("GET", "/api/v1/dictionaries/en/file", """{"error":"internal","message":"busy"}""", code = 503)
            val downloads = downloads { true }
            downloads.dictionary(api(), "en") {}
            withTimeout(5_000) { downloads.state.first { it[dictionaryPack]?.failed == true } }
            assertEquals(setOf(dictionaryPack), store.all())

            // Deleting it (or signing out) means it is not wanted any more.
            downloads.forget(dictionaryPack)
            assertEquals(emptySet<LanguagePack>(), store.all())
            assertEquals(0, downloads.finished.value)
            downloads.model("pt")
            // What a panel that waits for the model listens to.
            withTimeout(5_000) { downloads.finished.first { it == 1 } }
            downloads.cancelAll()
            assertEquals(emptySet<LanguagePack>(), store.all())
        }
}
