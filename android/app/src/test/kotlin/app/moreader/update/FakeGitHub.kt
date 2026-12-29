package app.moreader.update

import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import mockwebserver3.MockResponse
import okio.Buffer
import java.security.MessageDigest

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
    ) {
        val version = tag.removePrefix("v")
        server.json(
            "GET",
            "/latest",
            """{"tag_name":"$tag","draft":$draft,"prerelease":$prerelease,"body":"$notes","assets":[""" +
                """{"name":"moreader-$version-$abi.apk","size":$size,"digest":${digest?.let { "\"$it\"" }},""" +
                """"browser_download_url":"${url("download")}"}]}""",
        )
    }

    fun serve(bytes: ByteArray = APK) = server.on("GET", "/download") { bytes(bytes) }

    fun requests(path: String) = server.requests.filter { it.url.encodedPath == path }

    fun stop() = server.stop()

    companion object {
        val APK = ByteArray(200_000) { (it % 251).toByte() }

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
