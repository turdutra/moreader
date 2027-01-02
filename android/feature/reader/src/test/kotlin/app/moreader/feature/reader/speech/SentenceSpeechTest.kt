package app.moreader.feature.reader.speech

import android.os.Looper
import androidx.media3.common.Player
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf

private class FakeVoice(
    val listener: Voicebox.Listener,
) : Voicebox {
    val spoken = mutableListOf<Pair<String, String>>()
    var stops = 0
    var rate = 0f
    var chosen: String? = null
    var released = false

    override fun speak(
        utterance: String,
        text: String,
    ) {
        spoken += utterance to text
    }

    override fun stop() {
        stops++
    }

    override fun setSpeed(speed: Float) {
        rate = speed
    }

    override fun setVoice(id: String?) {
        chosen = id
    }

    var coming = emptyList<String>()

    override fun prepare(upcoming: List<String>) {
        coming = upcoming
    }

    override fun release() {
        released = true
    }

    fun finish() = listener.onDone(spoken.last().first)
}

private class FakeSource : SentenceSource {
    val calls = mutableListOf<String>()
    var request = 0

    private fun ask(
        what: String,
        number: Int,
    ) {
        request = number
        calls += what
    }

    override fun start(request: Int) = ask("start", request)

    override fun next(request: Int) = ask("next", request)

    override fun previous(request: Int) = ask("previous", request)

    override fun mark(id: String) {
        calls += "mark $id"
    }

    override fun stop() {
        calls += "stop"
    }
}

@RunWith(RobolectricTestRunner::class)
class SentenceSpeechTest {
    private val source = FakeSource()
    private lateinit var voice: FakeVoice
    private val speech =
        SentenceSpeech(
            source,
            "A Mobi",
            speed = 1.25f,
            voicebox = { FakeVoice(it).also { made -> voice = made } },
            looper = Looper.getMainLooper(),
        )

    private fun block(vararg texts: String) = texts.mapIndexed { i, text -> SpokenSentence("$i", text) }

    private fun ready() {
        voice.listener.onReady(listOf(SpeechVoice("en-x", "English", needsNetwork = false)))
        speech.deliver(source.request, block("One.", "Two."))
    }

    @Test fun `speaks a block sentence by sentence, then asks for the next one`() {
        ready()
        assertEquals("One.", voice.spoken.last().second)
        assertEquals(1.25f, voice.rate)
        assertEquals(listOf("start", "mark 0"), source.calls)
        voice.finish()
        assertEquals("Two.", voice.spoken.last().second)
        voice.finish()
        assertEquals("next", source.calls.last())
        speech.deliver(source.request, block("Three."))
        assertEquals("Three.", voice.spoken.last().second)
    }

    @Test fun `an empty block is the end of the book`() {
        ready()
        voice.finish()
        voice.finish()
        speech.deliver(source.request, emptyList())
        assertTrue(speech.state.value.ended)
        assertFalse(speech.state.value.playing)
    }

    @Test fun `pause stops the voice and play says the same sentence again`() {
        ready()
        speech.pause()
        assertFalse(speech.state.value.playing)
        // A late "done" of the stopped sentence must not move on.
        voice.finish()
        speech.play()
        assertEquals("One.", voice.spoken.last().second)
    }

    @Test fun `an answer to an older ask is ignored`() {
        voice.listener.onReady(emptyList())
        speech.deliver(source.request - 1, block("Old."))
        assertTrue(voice.spoken.isEmpty())
    }

    @Test fun `next and previous move by sentence and cross blocks`() {
        ready()
        speech.next()
        assertEquals("Two.", voice.spoken.last().second)
        speech.previous()
        assertEquals("One.", voice.spoken.last().second)
        speech.previous()
        assertEquals("previous", source.calls.last())
    }

    @Test fun `an interruption pauses and a failure says so`() {
        ready()
        voice.listener.onInterrupted()
        assertFalse(speech.state.value.playing)
        voice.listener.onFailed()
        assertTrue(speech.state.value.failed)
    }

    @Test fun `the media session player shows the book and controls the voice`() {
        ready()
        val player = speech.player
        shadowOf(Looper.getMainLooper()).idle()
        assertTrue(player.playWhenReady)
        assertEquals("A Mobi", player.mediaMetadata.title.toString())
        assertTrue(player.isCommandAvailable(Player.COMMAND_SEEK_TO_NEXT))
        player.pause()
        shadowOf(Looper.getMainLooper()).idle()
        assertFalse(speech.state.value.playing)
        player.seekToNext()
        shadowOf(Looper.getMainLooper()).idle()
        assertEquals("mark 1", source.calls.last())
        player.stop()
        shadowOf(Looper.getMainLooper()).idle()
        assertTrue(speech.state.value.ended)
    }

    @Test fun `the page going away ends it, and closing frees the voice`() {
        ready()
        speech.end()
        assertTrue(speech.state.value.ended)
        speech.close()
        assertTrue(voice.released)
        assertEquals("stop", source.calls.last())
    }

    @Test
    fun theVoiceHearsWhatComesNextAndTheLocatorIsThePlace() {
        voice.listener.onReady(emptyList())
        val place = JsonObject(mapOf("href" to JsonPrimitive("a.xhtml")))
        speech.deliver(
            source.request,
            listOf(SpokenSentence("0", "one", place), SpokenSentence("1", "two")),
            listOf("three", "four"),
        )
        assertEquals(listOf("two", "three"), voice.coming)
        assertEquals(place, speech.state.value.sentence)
        voice.listener.onFellBack()
        assertTrue(speech.state.value.fellBack)
        speech.setVoice("x")
        assertFalse(speech.state.value.fellBack)
    }
}
