package app.moreader

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.download.DownloadLayout
import app.moreader.data.fonts.FontRepository
import app.moreader.data.repo.BookCache
import app.moreader.ui.theme.AppAppearance
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

/** What the app container removes when a session ends: the downloaded books of the account stay nowhere. */
@RunWith(RobolectricTestRunner::class)
class SignOutWipeTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val container: AppContainer get() = (context as MoreaderApplication).container

    private fun book(
        server: Long,
        name: String,
    ) = File(BookCache.dirFor(context.cacheDir, server), name).apply {
        parentFile!!.mkdirs()
        writeText("book bytes")
    }

    @Test fun `clearing the local data removes every downloaded book of every server`() =
        runBlocking {
            val files = listOf(book(1, "5-11-100.epub"), book(1, "5-11-100.epub.etag"), book(1, "6-12-9.epub.part"), book(2, "7-13-5.pdf"))
            assertTrue(files.all { it.exists() })

            container.clearLocalData()

            assertFalse("cacheDir/books is gone", BookCache.root(context.cacheDir).exists())
            assertTrue(files.none { it.exists() })
        }

    @Test fun `clearing the local data also removes every download of every server and user`() =
        runBlocking {
            val downloads =
                listOf(
                    File(DownloadLayout.itemDir(context.filesDir, 1, 7, 5), "f1.epub"),
                    File(DownloadLayout.itemDir(context.filesDir, 1, 8, 5), "manifest.json"),
                    File(DownloadLayout.itemDir(context.filesDir, 2, 7, 6), "p0"),
                ).onEach {
                    it.parentFile!!.mkdirs()
                    it.writeText("downloaded")
                }

            container.clearLocalData()

            assertFalse("filesDir/downloads is gone", DownloadLayout.root(context.filesDir).exists())
            assertTrue(downloads.none { it.exists() })
        }

    @Test fun `clearing the local data removes the account's fonts`() =
        runBlocking {
            val font = File(FontRepository.dir(context.filesDir, 1, 7), "f1.ttf").apply {
                parentFile!!.mkdirs()
                writeText("font")
            }

            container.clearLocalData()

            assertFalse(font.exists())
        }

    @Test fun `with no books downloaded clearing is a no-op`() =
        runBlocking {
            container.clearLocalData()
            assertFalse(BookCache.root(context.cacheDir).exists())
        }

    @Test fun `books added from the phone are not the account's and stay`() =
        runBlocking {
            val book = File(context.filesDir, "phone/1/f1.epub").apply {
                parentFile!!.mkdirs()
                writeText("mine")
            }

            container.clearLocalData()

            assertTrue(book.exists())
        }

    @Test fun `clearing the local data goes back to the phone's light or dark`() =
        runBlocking {
            container.appearance.set(AppAppearance.Dark)

            container.clearLocalData()

            assertEquals(AppAppearance.System, container.appearance.state.value)
        }

    @Test fun `clearing the local data empties the pictures cut for the journal`() =
        runBlocking {
            container.pictureCache.put(
                "5:0:null:400",
                android.graphics.Bitmap.createBitmap(10, 10, android.graphics.Bitmap.Config.ARGB_8888),
            )

            container.clearLocalData()

            assertEquals(null, container.pictureCache["5:0:null:400"])
        }
}
