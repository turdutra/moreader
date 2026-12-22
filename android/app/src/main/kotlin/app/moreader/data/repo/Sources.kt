package app.moreader.data.repo

import app.moreader.data.api.SourceInfoDto
import app.moreader.data.model.MetadataSource
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/** [url] if it is an https address of [site] or of a subdomain of it, else null: nothing else is opened. */
fun httpsPageOn(
    url: String,
    site: String,
): String? =
    url
        .toHttpUrlOrNull()
        ?.takeIf { it.isHttps && (it.host == site || it.host.endsWith(".$site")) }
        ?.toString()

/** The credit to show, or null when the server's page is not one of AniList. */
fun SourceInfoDto.toSource(): MetadataSource? =
    httpsPageOn(url, "anilist.co")?.takeIf { provider == "anilist" }?.let { MetadataSource(name, it) }
