package app.moreader.audio

import app.moreader.data.api.MoreaderApi
import app.moreader.data.api.SpeechRequestDto
import app.moreader.data.lang.LanguagePrefs
import app.moreader.feature.reader.speech.ServerVoice
import app.moreader.feature.reader.speech.SpeechServer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.withTimeoutOrNull

/** The speech server behind the signed-in account's moreader server (ADR 0039). */
class ServerSpeech(
    private val api: () -> MoreaderApi?,
    private val prefs: () -> LanguagePrefs,
) : SpeechServer {
    override suspend fun offered(): Boolean {
        val api = api() ?: return false
        val now = attempt { withTimeoutOrNull(INFO_TIMEOUT_MS) { api.info().features?.speech == true } }
        if (now == null) return prefs().speechOffered()
        prefs().setSpeechOffered(now)
        return now
    }

    override suspend fun voices(): List<ServerVoice>? {
        val api = api() ?: return null
        return attempt { api.speechVoices().map { ServerVoice(it.id, it.name, it.language) } }
    }

    override suspend fun audio(
        text: String,
        voice: String,
        language: String,
    ): ByteArray {
        val api = checkNotNull(api()) { "signed out" }
        return api.speak(SpeechRequestDto(text, voice, language))
    }

    /** Null when the server cannot be asked; the phone's voice is then used. */
    private suspend fun <T> attempt(ask: suspend () -> T): T? =
        try {
            ask()
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            null
        }

    private companion object {
        const val INFO_TIMEOUT_MS = 3_000L
    }
}
