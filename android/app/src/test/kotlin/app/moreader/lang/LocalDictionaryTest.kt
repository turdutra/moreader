package app.moreader.lang

import app.moreader.data.lang.LocalDictionaries
import app.moreader.data.lang.LocalDictionary
import app.moreader.data.lang.LookupQuery
import app.moreader.data.lang.primaryLanguage
import app.moreader.data.lang.words
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class LocalDictionaryTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val open = mutableListOf<LocalDictionary>()

    @After fun tearDown() = open.forEach { it.close() }

    private fun dictionary(language: String = "en"): LocalDictionary =
        LocalDictionary.open(DictionaryFixture.build(folder.newFile(), language))!!.also { open += it }

    private fun LocalDictionary.find(
        text: String,
        target: String? = "pt",
    ) = lookup(LookupQuery.parse(text)!!, target)

    // The same cases as the server's `text.rs`: both sides must cut and fold words alike.
    @Test fun `words are normalised like the server does`() {
        fun key(text: String) = words(text).joinToString(" ") { it.key }
        assertEquals("kicked the bucket", key("  “Kicked THE bucket!” "))
        assertEquals("one's", key("one’s"))
        assertEquals("well-known", key("well-known,"))
        assertEquals("end and start", key("end—and…start"))
        assertEquals("café", key("Café"))
        assertEquals("cooperate", key("co­operate"))
        assertEquals("क्", key("क्"))
        assertEquals("a b", key("a b"))
        assertNull(LookupQuery.parse(" ... "))
        assertNull(LookupQuery.parse("a".repeat(201)))
        assertNull(LookupQuery.parse("a ".repeat(13)))
        assertNotNull(LookupQuery.parse("a".repeat(200)))
        assertEquals("Hello World", LookupQuery.parse("\"Hello, World\"")!!.shown)
    }

    @Test fun `the expression comes first, found by its lemma form, then its words`() {
        val answer = dictionary().find("Kicked the bucket.")
        assertEquals(listOf("kick the bucket"), answer.phrase.map { it.word })
        assertEquals(listOf("bater as botas"), answer.phrase.single().translations)
        assertEquals(
            "To die.",
            answer.phrase
                .single()
                .senses
                .single()
                .glosses
                .single(),
        )
        assertEquals(listOf("Kicked", "the", "bucket"), answer.words.map { it.word })
        // "kicked" is found through the forms table, "the" is not in this dictionary.
        assertEquals(listOf("kick"), answer.words[0].entries.map { it.word })
        assertTrue(answer.words[1].entries.isEmpty())
        assertEquals("Wiktionary, CC BY-SA 4.0", answer.attribution)
    }

    @Test fun `an inflection the dictionary does not list is still matched word by word`() {
        // "kicking the bucket" is no form of its own: "kicking" is replaced by its lemma.
        assertEquals(listOf("kick the bucket"), dictionary().find("kicking the bucket").phrase.map { it.word })
        assertEquals(listOf("figure out"), dictionary().find("figured out").phrase.map { it.word })
    }

    @Test fun `english pronouns stand for the placeholders of expressions`() {
        assertEquals(listOf("pull someone's leg"), dictionary().find("pulled my leg").phrase.map { it.word })
        assertTrue("only English has them", dictionary("de").find("pulled my leg").phrase.isEmpty())
    }

    @Test fun `a single word shows the headword spelt as selected first`() {
        val answer = dictionary().find("Kick", target = null)
        assertEquals(listOf("Kick", "kick"), answer.phrase.map { it.word })
        assertTrue(answer.words.isEmpty())
        assertTrue(answer.phrase.all { it.translations.isEmpty() })
        assertTrue(dictionary().find("zyzzyva").isEmpty)
    }

    @Test fun `a file that is not a dictionary of this format is not opened`() {
        assertNull(LocalDictionary.open(folder.newFile("junk.sqlite").apply { writeText("not a database at all, just text") }))
        assertNull(LocalDictionary.open(DictionaryFixture.build(folder.newFile(), formatVersion = "2")))
        assertNull(LocalDictionary.open(folder.root.resolve("missing.sqlite")))
    }

    @Test fun `dictionaries are downloaded with the server's etag, checked, looked up in and wiped`() =
        runBlocking {
            fake.start()
            try {
                val bytes = DictionaryFixture.build(folder.newFile()).readBytes()
                var served = bytes
                fake.on("GET", "/api/v1/dictionaries/en/file") { request ->
                    if (request.headers["If-None-Match"] == "\"v1\"") {
                        MockResponse.Builder().code(304).build()
                    } else {
                        MockResponse
                            .Builder()
                            .addHeader("ETag", "\"v1\"")
                            .body(Buffer().write(served))
                            .build()
                    }
                }
                val api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
                val dir = folder.root.resolve("dictionaries")
                val store = LocalDictionaries(dir)

                served = "not a dictionary".toByteArray()
                assertFalse(store.download(api, "en"))
                assertTrue(store.installed.value.isEmpty())

                served = bytes
                assertTrue(store.download(api, "en"))
                assertEquals(listOf("en"), store.installed.value.map { it.language })
                // The book's `en-GB` finds the `en` dictionary.
                assertEquals(
                    "kick the bucket",
                    store
                        .lookup("en-GB", LookupQuery.parse("kicked the bucket")!!, "pt")!!
                        .phrase
                        .single()
                        .word,
                )
                assertNull(store.lookup("fr", LookupQuery.parse("chat")!!, "pt"))

                assertTrue(store.download(api, "en"))
                assertEquals("\"v1\"", fake.requests.last().headers["If-None-Match"])

                store.clear()
                assertFalse(dir.exists())
                assertTrue(store.installed.value.isEmpty())
            } finally {
                fake.stop()
            }
        }

    @Test fun `a damaged dictionary is thrown away with its etag, so that Download fetches it whole`() =
        runBlocking {
            fake.start()
            try {
                val bytes = DictionaryFixture.build(folder.newFile()).readBytes()
                fake.on("GET", "/api/v1/dictionaries/en/file") { request ->
                    if (request.headers["If-None-Match"] == "\"v1\"") {
                        MockResponse.Builder().code(304).build()
                    } else {
                        MockResponse
                            .Builder()
                            .addHeader("ETag", "\"v1\"")
                            .body(Buffer().write(bytes))
                            .build()
                    }
                }
                val api = TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)
                val dir = folder.root.resolve("damaged")
                val file = dir.resolve("en.sqlite")

                assertTrue(LocalDictionaries(dir).download(api, "en"))
                file.writeText("damaged, and long enough to be looked at as a database file")
                val store = LocalDictionaries(dir)
                assertNull(store.lookup("en", LookupQuery.parse("bucket")!!, "pt"))
                assertFalse(file.exists())
                assertFalse(dir.resolve("en.etag").exists())
                assertTrue(store.installed.value.isEmpty())

                // And when nothing was looked up meanwhile: Download itself must not send the old etag.
                assertTrue(store.download(api, "en"))
                file.writeText("damaged, and long enough to be looked at as a database file")
                val again = LocalDictionaries(dir)
                assertTrue(again.download(api, "en"))
                assertNull(fake.requests.last().headers["If-None-Match"])
                assertNotNull(again.lookup("en", LookupQuery.parse("bucket")!!, "pt"))
                again.clear()
            } finally {
                fake.stop()
            }
        }

    @Test fun `book languages are reduced to the codes dictionaries use`() {
        assertEquals("en", primaryLanguage("en-GB"))
        assertEquals("en", primaryLanguage("eng"))
        assertEquals("pt", primaryLanguage("PT_br"))
        assertNull(primaryLanguage("und"))
        assertNull(primaryLanguage("../x"))
        assertNull(primaryLanguage(null))
    }
}
