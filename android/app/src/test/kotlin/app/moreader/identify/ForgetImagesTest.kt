package app.moreader.identify

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.ui.identify.forget
import coil3.ImageLoader
import coil3.disk.DiskCache
import coil3.memory.MemoryCache
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import okio.Buffer
import okio.Path.Companion.toOkioPath
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.GraphicsMode

/** A changed cover keeps its address: after [forget] the loader must ask the server again. */
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@RunWith(RobolectricTestRunner::class)
class ForgetImagesTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()

    @After fun tearDown() = fake.stop()

    private fun png(): Buffer {
        val bitmap = android.graphics.Bitmap.createBitmap(4, 6, android.graphics.Bitmap.Config.ARGB_8888)
        val out = java.io.ByteArrayOutputStream()
        bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out)
        return Buffer().write(out.toByteArray())
    }

    @Test fun `a forgotten address is fetched again`() =
        runBlocking {
            fake.on("GET", "/api/v1/works/5/cover") {
                MockResponse
                    .Builder()
                    .addHeader("Content-Type", "image/png")
                    .body(png())
                    .build()
            }
            fake.start()
            val context = ApplicationProvider.getApplicationContext<Context>()
            val client = TestHttp(listOf(fake.baseUrl)).client
            val loader =
                ImageLoader
                    .Builder(context)
                    .components { add(OkHttpNetworkFetcherFactory(callFactory = { client })) }
                    .memoryCache(MemoryCache.Builder().maxSizeBytes(1L shl 20).build())
                    .diskCache {
                        DiskCache
                            .Builder()
                            .directory(folder.newFolder("covers").toOkioPath())
                            .maxSizeBytes(1L shl 20)
                            .build()
                    }.build()
            val url = fake.baseUrl.resolve("/api/v1/works/5/cover?size=full").toString()

            suspend fun load() {
                val result = loader.execute(ImageRequest.Builder(context).data(url).build())
                assertTrue("$result", result is SuccessResult)
            }
            load()
            load()
            assertEquals("cached", 1, fake.requests.size)
            loader.forget(listOf(url))
            load()
            assertEquals("asked again", 2, fake.requests.size)
        }
}
