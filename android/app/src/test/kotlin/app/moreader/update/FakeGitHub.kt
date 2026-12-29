package app.moreader.update

import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import mockwebserver3.MockResponse
import okio.Buffer
import java.io.ByteArrayOutputStream
import java.security.MessageDigest
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/** A stand-in for GitHub: the latest release and its files, over the app's real HTTP stack. */
class FakeGitHub {
    val server = FakeServer().start()
    val http = UpdateHttp(TestHttp(listOf(server.baseUrl)).client)
    val latest get() = server.baseUrl.resolve("latest")!!

    fun url(path: String) = server.baseUrl.resolve(path).toString()

    /** The stand-in is plain http on localhost: what the real rule for GitHub's addresses would refuse. */
    fun downloader() = ApkDownloader(http, allowed = { it.host == server.baseUrl.host })

    fun release(
        tag: String,
        apk: ByteArray = APK,
        digest: String? = "sha256:${sha256(apk)}",
        size: Long = apk.size.toLong(),
        draft: Boolean = false,
        prerelease: Boolean = false,
        abi: String = "arm64-v8a",
        notes: String = "Fixes.",
        /** The release has a profile for the installation, for every Android from 9 on. */
        profile: ByteArray? = null,
    ) {
        val version = tag.removePrefix("v")
        val assets =
            listOfNotNull(
                """{"name":"moreader-$version-$abi.apk","size":$size,"digest":${digest?.let { "\"$it\"" }},""" +
                    """"browser_download_url":"${url("download")}"}""",
                profile?.let {
                    """{"name":"moreader-$version-$abi-api28.dm","size":${it.size},"digest":"sha256:${sha256(it)}",""" +
                        """"browser_download_url":"${url("profile")}"}"""
                },
            )
        server.json(
            "GET",
            "/latest",
            """{"tag_name":"$tag","draft":$draft,"prerelease":$prerelease,"body":"$notes","assets":[${assets.joinToString(",")}]}""",
        )
        if (profile != null) server.on("GET", "/profile") { bytes(profile) }
    }

    fun serve(bytes: ByteArray = APK) = server.on("GET", "/download") { bytes(bytes) }

    fun requests(path: String) = server.requests.filter { it.url.encodedPath == path }

    fun stop() = server.stop()

    companion object {
        val APK = ByteArray(200_000) { (it % 251).toByte() }

        val PROFILE: ByteArray =
            ByteArrayOutputStream()
                .also { bytes ->
                    ZipOutputStream(bytes).use {
                        it.putNextEntry(ZipEntry("primary.prof"))
                        it.write("pro\u0000015\u0000".toByteArray(Charsets.US_ASCII))
                    }
                }.toByteArray()

        fun sha256(bytes: ByteArray) = MessageDigest.getInstance("SHA-256").digest(bytes).toHex()

        fun bytes(
            body: ByteArray,
            code: Int = 200,
        ): MockResponse =
            MockResponse
                .Builder()
                .code(code)
                .body(Buffer().write(body))
                .build()
    }
}
