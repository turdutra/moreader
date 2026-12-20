package app.moreader.api

import app.moreader.data.net.ServerUrl
import app.moreader.data.net.ServerUrlResult
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ServerUrlTest {
    private fun valid(input: String) = ServerUrl.parse(input) as ServerUrlResult.Valid

    private fun invalid(input: String) = (ServerUrl.parse(input) as ServerUrlResult.Invalid).reason

    @Test fun `https is the default when no scheme is typed`() {
        val v = valid("truenas.tail1234.ts.net")
        assertEquals("https://truenas.tail1234.ts.net/", v.url.toString())
        assertTrue(v.schemeDefaulted)
        assertFalse(v.cleartext)
    }

    @Test fun `http is flagged as cleartext and keeps its port`() {
        val v = valid("http://100.101.102.103:8080")
        assertEquals("http://100.101.102.103:8080/", v.url.toString())
        assertTrue(v.cleartext)
        assertFalse(v.schemeDefaulted)
    }

    @Test fun `canonical form lower-cases the host, drops default ports and trailing slashes`() {
        assertEquals("https://example.com/", valid("  HTTPS://Example.COM:443///  ").url.toString())
        assertEquals("http://example.com/", valid("http://example.com:80").url.toString())
    }

    @Test fun `a path prefix of a reverse proxy is kept`() {
        assertEquals("https://example.com/moreader/", valid("https://example.com/moreader").url.toString())
        assertEquals("https://example.com/moreader/", valid("https://example.com/moreader/").url.toString())
    }

    @Test fun `host key combines host and effective port`() {
        assertEquals("example.com:443", ServerUrl.hostKey(valid("example.com").url))
        assertEquals("host:8080", ServerUrl.hostKey(valid("http://host:8080").url))
    }

    @Test fun `display drops the trailing slash`() {
        assertEquals("https://example.com/moreader", ServerUrl.display(valid("example.com/moreader").url))
    }

    @Test fun `rejects empty, other schemes, credentials, queries and garbage`() {
        assertEquals(ServerUrlResult.Reason.Empty, invalid("   "))
        assertEquals(ServerUrlResult.Reason.UnsupportedScheme, invalid("ftp://example.com"))
        assertEquals(ServerUrlResult.Reason.UnsupportedScheme, invalid("file:///etc/passwd"))
        assertEquals(ServerUrlResult.Reason.HasCredentials, invalid("https://user:pw@example.com"))
        assertEquals(ServerUrlResult.Reason.HasQueryOrFragment, invalid("https://example.com/?a=b"))
        assertEquals(ServerUrlResult.Reason.HasQueryOrFragment, invalid("https://example.com/#top"))
        assertEquals(ServerUrlResult.Reason.Malformed, invalid("https://exa mple.com"))
        assertEquals(ServerUrlResult.Reason.Malformed, invalid("https://"))
    }

    @Test fun `ipv6 literals work`() {
        val v = valid("http://[fd7a:115c:a1e0::1]:8080")
        assertTrue(v.cleartext)
        assertEquals("fd7a:115c:a1e0::1:8080", ServerUrl.hostKey(v.url))
    }
}
