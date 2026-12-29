package app.moreader.phone

import android.content.Intent
import android.net.Uri
import app.moreader.sharedBooksOf
import app.moreader.withoutRoutes
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** What "Open with moreader" and Share hand over (ADR 0024). */
@RunWith(RobolectricTestRunner::class)
class SharedBooksTest {
    private val book = Uri.parse("content://com.example.files/book.epub")
    private val other = Uri.parse("content://com.example.files/2.pdf")

    private fun of(intent: Intent) = sharedBooksOf(intent, "app.moreader")

    @Test fun `view, share and share several give their content URIs`() {
        assertEquals(listOf(book), of(Intent(Intent.ACTION_VIEW, book)))
        assertEquals(listOf(book), of(Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, book)))
        assertEquals(
            listOf(book, other),
            of(Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, arrayListOf(book, other))),
        )
    }

    @Test fun `another app cannot name a screen of ours to open`() {
        val intent =
            Intent(Intent.ACTION_MAIN)
                .putExtra("android-support-nav:controller:deepLinkIds", intArrayOf(1, 2))
                .putExtra("android-support-nav:controller:deepLinkExtras", android.os.Bundle())
                .putExtra("other", 1)
        withoutRoutes(intent)
        assertEquals(setOf("other"), intent.extras!!.keySet())

        val address = Intent(Intent.ACTION_VIEW, Uri.parse("android-app://androidx.navigation/trash"))
        withoutRoutes(address)
        assertEquals(null, address.data)

        val invite = Intent(Intent.ACTION_VIEW, Uri.parse("moreader://invite?code=1"))
        withoutRoutes(invite)
        assertEquals("moreader", invite.data!!.scheme)
        withoutRoutes(null)
    }

    @Test fun `file paths, our own provider, invite links and a reopened task are not books`() {
        for (uri in listOf("file:///data/data/app.moreader/files/x.pdf", "content://app.moreader.exports/x", "moreader://invite?code=1")) {
            assertEquals(uri, emptyList<Uri>(), of(Intent(Intent.ACTION_VIEW, Uri.parse(uri))))
        }
        assertEquals(emptyList<Uri>(), of(Intent(Intent.ACTION_VIEW, book).addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY)))
        assertEquals(emptyList<Uri>(), of(Intent(Intent.ACTION_MAIN)))
    }
}
