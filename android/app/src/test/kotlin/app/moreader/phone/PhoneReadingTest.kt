package app.moreader.phone

import android.os.Looper
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import app.moreader.audio.AudiobookLoader
import app.moreader.audio.ListeningChunk
import app.moreader.audio.ListeningOutbox
import app.moreader.audio.PlaybackManager
import app.moreader.audio.PlaybackSession
import app.moreader.audio.PlayerPrefsStore
import app.moreader.audio.PlayerStatus
import app.moreader.data.export.PhoneNotes
import app.moreader.data.model.ItemKind
import app.moreader.data.phone.DownloadsAndPhoneBooks
import app.moreader.data.phone.ImportSource
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneIds
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.NoReadableFileException
import app.moreader.data.repo.SaveOutcome
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import app.moreader.support.PhoneFixtures
import app.moreader.support.expectThrows
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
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
import org.robolectric.Shadows.shadowOf

/** The readers and the player open books from the phone as downloads, and nothing about them is sent (ADR 0024). */
@RunWith(RobolectricTestRunner::class)
class PhoneReadingTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private lateinit var books: PhoneBooks
    private lateinit var local: DownloadsAndPhoneBooks

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        books = PhoneBooks(a.filesDir, a.db, Media3AudioTags(a.context))
        local = DownloadsAndPhoneBooks(a.downloads, books)
    }

    /** The settings stores live in a scope of their own, which needs no main thread to finish. */
    private val storeScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    @After fun tearDown() {
        // A settings write still on its way must end before the folder goes, or it fails in some later test.
        runBlocking { storeScope.coroutineContext.job.cancelAndJoin() }
        a.close()
        fake.stop()
    }

    private fun add(vararg sources: ImportSource): Long =
        runBlocking {
            PhoneIds.itemId(
                books
                    .import(sources.toList(), 0, 0, false)
                    .added
                    .single()
                    .id,
            )
        }

    private fun nothingSent() =
        runBlocking {
            assertEquals(emptyList<String>(), fake.requests.map { it.url.encodedPath })
            assertEquals(
                0,
                a.db
                    .outbox()
                    .all(a.serverId, a.userId)
                    .size,
            )
        }

    private fun repository() =
        BookRepository(a.api, folder.newFolder("books"), {}, downloads = local, progress = a.progress)

    @Test fun `an ebook opens from the phone and keeps its position here`() =
        runBlocking {
            val id = add(PhoneFixtures.source("book.epub"))
            val repository = repository()

            val book = repository.prepare(id, ItemKind.Epub)
            assertTrue(book.file.isFile)
            assertEquals("book.epub", book.sourceName)
            val position = BookPosition(href = "OPS/text/c1.xhtml", type = "application/xhtml+xml", totalProgression = 0.4)
            assertEquals(SaveOutcome.Saved, repository.save(id, position))
            assertEquals(40.0, repository.percent(id)!!, 0.001)
            assertEquals("OPS/text/c1.xhtml", repository.position(id, book.format)!!.href)
            nothingSent()

            books.delete(id)
            expectThrows<NoReadableFileException> { repository.prepare(id, ItemKind.Epub) }
            nothingSent()
        }

    @Test fun `an audiobook loads with its tracks from the phone`() =
        runBlocking {
            val id = add(PhoneFixtures.source("track1.mp3"), PhoneFixtures.source("track2.mp3"))

            val audio = AudiobookLoader(a.api, local, a.progress).load(id)

            assertEquals("The Phone Sessions", audio.title)
            assertEquals("Nina Example", audio.authors)
            assertEquals(2, audio.tracks.size)
            assertTrue(audio.tracks.all { it.url.startsWith("file:") })
            nothingSent()
        }

    @Test fun `listening to an audiobook from the phone records no listening time to send`() {
        val id = add(PhoneFixtures.source("track1.mp3"), PhoneFixtures.source("track2.mp3"))
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val manager =
            PlaybackManager(
                context = a.context,
                appScope = scope,
                sessionProvider = {
                    PlaybackSession(a.api, a.serverId, a.userId, generation = 1, progress = a.progress, downloads = local)
                },
                httpClient = a.http.client,
                prefsStore =
                    PlayerPrefsStore(
                        PreferenceDataStoreFactory.create(scope = storeScope) { folder.newFile("p.preferences_pb").also { it.delete() } },
                    ),
                listeningOutbox = ListeningOutbox(a.outbox),
                onUnauthorized = {},
            )
        try {
            manager.open(id, play = false)
            val end = System.currentTimeMillis() + 10_000
            while (manager.state.value.status != PlayerStatus.Ready) {
                if (System.currentTimeMillis() > end) throw AssertionError("not loaded: ${manager.state.value}")
                shadowOf(Looper.getMainLooper()).idle()
                Thread.sleep(20)
            }

            assertNull(manager.queueListening(ListeningChunk(60, 1_800_000_000, "c-1")))
        } finally {
            manager.close()
            shadowOf(Looper.getMainLooper()).idle()
            scope.cancel()
        }
        nothingSent()
    }

    @Test fun `highlights and bookmarks stay here, and the export is written on the phone`() =
        runBlocking {
            val id = add(PhoneFixtures.source("book.epub"))
            val locator =
                buildJsonObject {
                    put("href", "OPS/text/c1.xhtml")
                    put("text", buildJsonObject { put("highlight", "Hello.") })
                }
            a.annotations.highlight(id, locator, "yellow", "a greeting")
            val marks = a.annotations.list(id)
            a.annotations.edit(marks.single().id, "green", "still a greeting")
            a.annotations.bookmark(id, buildJsonObject { put("title", "One") })

            val exporter =
                app.moreader.data.export.AnnotationExporter(
                    a.api,
                    folder.newFolder("cache"),
                    phoneNotes = { PhoneNotes("The Phone & the Book", "Ada Example", a.annotations.list(it)) },
                    flush = {},
                )
            val text = exporter.export(id).readText()

            assertTrue(text, "> Hello." in text && "still a greeting" in text && "- One" in text)
            a.annotations.list(id).forEach { a.annotations.remove(it.id) }
            assertTrue(a.annotations.list(id).isEmpty())
            nothingSent()
        }
}
