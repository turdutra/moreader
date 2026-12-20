package app.moreader.data.net

import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/** What the user typed on the server screen, checked and normalised. */
sealed interface ServerUrlResult {
    /**
     * @property url canonical base URL (host lower-cased, default port dropped, trailing slash)
     * @property cleartext true for `http://`: needs the user's explicit confirmation
     * @property schemeDefaulted the user typed no scheme and `https://` was assumed
     */
    data class Valid(
        val url: HttpUrl,
        val cleartext: Boolean,
        val schemeDefaulted: Boolean,
    ) : ServerUrlResult

    data class Invalid(
        val reason: Reason,
    ) : ServerUrlResult

    enum class Reason { Empty, UnsupportedScheme, Malformed, HasCredentials, HasQueryOrFragment }
}

object ServerUrl {
    private val schemeRegex = Regex("^([a-zA-Z][a-zA-Z0-9+.-]*)://")

    fun parse(input: String): ServerUrlResult {
        val text = input.trim()
        if (text.isEmpty()) return ServerUrlResult.Invalid(ServerUrlResult.Reason.Empty)
        if (text.any { it.isWhitespace() }) return ServerUrlResult.Invalid(ServerUrlResult.Reason.Malformed)

        val scheme =
            schemeRegex
                .find(text)
                ?.groupValues
                ?.get(1)
                ?.lowercase()
        if (scheme != null && scheme != "http" && scheme != "https") {
            return ServerUrlResult.Invalid(ServerUrlResult.Reason.UnsupportedScheme)
        }
        val defaulted = scheme == null
        val url =
            (if (defaulted) "https://$text" else text).toHttpUrlOrNull()
                ?: return ServerUrlResult.Invalid(ServerUrlResult.Reason.Malformed)

        if (url.username.isNotEmpty() || url.password.isNotEmpty()) {
            return ServerUrlResult.Invalid(ServerUrlResult.Reason.HasCredentials)
        }
        if (url.query != null || url.fragment != null) {
            return ServerUrlResult.Invalid(ServerUrlResult.Reason.HasQueryOrFragment)
        }
        // Keep a path prefix (reverse proxy under /moreader) but not a trailing run of slashes.
        val path = url.encodedPath.trimEnd('/') + "/"
        val base = url.newBuilder().encodedPath(path).build()
        return ServerUrlResult.Valid(base, cleartext = !base.isHttps, schemeDefaulted = defaulted)
    }

    /** "host:port" key used for the cleartext allow-list. */
    fun hostKey(url: HttpUrl): String = "${url.host}:${url.port}"

    /** The URL without the trailing slash, for showing to people. */
    fun display(url: HttpUrl): String = url.toString().trimEnd('/')
}
