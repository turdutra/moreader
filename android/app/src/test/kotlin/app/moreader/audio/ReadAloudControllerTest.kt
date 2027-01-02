package app.moreader.audio

import androidx.media3.common.Player
import app.moreader.feature.reader.speech.SpeechEngine
import app.moreader.feature.reader.speech.SpeechState
import app.moreader.support.FakePlayback
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.lang.reflect.Proxy

private class FakeEngine : SpeechEngine {
    override val state = MutableStateFlow(SpeechState())
    val calls = mutableListOf<String>()
    override val player: Player =
        Proxy.newProxyInstance(Player::class.java.classLoader, arrayOf(Player::class.java)) { self, method, args ->
            when (method.name) {
                "hashCode" -> System.identityHashCode(self)
                "equals" -> self === args?.get(0)
                else -> null
            }
        } as Player

    override fun play() {
        calls += "play"
        state.update { it.copy(playing = true) }
    }

    override fun pause() {
        calls += "pause"
        state.update { it.copy(playing = false) }
    }

    override fun next() {
        calls += "next"
    }

    override fun previous() {
        calls += "previous"
    }

    override fun setSpeed(speed: Float) {
        calls += "speed $speed"
    }

    override fun setVoice(id: String?) {
        calls += "voice $id"
    }

    override fun close() {
        calls += "close"
    }
}

/** Reading aloud and the audiobook player share the media session and never talk at once (ADR 0020). */
@OptIn(ExperimentalCoroutinesApi::class)
class ReadAloudControllerTest {
    private val audiobook = FakePlayback(PlayerUiState(itemId = 9, status = PlayerStatus.Ready, playing = true))
    private var starts = 0
    private var stops = 0
    private var loaded = false
    private val router = SessionRouter(startService = { starts++ }, stopService = { stops++ }, audiobookLoaded = { loaded })
    private var saved = mutableListOf<Float>()

    private fun TestScope.controller() =
        ReadAloudController(
            scope = CoroutineScope(backgroundScope.coroutineContext + UnconfinedTestDispatcher(testScheduler)),
            audiobook = { audiobook },
            router = router,
            savedSpeed = { 1.5f },
            saveSpeed = { saved += it },
        )

    private fun setAudiobookPlaying(playing: Boolean) = audiobook.mutable.update { it.copy(playing = playing) }

    @Test fun `starting pauses the audiobook and takes the session`() =
        runTest {
            val engine = FakeEngine()
            val c = controller()
            c.start("book") { engine }
            assertEquals(listOf("pause"), audiobook.calls)
            assertSame(engine.player, router.speech.value)
            assertTrue(starts >= 1)
            assertEquals(listOf("speed 1.5", "play"), engine.calls)
            assertEquals("book", c.state.value.bookKey)
            assertTrue(c.state.value.speech.playing)
            // The pause arrives: nothing changes for the voice.
            setAudiobookPlaying(false)
            assertTrue(c.state.value.speech.playing)
        }

    @Test fun `the audiobook starting pauses the voice and takes the session back, resuming gives it back`() =
        runTest {
            val engine = FakeEngine()
            val c = controller()
            c.start("book") { engine }
            setAudiobookPlaying(false)
            loaded = true
            setAudiobookPlaying(true)
            assertEquals("pause", engine.calls.last())
            assertNull(router.speech.value)
            assertEquals("the service stays for the audiobook", 0, stops)
            assertEquals("the book is still open for reading aloud", "book", c.state.value.bookKey)

            audiobook.calls.clear()
            c.toggle()
            assertEquals(listOf("pause"), audiobook.calls)
            assertSame(engine.player, router.speech.value)
        }

    @Test fun `the voice chosen is kept for the book's language`() =
        runTest {
            val kept = mutableListOf<Pair<String?, String?>>()
            val engine = FakeEngine()
            val c =
                ReadAloudController(
                    scope = CoroutineScope(backgroundScope.coroutineContext + UnconfinedTestDispatcher(testScheduler)),
                    audiobook = { audiobook },
                    router = router,
                    voiceFor = { language -> "voice of $language" },
                    saveVoice = { language, id -> kept += language to id },
                )
            assertEquals("voice of pt", c.savedVoice("pt"))
            c.start("book") { engine }
            c.setVoice("server:pf_dora", "pt")
            assertEquals("voice server:pf_dora", engine.calls.last())
            assertEquals(listOf<Pair<String?, String?>>("pt" to "server:pf_dora"), kept)
        }

    @Test fun `leaving the book stops it, leaving another does not`() =
        runTest {
            val engine = FakeEngine()
            val c = controller()
            c.start("book") { engine }
            c.stopIf("another")
            assertEquals("book", c.state.value.bookKey)
            c.stopIf("book")
            assertNull(c.state.value.bookKey)
            assertNull(router.speech.value)
            assertEquals("close", engine.calls.last())
            assertEquals(1, stops)
        }

    @Test fun `the end of the book stops it and a new book replaces the old`() =
        runTest {
            val first = FakeEngine()
            val second = FakeEngine()
            val c = controller()
            c.start("one") { first }
            c.start("two") { second }
            assertEquals("close", first.calls.last())
            assertSame(second.player, router.speech.value)
            second.state.update { it.copy(ended = true, playing = false) }
            assertNull(c.state.value.bookKey)
            assertEquals("close", second.calls.last())
        }

    @Test fun `a book that cannot be read aloud says so`() =
        runTest {
            val c = controller()
            c.start("book") { null }
            assertTrue(c.state.value.unavailable)
            assertNull(router.speech.value)
            c.start("book") { error("no engine") }
            assertTrue(c.state.value.unavailable)
            c.stop()
            assertNull(c.state.value.bookKey)
        }

    @Test fun `the speed is remembered and the controls reach the voice`() =
        runTest {
            val engine = FakeEngine()
            val c = controller()
            c.start("book") { engine }
            c.next()
            c.previous()
            c.setVoice("v")
            c.setSpeed(2f)
            assertEquals(listOf("next", "previous", "voice v", "speed 2.0"), engine.calls.takeLast(4))
            assertEquals(listOf(2f), saved)
        }
}
