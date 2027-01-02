package app.moreader.audio

import android.content.Context
import android.content.Intent
import android.database.sqlite.SQLiteFullException
import android.os.Looper
import android.view.KeyEvent
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.media3.common.MediaItem
import androidx.test.core.app.ApplicationProvider
import app.moreader.MoreaderApplication
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.PlayMarkEntity
import app.moreader.data.db.PlayerBookEntity
import app.moreader.data.db.PlayerDao
import app.moreader.data.db.ProgressEntity
import app.moreader.data.outbox.Outbox
import app.moreader.data.sync.PositionRule
import app.moreader.data.sync.ProgressStore
import app.moreader.data.sync.SyncWriter
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import java.time.Duration
import java.util.concurrent.CopyOnWriteArrayList

/**
 * The wiring of [PlaybackManager] and [PlaybackService] under Robolectric: a real ExoPlayer object
 * and MediaSession, but no audio output and no real playback. It proves the manifest, the session and
 * the loading of a book fit together; what the speakers do is for a device.
 */
@RunWith(RobolectricTestRunner::class)
class PlaybackManagerTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var manager: PlaybackManager
    private lateinit var db: MoreaderDatabase
    private lateinit var http: TestHttp
    private var unauthorizedGenerations = mutableListOf<Long>()

    private var clockAheadMs = 0L
    private val shake = FakeShake()
    private lateinit var prefsStore: PlayerPrefsStore

    private class FakeShake : ShakeSensor {
        var onShake: (() -> Unit)? = null

        override fun start(onShake: () -> Unit) {
            this.onShake = onShake
        }

        override fun stop() {
            onShake = null
        }
    }

    /** Positions through Room, for the tests of the question; the others send straight to the server. */
    private var store: ProgressStore? = null

    @Before fun setUp() {
        val progress =
            """{"item_id":9,"locator":{"file_id":2,"position_s":150.0,"offset_s":50.0},"percent":42.0,"updated_at":10,"changed_at":11,"position_s":150.0}"""
        fake.json(
            "GET",
            "/api/v1/items/9",
            """{"id":9,"work_id":3,"work_title":"Dune","authors":[{"id":1,"name":"Frank Herbert","role":"author"}],""" +
                """"library_id":1,"kind":"audio","files_count":2,"missing":false,"cover_url":"/api/v1/works/3/cover"}""",
        )
        fake.json(
            "GET",
            "/api/v1/items/9/files",
            """[{"id":1,"path":"01.mp3","size":100,"missing":false,"content_type":"audio/mpeg","content_url":"/x","duration_s":100.0},""" +
                """{"id":2,"path":"02.mp3","size":100,"missing":false,"content_type":"audio/mpeg","content_url":"/x","duration_s":250.0}]""",
        )
        fake.json(
            "GET",
            "/api/v1/items/9/chapters",
            """[{"position":0,"title":"One","start_s":0.0},{"position":1,"title":"Two","start_s":120.0}]""",
        )
        fake.json("GET", "/api/v1/items/9/progress", progress)
        fake.on("GET", "/api/v1/files/1/content") {
            app.moreader.support.FakeServer
                .jsonResponse("{}", 404)
        }
        fake.on("GET", "/api/v1/files/2/content") {
            app.moreader.support.FakeServer
                .jsonResponse("{}", 404)
        }
        fake.json("PUT", "/api/v1/items/9/progress", """{"item_id":9,"locator":{},"percent":1.0,"updated_at":1,"changed_at":1}""")
        fake.start()
        http = TestHttp(listOf(fake.baseUrl))
        val context = ApplicationProvider.getApplicationContext<Context>()
        db = MoreaderDatabase.inMemory(context)
        prefsStore =
            PlayerPrefsStore(
                PreferenceDataStoreFactory.create(scope = storeScope) { folder.newFile("p.preferences_pb").also { it.delete() } },
            )
        manager = managerWith(db.player())
    }

    private fun managerWith(dao: PlayerDao) =
        PlaybackManager(
            context = ApplicationProvider.getApplicationContext(),
            appScope = scope,
            sessionProvider = {
                PlaybackSession(http.api(fake.baseUrl), serverId = 1, userId = 7, generation = 42, progress = store)
            },
            httpClient = http.client,
            prefsStore = prefsStore,
            listeningOutbox = ListeningOutbox(Outbox(db.outbox())),
            onUnauthorized = { unauthorizedGenerations += it },
            clock = { System.currentTimeMillis() + clockAheadMs },
            playerDao = dao,
            shake = shake,
        )

    /** The settings stores live in a scope of their own, which needs no main thread to finish. */
    private val storeScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    @After fun tearDown() {
        manager.close()
        // A write still on its way must end before the folder and the database go, or it fails in some later test.
        runBlocking {
            storeScope.coroutineContext.job.cancelAndJoin()
            manager.awaitKept()
        }
        db.close()
        fake.stop()
    }

    private fun await(condition: () -> Boolean) {
        val end = System.currentTimeMillis() + 10_000
        while (!condition()) {
            if (System.currentTimeMillis() > end) throw AssertionError("condition not met; state=${manager.state.value}")
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(20)
        }
    }

    @Test fun `opening a book loads it as one timeline, resumes where the server says and lists the chapters`() {
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        val s = manager.state.value
        assertEquals(9L, s.itemId)
        assertEquals("Dune", s.title)
        assertEquals("Frank Herbert", s.authors)
        assertEquals(350.0, s.totalS, 0.0)
        assertEquals(150.0, s.positionS, 0.5)
        assertEquals(listOf("One", "Two"), s.chapters.map { it.title })
        assertEquals(1, s.chapterIndex)
        assertFalse(s.playing)
        assertEquals("Two", s.chapterTitle)
    }

    @Test fun `the controls change the state`() {
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        manager.setSpeed(1.5f)
        assertEquals(1.5f, manager.state.value.speed, 0f)
        manager.setSpeed(3f) // not one of the offered speeds
        assertEquals(1.5f, manager.state.value.speed, 0f)

        manager.seekTo(10.0)
        assertEquals(10.0, manager.state.value.positionS, 0.5)
        assertEquals(0, manager.state.value.chapterIndex)
        manager.nextChapter()
        assertEquals(120.0, manager.state.value.positionS, 0.5)
        manager.skipForward()
        assertEquals(150.0, manager.state.value.positionS, 0.5) // +30 s
        manager.skipBack()
        assertEquals(135.0, manager.state.value.positionS, 0.5) // -15 s
        manager.previousChapter()
        assertEquals(120.0, manager.state.value.positionS, 0.5) // the start of this chapter
        manager.seekTo(9999.0)
        assertEquals(350.0, manager.state.value.positionS, 0.5)

        manager.startSleep(SleepSpec.Minutes(15))
        assertTrue(manager.state.value.sleep is SleepTimer.At)
        manager.cancelSleep()
        assertEquals(null, manager.state.value.sleep)
        manager.startSleep(SleepSpec.EndOfChapter)
        assertTrue(manager.state.value.sleep is SleepTimer.AtPosition)
    }

    @Test fun `a book that cannot be loaded is an error the player can show and retry`() {
        fake.json("GET", "/api/v1/items/77", """{"error":"not_found","message":"no"}""", 404)
        manager.open(77, play = false)
        await { manager.state.value.status == PlayerStatus.Error }
        assertNotNull(manager.state.value.error)
        assertEquals(77L, manager.state.value.itemId)
    }

    @Test fun `playing from a place of the text goes there, whether the book was loaded or not`() {
        manager.playFrom(9, 10.0)
        assertEquals(PlayerStatus.Loading, manager.state.value.status)
        await { manager.state.value.status == PlayerStatus.Ready }
        assertEquals(10.0, manager.state.value.positionS, 0.5)
        manager.playFrom(9, 130.0)
        assertEquals(130.0, manager.state.value.positionS, 0.5)
    }

    @Test fun `closing stops and hides the player`() {
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        manager.close()
        assertEquals(PlayerStatus.Idle, manager.state.value.status)
        assertEquals(null, manager.state.value.itemId)
    }

    @Test fun `listening time queued when the player closes stays in the outbox for the next try`() {
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        // the phone is offline: nothing is sent, but the chunk is stored with its book and client id
        val queued = manager.queueListening(ListeningChunk(60, 1_700_000_000, "offline-chunk"))
        manager.close() // used to throw the queue away with the book's uploader
        await { queued?.isCompleted == true }
        val row = runBlocking { db.outbox().due(1, 7, Long.MAX_VALUE, 0, 10) }.single()
        assertEquals(ListeningOutbox.KIND, row.kind)
        assertTrue(row.payloadJson, """"item_id":9""" in row.payloadJson && """"client_id":"offline-chunk"""" in row.payloadJson)
    }

    @Test fun `closeAndFlush waits until Where I was is stored, or it would come back after the sign-out`() {
        val gate = CompletableDeferred<Unit>()
        val dao = SlowPlayerDao(gate)
        val slow = managerWith(dao)
        slow.open(9, play = false)
        await { slow.state.value.status == PlayerStatus.Ready }
        slow.seekTo(200.0)
        slow.setLouder(true)
        scope.launch {
            delay(300)
            gate.complete(Unit)
        }
        runBlocking { slow.closeAndFlush() }
        assertEquals(listOf("jump"), dao.marked.map { it.kind })
        assertTrue(dao.books.last().louder)
    }

    /** Stores nothing before [gate] opens, except a new book's first settings. */
    private class SlowPlayerDao(
        private val gate: CompletableDeferred<Unit>,
    ) : PlayerDao() {
        val marked: MutableList<PlayMarkEntity> = CopyOnWriteArrayList()
        val books: MutableList<PlayerBookEntity> = CopyOnWriteArrayList()

        override suspend fun book(
            serverId: Long,
            itemId: Long,
        ): PlayerBookEntity? = null

        override suspend fun putBook(book: PlayerBookEntity) {
            if (books.isNotEmpty()) gate.await()
            books += book
        }

        override suspend fun marks(
            serverId: Long,
            itemId: Long,
        ): List<PlayMarkEntity> = emptyList()

        override suspend fun addMark(
            mark: PlayMarkEntity,
            keep: Int,
            sameWithinS: Double,
        ) {
            gate.await()
            marked += mark
        }

        override suspend fun started(serverId: Long): List<ProgressEntity> = emptyList()

        override suspend fun insertMark(mark: PlayMarkEntity) = Unit

        override suspend fun deleteMark(id: Long) = Unit

        override suspend fun deleteBooks(serverId: Long) = Unit

        override suspend fun deleteMarks(serverId: Long) = Unit
    }

    @Test fun `closeAndFlush waits until the last position has been sent`() {
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        manager.seekTo(200.0) // paused: a save is queued
        runBlocking { manager.closeAndFlush() }
        assertTrue(
            "the position went out before closeAndFlush returned",
            fake.requests.any {
                it.method == "PUT" &&
                    it.url.encodedPath == "/api/v1/items/9/progress"
            },
        )
        assertEquals(PlayerStatus.Idle, manager.state.value.status)
    }

    @Test fun `a 401 while loading a book reports the generation of the session that opened it`() {
        fake.json("GET", "/api/v1/items/9/files", """{"error":"unauthorized","message":"no"}""", 401)
        manager.open(9, play = false)
        await { unauthorizedGenerations.isNotEmpty() }
        assertEquals(listOf(42L), unauthorizedGenerations)
    }

    private fun useStore(): ProgressStore {
        val api = http.api(fake.baseUrl)
        val writer = SyncWriter(Outbox(db.outbox()), 1, 7)
        return ProgressStore(api, db.personal(), writer, PositionRule(api, db.journal(), 1)).also { store = it }
    }

    private fun elsewhere(
        atS: Double,
        updatedAt: Long,
    ) = fake.json(
        "GET",
        "/api/v1/items/9/progress",
        """{"item_id":9,"locator":{"file_id":2,"position_s":$atS},"percent":80.0,"updated_at":$updatedAt,""" +
            """"changed_at":$updatedAt,"position_s":$atS,"device_id":3}""",
    )

    @Test fun `while the question about another device is up, listening is kept here and nothing is sent`() {
        val store = useStore()
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        elsewhere(300.0, updatedAt = 20)
        manager.seekTo(160.0)
        await { manager.state.value.serverPositionS == 300.0 }
        // The headset and the lock screen go on playing and moving about.
        val system = BookPlayer(manager.player(), manager)
        system.play()
        system.seekTo(180_000)
        system.pause()
        manager.seekTo(190.0)
        await { runBlocking { store.local(9)?.positionS } == 190.0 }
        assertEquals(0, settledPuts())
        // "Stay" is the answer: now it goes.
        manager.dismissServerPosition()
        await { savedLast(190.0) }
    }

    @Test fun `a flush while the question is up sends nothing`() {
        useStore()
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        elsewhere(300.0, updatedAt = 20)
        manager.seekTo(160.0)
        await { manager.state.value.serverPositionS == 300.0 }
        manager.seekTo(165.0)
        runBlocking { manager.closeAndFlush() }
        assertEquals(0, settledPuts())
        assertTrue(runBlocking { db.outbox().all(1, 7) }.any { it.dedupeKey == "progress:9" })
    }

    @Test fun `another device's place in the book that was closed is not offered in the next one`() {
        val store = useStore()
        // A second book, never opened before.
        fake.json(
            "GET",
            "/api/v1/items/10",
            """{"id":10,"work_id":4,"work_title":"Emma","authors":[],"library_id":1,"kind":"audio","files_count":1,"missing":false}""",
        )
        fake.json(
            "GET",
            "/api/v1/items/10/files",
            """[{"id":3,"path":"01.mp3","size":100,"missing":false,"content_type":"audio/mpeg","content_url":"/x","duration_s":900.0}]""",
        )
        fake.json("GET", "/api/v1/items/10/chapters", "[]")
        fake.json("GET", "/api/v1/items/10/progress", "null")
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        // The other device moves the first book, and the answer that says so is slow.
        val asked = java.util.concurrent.CountDownLatch(1)
        val answer = java.util.concurrent.CountDownLatch(1)
        fake.on("GET", "/api/v1/items/9/progress") {
            asked.countDown()
            answer.await(10, java.util.concurrent.TimeUnit.SECONDS)
            app.moreader.support.FakeServer.jsonResponse(
                """{"item_id":9,"locator":{"file_id":2,"position_s":300.0},"percent":80.0,"updated_at":20,"changed_at":20,""" +
                    """"position_s":300.0,"device_id":3}""",
            )
        }
        manager.seekTo(160.0)
        await { asked.count == 0L }

        manager.open(10, play = false)
        await { manager.state.value.itemId == 10L && manager.state.value.status == PlayerStatus.Ready }
        answer.countDown()
        await { runBlocking { store.unsent(9) } && fake.requests.count { it.url.encodedPath == "/api/v1/items/9/progress" } >= 2 }
        repeat(20) {
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(20)
        }

        assertEquals("nothing is offered in the second book", null, manager.state.value.serverPositionS)
        assertTrue("the first book's place waits for its next opening", runBlocking { store.unsent(9) })
    }

    @Test fun `a visit takes another device's later place as the one to go back to`() {
        useStore()
        elsewhere(300.0, updatedAt = 20)
        db.let { runBlocking { it.personal().upsertProgress(ProgressEntity(1, 9, "{}", 42.0, 150.0, 10, 11, null)) } }
        manager.open(9, play = false, startAtS = 20.0, spanS = 30.0)
        await { manager.state.value.status == PlayerStatus.Ready }
        await { manager.state.value.visitReturnS == 300.0 }
        manager.returnToPlace()
        assertEquals(300.0, manager.state.value.positionS, 0.5)
    }

    @Test fun `opening and closing without listening saves no position`() {
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        runBlocking { manager.closeAndFlush() }
        assertEquals(0, fake.requests.count { it.method == "PUT" && it.url.encodedPath.endsWith("/progress") })
    }

    /** Saves made while setting a test up, not counted. */
    private var earlierPuts = 0

    private fun allPuts() = fake.requests.count { it.method == "PUT" }

    private fun positionPuts() = allPuts() - earlierPuts

    private fun savedLast(at: Double) =
        fake.requests
            .lastOrNull { it.method == "PUT" }
            ?.body
            ?.utf8()
            ?.contains(""""position_s":$at""") == true

    /**
     * Waits until no save has arrived for a while (several may be on their way at once, so no wait looks for an exact
     * number), and returns how many there were.
     */
    private fun settledPuts(): Int {
        var seen = -1
        while (seen != allPuts()) {
            seen = allPuts()
            repeat(SETTLE_STEPS) {
                shadowOf(Looper.getMainLooper()).idle()
                Thread.sleep(20)
            }
        }
        return seen
    }

    @Test fun `a moment is a visit - nothing about the position is saved, whatever the player does`() {
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        // Listened on to 170 s: the real place is stored before the jump.
        manager.seekTo(170.0)
        await { savedLast(170.0) }
        manager.open(9, play = false, startAtS = 20.0, spanS = 30.0)
        assertEquals(20.0, manager.state.value.positionS, 0.5)
        assertEquals(170.0, manager.state.value.visitReturnS!!, 0.5)
        val before = settledPuts()
        // Scrubbing, chapters, pausing and closing: nothing goes out.
        manager.seekTo(40.0)
        manager.nextChapter()
        manager.pause()
        runBlocking { manager.closeAndFlush() }
        assertEquals(before, settledPuts())
        assertTrue(savedLast(170.0))
    }

    @Test fun `a moment opened from nothing does not save, and continue from here does`() {
        manager.open(9, play = false, startAtS = 20.0, spanS = 30.0)
        await { manager.state.value.status == PlayerStatus.Ready }
        assertEquals(150.0, manager.state.value.visitReturnS!!, 0.5)
        manager.seekTo(60.0)
        assertEquals(0, positionPuts())
        manager.continueFromHere()
        assertEquals(null, manager.state.value.visitReturnS)
        await { savedLast(60.0) }
    }

    @Test fun `back to where I was ends the visit at the real place`() {
        manager.open(9, play = false, startAtS = 20.0, spanS = 30.0)
        await { manager.state.value.status == PlayerStatus.Ready }
        manager.returnToPlace()
        assertEquals(150.0, manager.state.value.positionS, 0.5)
        assertEquals(null, manager.state.value.visitReturnS)
    }

    /** A moment from 20 s to 50 s of the loaded book, the listener's own place being 150 s. */
    private fun visitMoment(play: Boolean = false) {
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        // Opening saves nothing by itself (the place may be older than another device's), so the listener moves
        // about first: then the place is theirs, and it is stored before the jump.
        manager.seekTo(170.0)
        await { savedLast(170.0) }
        manager.seekTo(150.0)
        await { savedLast(150.0) }
        manager.open(9, play = play, startAtS = 20.0, spanS = 30.0)
        earlierPuts = settledPuts()
    }

    private fun assertContinued(at: Double) {
        assertEquals(null, manager.state.value.visitReturnS)
        await { positionPuts() > 0 && savedLast(at) }
    }

    @Test fun `play within the moment keeps visiting, play after it ended is continue from here`() {
        visitMoment()
        manager.play()
        manager.pause()
        assertNotNull(manager.state.value.visitReturnS)
        assertEquals(0, positionPuts())
        // The ticker finds the end of the span: the player stops there, still visiting.
        assertFalse(manager.stopAtMomentEnd(49.0))
        manager.seekTo(20.0)
        visitMomentEnd()
        manager.toggle() // the mini player
        assertContinued(20.0)
    }

    /** A new visit of the same moment, heard to its end. */
    private fun visitMomentEnd() {
        manager.open(9, play = false, startAtS = 20.0, spanS = 30.0)
        assertTrue(manager.stopAtMomentEnd(50.0))
        assertNotNull(manager.state.value.visitReturnS)
    }

    @Test fun `play from the headset or lock screen after the moment ends the visit too`() {
        visitMoment()
        assertTrue(manager.stopAtMomentEnd(50.0))
        // What the media session hands the system: its play goes straight to the player.
        BookPlayer(manager.player(), manager).play()
        assertContinued(20.0)
    }

    @Test fun `play after moving by hand ends the visit, from the app or the system seek bar`() {
        visitMoment()
        val system = BookPlayer(manager.player(), manager)
        system.seekTo(60_000)
        assertEquals(60.0, manager.state.value.positionS, 0.5)
        assertNotNull(manager.state.value.visitReturnS)
        assertEquals(0, positionPuts())
        system.play()
        assertContinued(60.0)
    }

    @Test fun `moving by hand while playing keeps visiting until play is pressed again`() {
        visitMoment(play = true)
        manager.seekTo(75.0)
        assertNotNull(manager.state.value.visitReturnS)
        assertEquals(0, positionPuts())
        // A headset's "play" while it already plays is a press too.
        BookPlayer(manager.player(), manager).play()
        assertContinued(75.0)
    }

    @Test fun `continue from here keeps the place and goes on playing`() {
        visitMoment()
        assertTrue(manager.stopAtMomentEnd(50.0))
        manager.continueFromHere()
        assertTrue(manager.player().playWhenReady)
        assertContinued(20.0)
    }

    @Test fun `a plain open returns to the saved place and ends the visit`() {
        visitMoment()
        manager.open(9, play = false) // "Listen" on the book page
        assertEquals(150.0, manager.state.value.positionS, 0.5)
        assertEquals(null, manager.state.value.visitReturnS)
    }

    @Test fun `a plain open while a moment is still loading loads the saved place`() {
        manager.open(9, play = false, startAtS = 20.0, spanS = 30.0)
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        assertEquals(150.0, manager.state.value.positionS, 0.5)
        assertEquals(null, manager.state.value.visitReturnS)
    }

    private fun ready(itemId: Long = 9) {
        await { manager.state.value.itemId == itemId && manager.state.value.status == PlayerStatus.Ready }
    }

    private fun secondBook() {
        fake.json(
            "GET",
            "/api/v1/items/10",
            """{"id":10,"work_id":4,"work_title":"Emma","authors":[],"library_id":1,"kind":"audio","files_count":1,"missing":false}""",
        )
        fake.json(
            "GET",
            "/api/v1/items/10/files",
            """[{"id":3,"path":"01.mp3","size":100,"missing":false,"content_type":"audio/mpeg","content_url":"/x","duration_s":900.0}]""",
        )
        fake.json("GET", "/api/v1/items/10/chapters", "[]")
        fake.json("GET", "/api/v1/items/10/progress", "null")
    }

    private fun marks() = runBlocking { db.player().marks(1, 9) }

    /** The book was paused [agoMs] ago at [atS]. */
    private fun pausedBefore(
        atS: Double,
        agoMs: Long,
    ) = runBlocking { db.player().addMark(PlayMarkEntity(0, 1, 9, "pause", atS, 0.0, System.currentTimeMillis() - agoMs), 100, 5.0) }

    @Test fun `speed and sound belong to the book, and a new book starts with the last speed`() {
        secondBook()
        // What the app kept before: one speed for every book.
        runBlocking { prefsStore.saveSpeed(1.75f) }
        manager.open(9, play = false)
        ready()
        assertEquals(1.75f, manager.state.value.speed, 0f)
        manager.setSpeed(1.5f)
        manager.setSkipSilence(true)
        await { runBlocking { prefsStore.load() }.speed == 1.5f }
        await { runBlocking { db.player().book(1, 9) }?.skipSilence == true }

        manager.open(10, play = false)
        ready(10)
        assertEquals(1.5f, manager.state.value.speed, 0f)
        assertFalse(manager.state.value.skipSilence)
        manager.setSpeed(2f)
        await { runBlocking { db.player().book(1, 10) }?.speed == 2f }

        manager.open(9, play = false)
        ready()
        assertEquals(1.5f, manager.state.value.speed, 0f)
        assertTrue(manager.state.value.skipSilence)
        assertTrue(manager.player().skipSilenceEnabled)
    }

    @Test fun `play after a long pause goes back a little, and that is never saved as a move backwards`() {
        pausedBefore(150.0, agoMs = 10 * 60_000L)
        manager.open(9, play = false)
        ready()
        assertEquals(150.0, manager.state.value.positionS, 0.5)
        manager.play()
        assertEquals(130.0, manager.state.value.positionS, 0.5)
        manager.pause()
        runBlocking { manager.closeAndFlush() }
        assertEquals(0, settledPuts())
    }

    @Test fun `going back stops at the start of the chapter, and does not follow a jump or a changed place`() {
        pausedBefore(150.0, agoMs = 40 * 60_000L)
        manager.open(9, play = false)
        ready()
        manager.play()
        assertEquals("chapter Two starts at 120", 120.0, manager.state.value.positionS, 0.5)
        manager.close()

        pausedBefore(150.0, agoMs = 40 * 60_000L)
        manager.open(9, play = false)
        ready()
        manager.skipForward()
        manager.play()
        assertEquals(180.0, manager.state.value.positionS, 0.5)
        manager.close()

        runBlocking { db.player().wipeServer(1) }
        pausedBefore(60.0, agoMs = 40 * 60_000L) // another device has moved on since
        manager.open(9, play = false)
        ready()
        manager.play()
        assertEquals(150.0, manager.state.value.positionS, 0.5)
    }

    @Test fun `the switch turns going back off`() {
        pausedBefore(150.0, agoMs = 10 * 60_000L)
        runBlocking { prefsStore.saveRewind(false) }
        manager.open(9, play = false)
        ready()
        manager.play()
        assertEquals(150.0, manager.state.value.positionS, 0.5)
    }

    @Test fun `a jump can be undone and is kept in where I was`() {
        manager.open(9, play = false)
        ready()
        manager.skipForward() // 30 s with a button is not a jump
        assertEquals(null, manager.state.value.undoS)
        manager.seekTo(10.0) // along the bar
        assertEquals(180.0, manager.state.value.undoS!!, 0.5)
        await { marks().any { it.kind == "jump" && kotlin.math.abs(it.positionS - 180.0) < 0.5 } }
        assertEquals(
            180.0,
            manager.state.value.marks
                .first()
                .positionS,
            0.5,
        )
        manager.undoJump()
        assertEquals(180.0, manager.state.value.positionS, 0.5)
        assertEquals(null, manager.state.value.undoS)
    }

    @Test fun `when the sleep timer ends the place goes back by the fade, and a shake starts it again`() {
        manager.open(9, play = false)
        ready()
        manager.startSleep(SleepSpec.Minutes(15))
        assertEquals("the sensor waits for the fade", null, shake.onShake)
        manager.sleepFired()
        assertEquals(135.0, manager.state.value.positionS, 0.5)
        assertEquals(null, manager.state.value.sleep)
        await { savedLast(135.0) }
        await { marks().any { it.kind == "pause" && it.backS > 14 } }
        assertNotNull(shake.onShake)
        shake.onShake!!.invoke()
        await { manager.state.value.sleep is SleepTimer.At }
        assertTrue(manager.player().playWhenReady)
        assertEquals("and stops listening to the sensor", null, shake.onShake)
        assertEquals(135.0, manager.state.value.positionS, 0.5)
    }

    @Test fun `play just after the timer ended starts it again, a cancelled timer does not`() {
        manager.open(9, play = false)
        ready()
        manager.startSleep(SleepSpec.Minutes(30))
        manager.sleepFired()
        BookPlayer(manager.player(), manager).play()
        assertTrue(manager.state.value.sleep is SleepTimer.At)
        manager.sleepFired()
        manager.cancelSleep()
        manager.play()
        assertEquals(null, manager.state.value.sleep)
    }

    @Test fun `next and previous of the headset skip seconds, or change chapter when asked to`() {
        manager.open(9, play = false)
        ready()
        val headset = BookPlayer(manager.player(), manager)
        headset.seekToNext()
        assertEquals(180.0, manager.state.value.positionS, 0.5)
        headset.seekToPrevious()
        assertEquals(165.0, manager.state.value.positionS, 0.5)
        manager.setChapterButtons(true)
        headset.seekToPreviousMediaItem()
        assertEquals(120.0, manager.state.value.positionS, 0.5)
    }

    @Test fun `a book the car chooses is opened by the manager, at the chapter, at its speed, and plays`() {
        runBlocking { db.player().putBook(PlayerBookEntity(1, 9, 1.5f, false, false)) }
        val car = BookPlayer(manager.player(), manager)
        car.setMediaItems(listOf(MediaItem.Builder().setMediaId("play/i9/1").build()), 0, 5_000)
        car.prepare()
        car.play()
        ready()
        assertEquals(120.0, manager.state.value.positionS, 0.5)
        assertEquals(1.5f, manager.state.value.speed, 0f)
        assertEquals(1.5f, manager.player().playbackParameters.speed, 0f)
        assertTrue(manager.player().playWhenReady)
    }

    @Test fun `opened from outside, another device's later place is taken without a question`() {
        useStore()
        var asked = 0
        fake.on("GET", "/api/v1/items/9/progress") {
            val (at, time) = if (asked++ == 0) 150.0 to 10 else 300.0 to 20
            app.moreader.support.FakeServer.jsonResponse(
                """{"item_id":9,"locator":{"file_id":2,"position_s":$at},"percent":50.0,"updated_at":$time,""" +
                    """"changed_at":$time,"position_s":$at,"device_id":3}""",
            )
        }
        fake.json("GET", "/api/v1/devices", "[]")
        manager.openFromOutside(9)
        await { manager.state.value.positionS > 299 }
        assertEquals(null, manager.state.value.serverPositionS)
        assertEquals("the place before is kept to go back to", 150.0, manager.state.value.undoS!!, 0.5)
    }

    @Test fun `the playback service builds its session around the manager's player`() =
        // The service reads the manager from the application's container; this only checks that the
        // manifest entry, the session and the notification provider come up and go down cleanly.
        withService { service ->
            // Registered with the service: without it Media3 shows no notification (nothing else connects to the session).
            assertEquals(1, service.sessions.size)
        }

    @Test fun `a player that is closed long after it was paused does not date its place anew`() {
        val store = useStore()
        manager.open(9, play = false)
        await { manager.state.value.status == PlayerStatus.Ready }
        manager.seekTo(200.0)
        await { runBlocking { store.local(9)?.positionS } == 200.0 && savedLast(200.0) }
        settledPuts()
        val told = runBlocking { store.local(9)!!.updatedAt }
        // Days later, after reading on in the ebook or listening on with another device.
        clockAheadMs = Duration.ofDays(3).toMillis()
        val puts = allPuts()
        runBlocking { manager.closeAndFlush() }
        assertEquals(told, runBlocking { store.local(9)!!.updatedAt })
        assertEquals(puts, allPuts())
    }

    /** A phone without room: nothing can be stored. */
    private class FullPlayerDao : PlayerDao() {
        private fun full(): Nothing = throw SQLiteFullException("database or disk is full")

        override suspend fun book(
            serverId: Long,
            itemId: Long,
        ): PlayerBookEntity? = null

        override suspend fun putBook(book: PlayerBookEntity) = full()

        override suspend fun marks(
            serverId: Long,
            itemId: Long,
        ): List<PlayMarkEntity> = emptyList()

        override suspend fun started(serverId: Long): List<ProgressEntity> = emptyList()

        override suspend fun insertMark(mark: PlayMarkEntity) = full()

        override suspend fun deleteMark(id: Long) = full()

        override suspend fun deleteBooks(serverId: Long) = full()

        override suspend fun deleteMarks(serverId: Long) = full()
    }

    @Test fun `a new book plays on a phone without room for how it sounds`() {
        val full = managerWith(FullPlayerDao())
        full.open(9, play = false)
        await { full.state.value.status == PlayerStatus.Ready }
        assertEquals(150.0, full.state.value.positionS, 0.5)
        full.close()
    }

    private fun pressPlay() =
        Intent(Intent.ACTION_MEDIA_BUTTON).putExtra(Intent.EXTRA_KEY_EVENT, KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_MEDIA_PLAY))

    /**
     * The real service over the app's own player. It is closed here: the app does that by itself once it knows that nobody is
     * signed in, which may be in a later test, and there it would wait for a clock that stands still.
     */
    private fun withService(test: (PlaybackService) -> Unit) {
        val controller = Robolectric.buildService(PlaybackService::class.java)
        try {
            test(controller.create().get())
        } finally {
            controller.destroy()
            ApplicationProvider
                .getApplicationContext<MoreaderApplication>()
                .container.playback
                .close()
            shadowOf(Looper.getMainLooper()).idle()
        }
    }

    @Test fun `play on a headset shows a notification at once, and the service ends when there is no book to play`() =
        withService { service ->
            // Started as a foreground service: without a notification within seconds Android ends the app. Nobody is signed in
            // here, as when the book cannot be had: Media3 shows nothing then. Called directly: Robolectric's controller
            // would also run all that is queued, which takes the notification away again.
            service.onStartCommand(pressPlay(), 0, 1)
            val shown = shadowOf(service).lastForegroundNotification
            assertNotNull(shown)
            assertEquals("moreader-playback", shown.channelId)
            assertFalse(shadowOf(service).isStoppedBySelf)

            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMinutes(2))
            assertTrue(shadowOf(service).isForegroundStopped)
            assertTrue(shadowOf(service).isStoppedBySelf)
        }

    @Test fun `a service that is started for anything else waits for the player's own notification`() =
        withService { service ->
            service.onStartCommand(Intent(), 0, 1)
            assertNull(shadowOf(service).lastForegroundNotification)
        }

    private companion object {
        /** 500 ms without a save. */
        const val SETTLE_STEPS = 25
    }
}
