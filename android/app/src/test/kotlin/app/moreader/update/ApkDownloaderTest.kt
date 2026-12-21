package app.moreader.update

import app.moreader.support.expectThrows
import app.moreader.update.FakeGitHub.Companion.APK
import app.moreader.update.FakeGitHub.Companion.bytes
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.util.concurrent.TimeUnit

class ApkDownloaderTest {
    @get:Rule val folder = TemporaryFolder()

    private val github = FakeGitHub()
    private val downloader = ApkDownloader(github.http)
    private val target by lazy { File(folder.root, "updates/moreader-0.2.0.apk") }
    private val part by lazy { File(target.path + ".part") }

    @After fun tearDown() = github.stop()

    private fun asset(
        digest: String? = "sha256:${FakeGitHub.sha256(APK)}",
        size: Long = APK.size.toLong(),
    ) = GitHubAsset("moreader-0.2.0-arm64-v8a.apk", size, digest, github.url("download"))

    private fun download(asset: GitHubAsset = asset()) = runBlocking { downloader.download(asset, target) { _, _ -> } }

    private suspend fun refused(asset: GitHubAsset = asset()): UpdateError =
        expectThrows<UpdateException> { downloader.download(asset, target) { _, _ -> } }.error

    @Test fun `follows GitHub's redirect and reports progress`() {
        github.server.on("GET", "/download") {
            MockResponse
                .Builder()
                .code(302)
                .addHeader("Location", "/cdn")
                .build()
        }
        github.server.on("GET", "/cdn") { bytes(APK) }
        var last = 0L
        runBlocking { downloader.download(asset(), target) { received, _ -> last = received } }
        assertArrayEquals(APK, target.readBytes())
        assertEquals(APK.size.toLong(), last)
        assertFalse(part.exists())
    }

    @Test fun `a redirect to plain http on a host nobody confirmed is not followed`() =
        runBlocking {
            github.server.on("GET", "/download") {
                MockResponse
                    .Builder()
                    .code(302)
                    .addHeader("Location", "http://elsewhere.invalid/apk")
                    .build()
            }
            assertEquals(UpdateError.Offline, refused())
            assertFalse(target.exists())
        }

    @Test fun `a file that does not match its digest is refused and removed`() =
        runBlocking {
            github.serve(ByteArray(APK.size) { 7 })
            assertEquals(UpdateError.DigestMismatch, refused())
            assertFalse(target.exists())
            assertFalse(part.exists())
        }

    @Test fun `without a digest nothing is downloaded`() =
        runBlocking {
            github.serve()
            assertEquals(UpdateError.NoDigest, refused(asset(digest = null)))
            assertTrue(github.requests("/download").isEmpty())
        }

    @Test fun `more bytes than the release says are refused`() =
        runBlocking {
            github.serve()
            assertEquals(UpdateError.DigestMismatch, refused(asset(size = 1000)))
            assertFalse(part.exists())
        }

    @Test fun `a part left behind is continued with a range request`() {
        target.parentFile!!.mkdirs()
        part.writeBytes(APK.copyOfRange(0, 50_000))
        github.server.on("GET", "/download") { request ->
            assertEquals("bytes=50000-", request.headers["Range"])
            MockResponse
                .Builder()
                .code(206)
                .addHeader("Content-Range", "bytes 50000-${APK.size - 1}/${APK.size}")
                .body(Buffer().write(APK.copyOfRange(50_000, APK.size)))
                .build()
        }
        download()
        assertArrayEquals(APK, target.readBytes())
    }

    @Test fun `a server that ignores the range sends it all again`() {
        target.parentFile!!.mkdirs()
        part.writeBytes(ByteArray(50_000))
        github.serve()
        download()
        assertArrayEquals(APK, target.readBytes())
    }

    @Test fun `a refused range starts over`() {
        target.parentFile!!.mkdirs()
        part.writeBytes(ByteArray(50_000))
        github.server.on("GET", "/download") { if (it.headers["Range"] != null) bytes(ByteArray(0), 416) else bytes(APK) }
        download()
        assertArrayEquals(APK, target.readBytes())
    }

    @Test fun `a verified file is not downloaded twice`() {
        github.serve()
        download()
        download()
        assertEquals(1, github.requests("/download").size)
    }

    @Test fun `cancelling stops the transfer and keeps the part`() {
        github.server.on("GET", "/download") {
            MockResponse
                .Builder()
                .body(Buffer().write(APK))
                .throttleBody(20_000, 500, TimeUnit.MILLISECONDS)
                .build()
        }
        runBlocking {
            val started = CompletableDeferred<Unit>()
            val job = launch(Dispatchers.IO) { downloader.download(asset(), target) { _, _ -> started.complete(Unit) } }
            withTimeout(5_000) { started.await() }
            withTimeout(3_000) { job.cancelAndJoin() }
            assertTrue(job.isCancelled)
        }
        assertFalse(target.exists())
        assertTrue(part.length() in 1 until APK.size)
    }
}
