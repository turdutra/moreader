package app.moreader.comic

import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class PageSourceTest {
    private val fake = FakeServer()

    @After fun tearDown() = fake.stop()

    private fun source(
        path: String = "/",
        itemId: Long = 42,
    ): ApiPageSource {
        fake.start()
        val api = TestHttp(listOf(fake.baseUrl)).api(fake.server.url(path))
        return ApiPageSource(api, itemId)
    }

    @Test fun `the page list keeps the server's order and sizes`() =
        runTest {
            fake.json(
                "GET",
                "/api/v1/items/42/pages",
                """{"count":3,"pages":[{"index":0,"name":"001.jpg","width":800,"height":1200},{"index":1,"name":"002.jpg"},""" +
                    """{"index":2,"name":"003.jpg","width":1600,"height":1200}]}""",
            )
            val pages = source().pages()
            assertEquals(listOf(0, 1, 2), pages.map { it.index })
            assertEquals(listOf("001.jpg", "002.jpg", "003.jpg"), pages.map { it.name })
            assertEquals(800, pages[0].width)
            assertEquals(null, pages[1].width)
            assertEquals(true, pages[2].isLandscape)
        }

    @Test fun `a page URL has the item, the 0-based index and the width`() {
        val s = source()
        val url = s.imageRequest(index = 7, maxWidthPx = 1080) as String
        assertEquals(fake.baseUrl.toString() + "api/v1/items/42/pages/7?width=1080", url)
    }

    @Test fun `the original image has no width parameter`() {
        val s = source()
        assertEquals(fake.baseUrl.toString() + "api/v1/items/42/pages/0", s.imageRequest(0, 0))
        assertEquals(fake.baseUrl.toString() + "api/v1/items/42/pages/0", s.imageRequest(0, -1))
    }

    @Test fun `equal arguments give equal requests, so preloaded pages hit the cache`() {
        val s = source()
        assertEquals(s.imageRequest(3, 900), s.imageRequest(3, 900))
        assertNotEquals(s.imageRequest(3, 900), s.imageRequest(3, 901))
        assertNotEquals(s.imageRequest(3, 900), s.imageRequest(4, 900))
    }

    @Test fun `the server only resizes up to 4096 pixels, so a larger width asks for 4096`() {
        val s = source()
        assertEquals(fake.baseUrl.toString() + "api/v1/items/42/pages/1?width=4096", s.imageRequest(1, 10_000))
    }

    @Test fun `a path prefix of the server address is kept`() {
        val s = source("/moreader/")
        assertEquals(fake.baseUrl.toString() + "moreader/api/v1/items/42/pages/2?width=500", s.imageRequest(2, 500))
    }
}
