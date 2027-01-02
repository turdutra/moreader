package app.moreader.feature.reader.speech

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

private class FakeServer(
    var listed: List<ServerVoice>? = listOf(ServerVoice("pf_dora", "Dora", "pt-BR"), ServerVoice("af_bella", "Bella", "en-US")),
) : SpeechServer {
    val asked = mutableListOf<String>()
    var away = false

    override suspend fun offered() = true

    override suspend fun voices() = listed

    override suspend fun audio(
        text: String,
        voice: String,
        language: String,
    ): ByteArray {
        asked += text
        if (away) throw IOException("away")
        return text.toByteArray()
    }
}

private class FakeClips : ClipPlayer {
    val played = mutableListOf<Pair<String, Float>>()
    var ended: (() -> Unit)? = null

    override fun play(
        audio: ByteArray,
        speed: Float,
        onEnd: () -> Unit,
        onError: () -> Unit,
    ): Boolean {
        played += String(audio) to speed
        ended = onEnd
        return true
    }

    override fun waiting() = Unit

    override fun stop() = Unit

    override fun release() = Unit
}

private class Phone(
    private val listener: Voicebox.Listener,
) : Voicebox {
    val spoken = mutableListOf<String>()

    init {
        listener.onReady(listOf(SpeechVoice("phone", "Phone", needsNetwork = false)))
    }

    override fun speak(
        utterance: String,
        text: String,
    ) {
        spoken += text
    }

    override fun stop() = Unit

    override fun setSpeed(speed: Float) = Unit

    override fun setVoice(id: String?) = Unit

    override fun release() = Unit
}

class ServerVoiceboxTest {
    private val server = FakeServer()
    private val clips = FakeClips()
    private val done = mutableListOf<String>()
    private var voices = emptyList<SpeechVoice>()
    private var fellBack = 0
    private lateinit var phone: Phone

    private fun voicebox(saved: String?): ServerVoicebox =
        ServerVoicebox(
            server = server,
            language = "en",
            saved = saved,
            player = clips,
            listener =
                object : Voicebox.Listener {
                    override fun onReady(voices: List<SpeechVoice>) {
                        this@ServerVoiceboxTest.voices = voices
                    }

                    override fun onDone(utterance: String) {
                        done += utterance
                    }

                    override fun onFailed() = error("failed")

                    override fun onInterrupted() = error("interrupted")

                    override fun onFellBack() {
                        fellBack++
                    }
                },
            phone = { listener -> Phone(listener).also { phone = it } },
            scope = CoroutineScope(Dispatchers.Unconfined),
        )

    @Test
    fun theServersVoicesOfTheLanguageComeFirst() {
        voicebox(null)
        assertEquals(listOf("server:af_bella", "phone"), voices.map { it.id })
    }

    @Test
    fun aServerVoiceSpeaksAndFetchesOneAhead() {
        val box = voicebox("server:af_bella")
        box.setSpeed(1.5f)
        box.prepare(listOf("two", "three"))
        box.speak("1", "one")
        assertEquals(listOf("one", "two"), server.asked)
        assertEquals(listOf("one" to 1.5f), clips.played)
        clips.ended!!()
        assertEquals(listOf("1"), done)
        assertTrue(phone.spoken.isEmpty())
    }

    @Test
    fun whenTheServerFailsTwiceThePhoneGoesOnAndItIsSaidOnce() {
        val box = voicebox("server:af_bella")
        server.away = true
        box.speak("1", "one")
        box.speak("2", "two")
        assertEquals(listOf("one", "one"), server.asked)
        assertEquals(listOf("one", "two"), phone.spoken)
        assertEquals(1, fellBack)
    }

    @Test
    fun offlineThePhoneSpeaksInsteadOfTheChosenServerVoice() {
        server.listed = null
        val box = voicebox("server:af_bella")
        box.speak("1", "one")
        assertEquals(listOf("one"), phone.spoken)
        assertEquals(1, fellBack)
        assertTrue(server.asked.isEmpty())
    }

    @Test
    fun aLongSentenceGoesInPieces() {
        val long = "word ".repeat(300).trim()
        val pieces = serverPieces(long)
        assertTrue(pieces.size == 2 && pieces.all { it.length <= 1000 })
        assertEquals(long, pieces.joinToString(" "))
    }

    @Test
    fun blocksAreReadOneAhead() {
        val read =
            mutableListOf(
                listOf(SpokenSentence("0", "a")),
                listOf(SpokenSentence("1", "b")),
            )
        var first: Pair<List<String>, List<String>>? = null
        val source =
            BlockSource(
                object : SentenceBlocks {
                    override suspend fun next() = read.removeFirstOrNull()

                    override suspend fun previous() = null
                },
                CoroutineScope(Dispatchers.Unconfined),
                deliver = { _, block, ahead -> first = block.map { it.text } to ahead },
            )
        source.start(1)
        assertEquals(listOf("a") to listOf("b"), first)
    }
}
