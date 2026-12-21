package app.moreader.lang

import app.moreader.data.lang.Dictionary
import app.moreader.data.lang.DictionaryAnswer
import app.moreader.data.lang.DictionaryEntry
import app.moreader.data.lang.DictionaryState
import app.moreader.data.lang.LookupController
import app.moreader.data.lang.LookupQuery
import app.moreader.data.lang.Translation
import app.moreader.data.lang.TranslationState
import app.moreader.data.lang.Translator
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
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

/** The popup over a selection: debounced, only the latest selection, each half on its own. */
@OptIn(ExperimentalCoroutinesApi::class)
class LookupControllerTest {
    private val dictionary = FakeDictionary()
    private val translator = FakeTranslator()

    private fun TestScope.controller(target: String = "pt") =
        LookupController(backgroundScope, dictionary, translator, target = { target })

    @Test fun `a selection that is being dragged is looked up once, when it rests`() =
        runTest {
            val c = controller()
            c.show("kick", "en")
            advanceTimeBy(100)
            c.show("kicked the", "en")
            advanceTimeBy(100)
            c.show("kicked the bucket", "en")
            runCurrent()
            assertEquals(DictionaryState.Loading, c.state.value.dictionary)
            assertEquals("kicked the bucket", c.state.value.text)
            advanceUntilIdle()
            advanceTimeBy(LookupController.DEBOUNCE_MS)
            runCurrent()
            assertEquals(listOf("kicked the bucket en>pt"), translator.asked)
            assertEquals(listOf(Triple("en", "kicked the bucket", "pt" as String?)), dictionary.asked)
            assertEquals(TranslationState.Result(Translation.Done("<kicked the bucket>")), c.state.value.translation)
        }

    private fun TestScope.settle() {
        advanceTimeBy(LookupController.DEBOUNCE_MS + 1)
        runCurrent()
    }

    @Test fun `the dictionary does not wait for a slow translation`() =
        runTest {
            translator.delayMs = 5_000
            val c = controller()
            c.show("kick", "en-GB")
            settle()
            assertEquals(
                "kick",
                (c.state.value.dictionary as DictionaryState.Found)
                    .answer.phrase
                    .single()
                    .word,
            )
            assertEquals(TranslationState.Loading, c.state.value.translation)
            advanceTimeBy(5_000)
            runCurrent()
            assertEquals(TranslationState.Result(Translation.Done("<kick>")), c.state.value.translation)
        }

    @Test fun `empty states say what is missing`() =
        runTest {
            val c = controller()
            translator.result = { Translation.ModelMissing(listOf("pt")) }
            c.show("chat", "fr")
            settle()
            assertEquals(DictionaryState.NoDictionary("fr"), c.state.value.dictionary)
            assertEquals(TranslationState.Result(Translation.ModelMissing(listOf("pt"))), c.state.value.translation)

            c.show("nothing", "en")
            settle()
            assertEquals(DictionaryState.NotFound, c.state.value.dictionary)

            c.show("word ".repeat(20), "en")
            settle()
            assertEquals(DictionaryState.TooLong, c.state.value.dictionary)

            translator.available = false
            c.show("kick", "en")
            settle()
            assertEquals(TranslationState.Result(Translation.Unavailable), c.state.value.translation)
        }

    @Test fun `no translation into the book's own language or from an unknown one`() =
        runTest {
            val c = controller(target = "en")
            c.show("kick", "en")
            settle()
            assertEquals(TranslationState.None, c.state.value.translation)
            assertEquals(null, dictionary.asked.last().third)
            c.show("kick", null)
            settle()
            assertEquals(DictionaryState.NoDictionary(null), c.state.value.dictionary)
            assertEquals(TranslationState.None, c.state.value.translation)
            assertEquals(emptyList<String>(), translator.asked)
        }

    @Test fun `after the popup closes the same words are asked again`() =
        runTest {
            dictionary.has = emptySet()
            val c = controller()
            c.show("kick", "en")
            settle()
            assertEquals(DictionaryState.NoDictionary("en"), c.state.value.dictionary)
            dictionary.has = setOf("en")
            c.show("kick", "en")
            settle()
            assertEquals("still the same popup", 1, dictionary.asked.size)
            c.forget()
            c.show("kick", "en")
            settle()
            assertEquals(2, dictionary.asked.size)
        }
}
