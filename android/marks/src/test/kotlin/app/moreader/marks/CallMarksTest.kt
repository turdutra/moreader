package app.moreader.marks

import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.Assert.assertEquals
import org.junit.Test

class CallMarksTest {
    private fun told(url: String) = CallMarks.pathOf(url.toHttpUrl())

    @Test fun `a request is told by its path and ids`() {
        assertEquals("/items/12/pages/3?width=1280", told("https://books.example:8443/shelf/api/v1/items/12/pages/3?width=1280"))
        assertEquals("/works?limit=50&offset=0", told("https://books.example/api/v1/works?offset=0&limit=50"))
        assertEquals("/works/7/cover?size=thumb", told("https://books.example/api/v1/works/7/cover?size=thumb"))
    }

    @Test fun `neither the server nor what was searched for is told`() {
        assertEquals("/works?limit=50", told("https://me:secret@books.example/api/v1/works?q=a+private+title&limit=50&filter=%7B%7D"))
        assertEquals("/items/by-fingerprint/*", told("https://books.example/api/v1/items/by-fingerprint/v2:0A1B2C"))
        assertEquals("(elsewhere)", told("https://api.github.com/repos/someone/something/releases/latest"))
        assertEquals("/works", told("https://books.example/api/v1/works?limit=a+name"))
    }
}
