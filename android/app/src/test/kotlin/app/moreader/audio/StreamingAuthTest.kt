package app.moreader.audio

import android.net.Uri
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import app.moreader.data.net.AuthState
import app.moreader.data.net.forStreaming
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/**
 * How Media3 reads audio: an [OkHttpDataSource] over the app's one client (derived with
 * [forStreaming]). These tests drive that data source against a scripted server, as ExoPlayer would.
 */
@RunWith(RobolectricTestRunner::class)
class StreamingAuthTest {
    private val fake = FakeServer()

    @After fun tearDown() = fake.stop()

    private val bytes = ByteArray(100) { it.toByte() }

    private fun serveFile() {
        fake.on("GET", "/api/v1/files/8/content") { request ->
            val range = request.headers["Range"]
            val from = range?.removePrefix("bytes=")?.substringBefore('-')?.toIntOrNull() ?: 0
            val body = Buffer().write(bytes, from, bytes.size - from)
            MockResponse
                .Builder()
                .code(if (range != null) 206 else 200)
                .addHeader("Content-Type", "audio/mpeg")
                .addHeader("Content-Range", "bytes $from-${bytes.size - 1}/${bytes.size}")
                .body(body)
                .build()
        }
        fake.start()
    }

    private fun readAll(source: HttpDataSource): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(64)
        while (true) {
            val n = source.read(buffer, 0, buffer.size)
            if (n < 0) break
            out.write(buffer, 0, n)
        }
        return out.toByteArray()
    }

    @Test fun `the data source sends the bearer token and a range request like a seek does`() {
        serveFile()
        val http = TestHttp(listOf(fake.baseUrl))
        http.auth.credentials = AuthState.Credentials(fake.baseUrl, "tok-123")
        val source = OkHttpDataSource.Factory(http.client.forStreaming()).createDataSource()
        val uri = Uri.parse(fake.baseUrl.resolve("/api/v1/files/8/content").toString())

        source.open(
            DataSpec
                .Builder()
                .setUri(uri)
                .setPosition(40)
                .build(),
        )
        val read = readAll(source)
        source.close()

        assertEquals(60, read.size)
        assertEquals(40.toByte(), read[0])
        val request = fake.requests.single()
        assertEquals("Bearer tok-123", request.headers["Authorization"])
        assertEquals("bytes=40-", request.headers["Range"])
    }

    @Test fun `the token goes to the signed-in server only`() {
        serveFile()
        val http = TestHttp(listOf(fake.baseUrl))
        // credentials for another origin: the interceptor must not send them here
        http.auth.credentials = AuthState.Credentials(
            okhttp3.HttpUrl
                .Builder()
                .scheme("https")
                .host("other.example")
                .build(),
            "secret",
        )
        val source = OkHttpDataSource.Factory(http.client.forStreaming()).createDataSource()
        source.open(DataSpec(Uri.parse(fake.baseUrl.resolve("/api/v1/files/8/content").toString())))
        source.close()
        assertEquals(null, fake.requests.single().headers["Authorization"])
    }

    @Test fun `plain http to a host the user did not confirm is refused for streams too`() {
        serveFile()
        val http = TestHttp() // nothing confirmed
        val source = OkHttpDataSource.Factory(http.client.forStreaming()).createDataSource()
        val failure =
            try {
                source.open(DataSpec(Uri.parse(fake.baseUrl.resolve("/api/v1/files/8/content").toString())))
                null
            } catch (e: HttpDataSource.HttpDataSourceException) {
                e
            }
        assertTrue("the guard must stop the request", failure != null)
        assertTrue("no request reached the server", fake.requests.isEmpty())
    }

    @Test fun `the streaming client shares the guard and the token but has no call timeout`() {
        val http = TestHttp()
        val streaming = http.client.forStreaming()
        assertEquals(0, streaming.callTimeoutMillis)
        assertTrue(http.client.callTimeoutMillis > 0)
        assertEquals(http.client.interceptors.size, streaming.interceptors.size)
        assertTrue("same connection pool", http.client.connectionPool === streaming.connectionPool)
        assertEquals(false, streaming.followRedirects)
    }
}
