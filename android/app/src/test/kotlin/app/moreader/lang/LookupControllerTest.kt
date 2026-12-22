package app.moreader.lang

import app.moreader.data.lang.Dictionary
import app.moreader.data.lang.DictionaryAnswer
import app.moreader.data.lang.DictionaryEntry
import app.moreader.data.lang.DictionaryState
import app.moreader.data.lang.LookupController
import app.moreader.data.lang.LookupKind
import app.moreader.data.lang.LookupQuery
import app.moreader.data.lang.Translation
import app.moreader.data.lang.TranslationState
import app.moreader.data.lang.Translator
import app.moreader.data.lang.canLookUp
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

private class FakeDictionary : Dictionary {
    val asked = mutableListOf<Triple<String, String, String?>>()
    var has = setOf("en")

    override suspend fun lookup(
        language: String,
        query: LookupQuery,
        target: String?,
    ): DictionaryAnswer? {
        asked += Triple(language, query.key, target)
        if (language !in has) return null
        val entries = if (query.key == "nothing") emptyList() else listOf(DictionaryEntry(query.key, "verb", emptyList(), emptyList()))
        return DictionaryAnswer(entries, emptyList(), "Wiktionary")
    }
}

private class FakeTranslator(
    override var available: Boolean = true,
) : Translator {
    val asked = mutableListOf<String>()
    var delayMs = 0L
    var result: (String) -> Translation = { Translation.Done("<$it>") }

    override fun supported() = listOf("en", "pt")

    override suspend fun downloaded() = setOf("en", "pt")

    override suspend fun download(
        language: String,
        wifiOnly: Boolean,
    ) = true

    override suspend fun delete(language: String) = Unit

    override suspend fun translate(
        text: String,
        source: String,
        target: String,
    ): Translation {
        delay(delayMs)
        asked += "$text $source>$target"
        return result(text)
    }
}

/** What the popup's buttons open: only what was pressed, only for the selection of now. */
@OptIn(ExperimentalCoroutinesApi::class)
class LookupControllerTest {
    private val dictionary = FakeDictionary()
    private val translator = FakeTranslator()
    private val finished = MutableStateFlow(0)
    private var onServer: Set<String>? = setOf("en", "fr")

    private fun TestScope.controller(target: String = "pt") =
        LookupController(backgroundScope, dictionary, translator, { target }, finished, { onServer })

    private fun LookupController.translated() = (state.value.translation as? TranslationState.Result)?.translation

    @Test fun `only what was asked for is asked`() =
        runTest {
            val c = controller()
            runCurrent()
            assertEquals(0, dictionary.asked.size + translator.asked.size)

            c.show(LookupKind.Dictionary, "kicked the bucket", "en-GB")
            runCurrent()
            assertEquals(listOf(Triple("en", "kicked the bucket", "pt" as String?)), dictionary.asked)
            assertEquals(emptyList<String>(), translator.asked)

            c.show(LookupKind.Translation, "kicked the bucket", "en-GB")
            runCurrent()
            assertEquals(listOf("kicked the bucket en>pt"), translator.asked)
            assertEquals(1, dictionary.asked.size)
            assertEquals(Translation.Done("<kicked the bucket>"), c.translated())
        }

    @Test fun `a late answer for an earlier selection is dropped`() =
        runTest {
            translator.delayMs = 5_000
            val c = controller()
            c.show(LookupKind.Translation, "kick", "en")
            advanceTimeBy(1_000)
            c.show(LookupKind.Translation, "bucket", "en")
            runCurrent()
            assertEquals("bucket", c.state.value.text)
            assertEquals(TranslationState.Loading, c.state.value.translation)
            advanceUntilIdle()
            advanceTimeBy(10_000)
            runCurrent()
            assertEquals(Translation.Done("<bucket>"), c.translated())
            assertEquals(listOf("bucket en>pt"), translator.asked)
        }

    @Test fun `empty states say what is missing`() =
        runTest {
            val c = controller()
            c.show(LookupKind.Dictionary, "chat", "fr")
            runCurrent()
            assertEquals(DictionaryState.NoDictionary("fr", onServer = true), c.state.value.dictionary)

            c.show(LookupKind.Dictionary, "Hund", "de")
            runCurrent()
            assertEquals(DictionaryState.NoDictionary("de", onServer = false), c.state.value.dictionary)

            onServer = null
            c.show(LookupKind.Dictionary, "chien", "fr")
            runCurrent()
            assertEquals(DictionaryState.NoDictionary("fr", onServer = null), c.state.value.dictionary)

            c.show(LookupKind.Dictionary, "nothing", "en")
            runCurrent()
            assertEquals(DictionaryState.NotFound, c.state.value.dictionary)
        }

    @Test fun `a book that does not say its language is looked up as English`() =
        runTest {
            val c = controller()
            c.show(LookupKind.Dictionary, "kick", null)
            runCurrent()
            assertEquals(listOf(Triple("en", "kick", "pt" as String?)), dictionary.asked)
            assertTrue(c.state.value.dictionary is DictionaryState.Found)
            assertEquals("the book still has none", null, c.state.value.source)
        }

    @Test fun `once the download is done the panel loads, without asking for it again`() =
        runTest {
            var missing = true
            translator.result = { if (missing) Translation.ModelMissing(listOf("pt")) else Translation.Done("<$it>") }
            val c = controller()
            c.show(LookupKind.Translation, "kick", "en")
            runCurrent()
            missing = false
            translator.delayMs = 5_000
            finished.value++
            runCurrent()
            assertEquals(TranslationState.Loading, c.state.value.translation)
            advanceTimeBy(5_001)
            runCurrent()
            assertEquals(Translation.Done("<kick>"), c.translated())
        }

    @Test fun `look up is only for a word or a short expression`() {
        assertTrue(canLookUp("kick", "en"))
        assertTrue(canLookUp("“kick the bucket!”", "en"))
        assertTrue(canLookUp("mother-in-law doesn't know", "en"))
        assertFalse(canLookUp("kick the old bucket", "en"))
        assertTrue("punctuation on its own is no word", canLookUp("kick , the bucket …", "en"))
        assertFalse(canLookUp(" ... ", "en"))
        assertTrue(canLookUp("kick the bucket", null))
        assertTrue(canLookUp("一二三四五六七八。", "ja"))
        assertFalse(canLookUp("一二三四五六七八九", "zh-TW"))
        for (language in listOf("yue", "th", "tha", "lo", "km", "my")) assertFalse(canLookUp("abcdefghi", language))
        // By the letters themselves, when the book says another language or none.
        assertFalse(canLookUp("一二三四五六七八九", "en"))
        assertFalse(canLookUp("กขคงจฉชซฌ", null))
        assertTrue("mostly Latin letters: words count", canLookUp("internationalisation 一二", "en"))
    }

    @Test fun `translate can only work into another language the engine knows`() {
        assertTrue(translator.canTranslate("en", "pt"))
        assertFalse(translator.canTranslate("pt", "pt"))
        assertFalse(translator.canTranslate(null, "pt"))
        assertFalse(translator.canTranslate("de", "pt"))
        translator.available = false
        assertFalse(translator.canTranslate("en", "pt"))
    }

    @Test fun `a missing dictionary is looked up again when the download is done`() =
        runTest {
            dictionary.has = emptySet()
            val c = controller()
            c.show(LookupKind.Dictionary, "kick", "en")
            runCurrent()
            assertEquals(DictionaryState.NoDictionary("en", onServer = true), c.state.value.dictionary)
            // Another download first: still missing, so it goes on waiting.
            finished.value++
            runCurrent()
            dictionary.has = setOf("en")
            finished.value++
            runCurrent()
            assertTrue(c.state.value.dictionary is DictionaryState.Found)
        }

    @Test fun `a missing model is asked for again when the download is done`() =
        runTest {
            var missing = true
            translator.result = { if (missing) Translation.ModelMissing(listOf("pt")) else Translation.Done("<$it>") }
            val c = controller()
            c.show(LookupKind.Translation, "kick", "en")
            runCurrent()
            assertEquals(Translation.ModelMissing(listOf("pt")), c.translated())
            missing = false
            finished.value++
            runCurrent()
            assertEquals(Translation.Done("<kick>"), c.translated())
        }

    @Test fun `after the panel closes the same words are asked again`() =
        runTest {
            val c = controller()
            c.show(LookupKind.Dictionary, "kick", "en")
            runCurrent()
            c.show(LookupKind.Dictionary, "kick", "en")
            runCurrent()
            assertEquals("still the same panel", 1, dictionary.asked.size)
            c.forget()
            c.show(LookupKind.Dictionary, "kick", "en")
            runCurrent()
            assertEquals(2, dictionary.asked.size)
        }
}
