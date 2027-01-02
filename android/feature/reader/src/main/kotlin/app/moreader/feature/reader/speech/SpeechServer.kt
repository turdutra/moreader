package app.moreader.feature.reader.speech

/** A voice of the server's speech server (ADR 0039). */
data class ServerVoice(
    val id: String,
    val name: String,
    /** `en-US`, `pt-BR`; empty when it is not known. */
    val language: String,
)

/** The speech server behind the moreader server, as the app reaches it. The reader itself knows no network. */
interface SpeechServer {
    /** The server has a speech server (as last seen, when it cannot be asked now). */
    suspend fun offered(): Boolean

    /** Its voices; null when they cannot be had (offline, the server away). */
    suspend fun voices(): List<ServerVoice>?

    /** One sentence as MP3. Kept in memory only. Throws when it cannot be had. */
    suspend fun audio(
        text: String,
        voice: String,
        language: String,
    ): ByteArray
}

private const val SERVER_PREFIX = "server:"

/** The id a server voice has among the choices. */
fun serverChoice(id: String): String = SERVER_PREFIX + id

/** The id of the server voice a choice names, or null for a phone voice (or no choice). */
fun serverVoiceId(choice: String?): String? = choice?.takeIf { it.startsWith(SERVER_PREFIX) }?.removePrefix(SERVER_PREFIX)

/** The server's voices for a book in [language]: those of its language and those that name none. */
internal fun serverVoicesFor(
    voices: List<ServerVoice>,
    language: String?,
): List<ServerVoice> {
    val wanted = baseOf(language)
    return voices.filter { wanted.isEmpty() || it.language.isEmpty() || baseOf(it.language) == wanted }
}

private fun baseOf(language: String?): String =
    language
        .orEmpty()
        .substringBefore('-')
        .substringBefore('_')
        .lowercase()

/** Cuts a sentence longer than the server takes, at a space where there is one. */
internal fun serverPieces(
    text: String,
    max: Int = 1000,
): List<String> {
    val out = mutableListOf<String>()
    var rest = text.trim()
    while (rest.length > max) {
        var cut = rest.lastIndexOf(' ', max)
        if (cut <= 0) cut = max
        out += rest.substring(0, cut).trim()
        rest = rest.substring(cut).trim()
    }
    if (rest.isNotEmpty()) out += rest
    return out
}
