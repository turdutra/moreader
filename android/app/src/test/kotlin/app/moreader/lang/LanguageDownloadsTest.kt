package app.moreader.lang

import app.moreader.data.lang.LanguageDownloads
import app.moreader.data.lang.LanguagePack
import app.moreader.data.lang.LocalDictionaries
import app.moreader.data.lang.Translation
import app.moreader.data.lang.Translator
import app.moreader.data.lang.fractionOf
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** A translation model download that fails says why, so the user can act on it (a blocked host, Play services). */
@RunWith(RobolectricTestRunner::class)
class LanguageDownloadsTest {
    @get:Rule val tmp = TemporaryFolder()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun tearDown() = scope.cancel()

    private class FailingTranslator(
        private val failure: Exception?,
    ) : Translator {
        override val available = true

        override fun supported() = listOf("en", "pt")

        override suspend fun downloaded() = setOf("en")

        override suspend fun download(
            language: String,
            wifiOnly: Boolean,
        ): Boolean {
            failure?.let { throw it }
            return false
        }

        override suspend fun delete(language: String) = Unit

        override suspend fun translate(
            text: String,
            source: String,
            target: String,
        ) = Translation.Unavailable
    }

    private fun downloads(translator: Translator) = LanguageDownloads(scope, LocalDictionaries(tmp.newFolder()), translator) { true }

    @Test fun `an unknown size is no fraction, not a negative one`() {
        assertNull(fractionOf(-1))
        assertEquals(0.5f, fractionOf(50))
    }

    @Test fun `the engine's reason is kept when a model download fails`() {
        val downloads = downloads(FailingTranslator(IllegalStateException("Failed to download model: host unreachable")))
        downloads.model("pt")
        val pack = LanguagePack(LanguagePack.Kind.Model, "pt")
        val state = runBlocking { withTimeout(5_000) { downloads.state.first { it[pack]?.failed == true } } }
        assertEquals("Failed to download model: host unreachable", state.getValue(pack).error)
    }

    @Test fun `a refusal without an exception is a failure with no reason`() {
        val downloads = downloads(FailingTranslator(null))
        downloads.model("pt")
        val pack = LanguagePack(LanguagePack.Kind.Model, "pt")
        val state = runBlocking { withTimeout(5_000) { downloads.state.first { it[pack]?.failed == true } } }
        assertTrue(state.getValue(pack).failed)
        assertNull(state.getValue(pack).error)
    }
}
