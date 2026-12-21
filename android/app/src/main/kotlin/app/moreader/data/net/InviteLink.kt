package app.moreader.data.net

import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/**
 * An invite link (ADR 0021): which server, and which code. Two forms:
 * - the web link, `https://<server>[/prefix]/invite/<code>`, as the admin copies it;
 * - the app link, `moreader://invite?server=<url-encoded base URL>&code=<code>` ("Open in the app").
 *
 * Both come from outside the app (a paste, another app's intent), so anything else is refused:
 * only http and https servers, no user name, password, extra query or fragment.
 */
data class InviteLink(
    /** The server's base URL, normalised like a typed address (trailing slash). */
    val server: HttpUrl,
    val code: String,
) {
    /** The code is a secret: not in logs. */
    override fun toString() = "InviteLink(server=$server, code=<redacted>)"

    companion object {
        const val APP_SCHEME = "moreader"
        const val APP_HOST = "invite"

        private const val MAX_LENGTH = 4096
        private val CODE = Regex("[A-Za-z0-9_-]{20,128}")
        private val WEB_SCHEME = Regex("^https?://", RegexOption.IGNORE_CASE)

        fun parse(input: String): InviteLink? {
            val text = input.trim()
            if (text.length > MAX_LENGTH || text.any { it.isWhitespace() }) return null
            return if (text.startsWith("$APP_SCHEME:", ignoreCase = true)) parseApp(text) else parseWeb(text)
        }

        private fun parseApp(text: String): InviteLink? {
            val rest = text.substring(APP_SCHEME.length + 1)
            if (!rest.startsWith("//")) return null
            // HttpUrl knows how to read a query; the scheme is only a stand-in.
            val url = "http:$rest".toHttpUrlOrNull() ?: return null
            if (url.host != APP_HOST || url.port != 80 || url.encodedPath != "/") return null
            if (url.username.isNotEmpty() || url.password.isNotEmpty() || url.fragment != null) return null
            if (url.queryParameterNames != setOf("server", "code")) return null
            val server = url.queryParameterValues("server").singleOrNull() ?: return null
            val code = url.queryParameterValues("code").singleOrNull() ?: return null
            return of(server, code)
        }

        private fun parseWeb(text: String): InviteLink? {
            if (!WEB_SCHEME.containsMatchIn(text)) return null
            val url = text.toHttpUrlOrNull() ?: return null
            if (url.username.isNotEmpty() || url.password.isNotEmpty()) return null
            if (url.query != null || url.fragment != null) return null
            val segments = url.pathSegments.dropLastWhile { it.isEmpty() }
            if (segments.size < 2 || segments[segments.size - 2] != APP_HOST) return null
            val base = url.newBuilder().encodedPath("/")
            segments.dropLast(2).forEach { base.addPathSegment(it) }
            return of(base.build().toString(), segments.last())
        }

        private fun of(
            server: String,
            code: String,
        ): InviteLink? {
            if (!CODE.matches(code) || !WEB_SCHEME.containsMatchIn(server)) return null
            val parsed = ServerUrl.parse(server) as? ServerUrlResult.Valid ?: return null
            return InviteLink(parsed.url, code)
        }
    }
}
