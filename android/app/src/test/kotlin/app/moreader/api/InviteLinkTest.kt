package app.moreader.api

import app.moreader.data.net.InviteLink
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class InviteLinkTest {
    private val code = "Ab-_0123456789Ab-_0123456789Ab-_0123456789x"

    private fun parsed(text: String) = InviteLink.parse(text)?.let { it.server.toString() to it.code }

    @Test fun `the web link gives the server and the code`() {
        assertEquals("https://nas.example/" to code, parsed("https://nas.example/invite/$code"))
        assertEquals("http://192.168.1.5:8080/" to code, parsed("  http://192.168.1.5:8080/invite/$code/  "))
        assertEquals("https://nas.example/" to code, parsed("HTTPS://NAS.Example:443/invite/$code"))
        // Behind a reverse proxy under a path, and a path that itself says "invite".
        assertEquals("https://nas.example/moreader/" to code, parsed("https://nas.example/moreader/invite/$code"))
        assertEquals("https://nas.example/invite/" to code, parsed("https://nas.example/invite/invite/$code"))
    }

    @Test fun `the app link gives the server and the code`() {
        assertEquals(
            "http://nas:8080/" to code,
            parsed("moreader://invite?server=http%3A%2F%2Fnas%3A8080&code=$code"),
        )
        assertEquals(
            "https://nas.example/moreader/" to code,
            parsed("moreader://invite?code=$code&server=https%3A%2F%2Fnas.example%2Fmoreader"),
        )
    }

    @Test fun `everything else is refused`() {
        val server = "https%3A%2F%2Fnas.example"
        val bad =
            listOf(
                "",
                "hello",
                "nas.example/invite/$code",
                "ftp://nas.example/invite/$code",
                "javascript:alert(1)",
                "https://nas.example/invite/",
                "https://nas.example/$code",
                "https://nas.example/invited/$code",
                "https://nas.example/invite/$code/more",
                "https://nas.example/invite/short",
                "https://nas.example/invite/$code.",
                "https://nas.example/invite/${"a".repeat(129)}",
                "https://nas.example/invite/$code?x=1",
                "https://nas.example/invite/$code#x",
                "https://user:pw@nas.example/invite/$code",
                "Join here: https://nas.example/invite/$code",
                "moreader://invite",
                "moreader://invite?code=$code",
                "moreader://invite?server=$server",
                "moreader://invite?server=$server&code=$code&code=$code",
                "moreader://invite?server=$server&code=$code&extra=1",
                "moreader://invite?server=$server&code=bad%20code%20bad%20code%20bad",
                "moreader://invite?server=nas.example&code=$code",
                "moreader://invite?server=file%3A%2F%2F%2Fetc&code=$code",
                "moreader://invite?server=intent%3A%2F%2Fx&code=$code",
                "moreader://invite?server=https%3A%2F%2Fu%3Ap%40nas.example&code=$code",
                "moreader://invite?server=https%3A%2F%2Fnas.example%2F%3Fa%3Db&code=$code",
                "moreader://other?server=$server&code=$code",
                "moreader://invite/path?server=$server&code=$code",
                "moreader://u@invite?server=$server&code=$code",
                "moreader:invite?server=$server&code=$code",
                "https://nas.example/invite/$code" + "x".repeat(5000),
            )
        for (text in bad) assertNull(text, InviteLink.parse(text))
    }

    @Test fun `the code does not show up in logs`() {
        val link = InviteLink.parse("https://nas.example/invite/$code")!!
        assertFalse(link.toString().contains(code))
    }
}
