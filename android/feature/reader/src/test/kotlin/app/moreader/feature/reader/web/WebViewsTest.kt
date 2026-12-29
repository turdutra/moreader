package app.moreader.feature.reader.web

import android.webkit.WebViewClient
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class WebViewsTest {
    /**
     * What Readium's page views do with their web view client is passed on by [GuardedWebViewClient]. A new version of
     * Readium that overrides another method, or that has its own answer for the end of the renderer, is noticed here.
     */
    @Test fun `everything readium overrides in its web view clients is passed on`() {
        val passedOn = GuardedWebViewClient::class.java.declaredMethods
            .map { it.name }
            .toSet()
        for (name in listOf("R2EpubPageFragment\$onCreateView$3", "R2FXLPageFragment\$setupWebView$2")) {
            val client = Class.forName("org.readium.r2.navigator.pager.$name")
            assertTrue("$name is a web view client", WebViewClient::class.java.isAssignableFrom(client))
            val overridden =
                client.declaredMethods
                    .map { it.name }
                    .filterNot { '$' in it } // lambdas of its own
                    .toSet()
            assertTrue("$name overrides something", overridden.isNotEmpty())
            assertEquals("$name: not passed on", emptySet<String>(), overridden - passedOn)
            assertTrue("$name: has an answer of its own now", "onRenderProcessGone" !in overridden)
        }
    }
}
