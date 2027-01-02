package app.moreader.reader

import android.content.ComponentCallbacks2
import android.content.ComponentName
import android.content.pm.ServiceInfo
import androidx.test.core.app.ApplicationProvider
import app.moreader.MoreaderApplication
import app.moreader.support.PlainTestApplication
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The process of `androidx.pdf` that parses a PDF (ADR 0039, 9). */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class)
class PdfProcessTest {
    @Test
    fun `the service that parses is isolated and nobody else's`() {
        val context = ApplicationProvider.getApplicationContext<PlainTestApplication>()
        val service =
            context.packageManager.getServiceInfo(
                ComponentName(context, "androidx.pdf.service.PdfDocumentServiceImpl"),
                0,
            )
        assertTrue(service.flags and ServiceInfo.FLAG_ISOLATED_PROCESS != 0)
        assertFalse(service.exported)
    }

    private class InTheParser : MoreaderApplication() {
        override fun isolated() = true
    }

    @Test
    fun `the application does nothing in that process, which has no files and no network`() {
        val app = InTheParser()
        app.onCreate()
        app.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_COMPLETE)
        try {
            app.container
            fail("the app was set up")
        } catch (_: UninitializedPropertyAccessException) {
            // Nothing of the app exists there.
        }
    }
}
