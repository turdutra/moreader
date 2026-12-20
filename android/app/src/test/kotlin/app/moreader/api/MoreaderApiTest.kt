package app.moreader.api

import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.net.AuthState
import app.moreader.data.net.CleartextNotAllowedException
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.TestHttp
import app.moreader.support.expectThrows
import kotlinx.coroutines.test.runTest
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class MoreaderApiTest {
    private val fake = FakeServer()
    private lateinit var http: TestHttp

    private fun api(path: String = "/") =
        run {
            fake.start()
            http = TestHttp(listOf(fake.baseUrl))
            http.api(fake.server.url(path))
        }

    @After fun tearDown() = fake.stop()

    @Test fun `info decodes and ignores fields it does not know`() =
        runTest {
            fake.json("GET", "/api/v1/info", """{"name":"Shelf","version":"1.2.3","setup_required":true,"new_field":1}""")
            val info = api().info()
            assertEquals("Shelf", info.name)
            assertEquals("1.2.3", info.version)
            assertTrue(info.setupRequired)
        }

    @Test fun `login sends the credentials and device name as json`() =
        runTest {
            fake.json("POST", "/api/v1/auth/login", Json.LOGIN)
            val response = api().login("arthur", "s3cret", "Pixel 8")
            assertEquals("tok-123", response.token)
            assertEquals("arthur", response.user.username)
            val sent = fake.requests.single()
            assertEquals("""{"username":"arthur","password":"s3cret","device_name":"Pixel 8"}""", sent.body?.utf8())
            assertTrue(sent.headers["Content-Type"]!!.startsWith("application/json"))
            assertNull("no token before login", sent.headers["Authorization"])
        }

    @Test fun `login leaves the device name out when blank`() =
        runTest {
            fake.json("POST", "/api/v1/auth/login", Json.LOGIN)
            api().login("a", "b", null)
            assertEquals(
                """{"username":"a","password":"b"}""",
                fake.requests
                    .single()
                    .body
                    ?.utf8(),
            )
        }

    @Test fun `the bearer token goes to the signed-in server on every request`() =
        runTest {
            fake.json("GET", "/api/v1/auth/me", """{"id":7,"username":"arthur","role":"admin"}""")
            val api = api()
            http.auth.credentials = AuthState.Credentials(fake.baseUrl, "tok-123")
            assertEquals("arthur", api.me().username)
            assertEquals("Bearer tok-123", fake.requests.single().headers["Authorization"])
            assertEquals("moreader-test", fake.requests.single().headers["User-Agent"])
        }

    @Test fun `the token is never sent to another host`() =
        runTest {
            fake.json("GET", "/api/v1/info", Json.SERVER_INFO)
            val api = api()
            // Credentials for a different origin (other port): must not leak here.
            http.auth.credentials =
                AuthState.Credentials(
                    fake.server
                        .url("/")
                        .newBuilder()
                        .port(1)
                        .build(),
                    "secret",
                )
            api.info()
            assertNull(fake.requests.single().headers["Authorization"])
        }

    @Test fun `error bodies become ApiException with code and retry-after`() =
        runTest {
            fake.on("POST", "/api/v1/auth/login") {
                FakeServer.jsonResponse(
                    """{"error":"too_many_attempts","message":"slow down"}""",
                    429,
                    "Retry-After" to "42",
                )
            }
            val e = expectThrows<ApiException> { api().login("a", "b", null) }
            assertEquals(429, e.status)
            assertEquals("too_many_attempts", e.code)
            assertEquals("slow down", e.message)
            assertEquals(42L, e.retryAfterSeconds)
            assertFalse(e.isUnauthorized)
        }

    @Test fun `a non-json error still gives an ApiException`() =
        runTest {
            fake.on("GET", "/api/v1/info") {
                MockResponse
                    .Builder()
                    .code(502)
                    .body("<html>bad gateway</html>")
                    .build()
            }
            val e = expectThrows<ApiException> { api().info() }
            assertEquals(502, e.status)
            assertNull(e.code)
            assertEquals("HTTP 502", e.message)
        }

    @Test fun `a 200 that is not moreader json is a BadResponseException`() =
        runTest {
            fake.on("GET", "/api/v1/info") { MockResponse.Builder().body("<html>hello</html>").build() }
            expectThrows<BadResponseException> { api().info() }
        }

    @Test fun `listWorks sends paging, search and kind parameters`() =
        runTest {
            fake.json("GET", "/api/v1/works", Json.page(1, 0, Json.work(1, "Dune")))
            val page = api().listWorks(limit = 50, offset = 100, query = "  dune  ", kind = ItemKind.Audio)
            val url = fake.requests.single().url
            assertEquals("50", url.queryParameter("limit"))
            assertEquals("100", url.queryParameter("offset"))
            assertEquals("dune", url.queryParameter("q"))
            assertEquals("audio", url.queryParameter("kind"))
            assertEquals("Dune", page.items.single().title)
        }

    @Test fun `listWorks omits empty search and no kind`() =
        runTest {
            fake.json("GET", "/api/v1/works", Json.page(0, 0))
            api().listWorks(50, 0, "  ", null)
            val url = fake.requests.single().url
            assertNull(url.queryParameter("q"))
            assertNull(url.queryParameter("kind"))
        }

    @Test fun `unknown enum values from a newer server decode instead of failing the page`() =
        runTest {
            fake.json(
                "GET",
                "/api/v1/works",
                """{"total":1,"limit":50,"offset":0,"items":[{"id":1,"title":"X","authors":[{"id":1,"name":"A","role":"illustrator"}],""" +
                    """"kinds":["cbz","epub"],"missing":false,"my_read_status":"paused"}]}""",
            )
            val work = api().listWorks(50, 0, null, null).items.single()
            assertEquals(listOf(ItemKind.Unknown, ItemKind.Epub), work.kinds)
            assertEquals(ContributorRole.Unknown, work.authors.single().role)
            assertEquals(ReadStatus.Unknown, work.myReadStatus)
        }

    @Test fun `a path prefix of the server URL is kept for api calls and covers`() =
        runTest {
            fake.json("GET", "/moreader/api/v1/works/9", workDetailJson(9))
            val api = api("/moreader/")
            assertEquals("Nine", api.work(9).title)
            assertEquals(
                fake.server.url("/moreader/api/v1/works/9/cover?size=thumb"),
                api.resolve("/api/v1/works/9/cover", mapOf("size" to "thumb")),
            )
        }

    @Test fun `continue reading decodes the list`() =
        runTest {
            fake.json(
                "GET",
                "/api/v1/continue",
                """[{"item_id":5,"work_id":2,"kind":"audio","title":"T","authors":[],"percent":41.5,"updated_at":10,"position_s":120.0,"duration_s":3600.0}]""",
            )
            val entry = api().continueReading(12).single()
            assertEquals(41.5, entry.percent, 0.0)
            assertEquals(ItemKind.Audio, entry.kind)
            assertEquals(
                "12",
                fake.requests
                    .single()
                    .url
                    .queryParameter("limit"),
            )
        }

    @Test fun `plain http to an unconfirmed host is refused before anything is sent`() =
        runTest {
            fake.start()
            val unconfirmed = TestHttp(emptyList())
            val e = expectThrows<CleartextNotAllowedException> { unconfirmed.api(fake.baseUrl).info() }
            assertTrue(e is IOException)
            assertEquals(0, fake.requests.size)
        }

    @Test fun `confirming one port does not allow another`() =
        runTest {
            fake.start()
            val other =
                fake.baseUrl
                    .newBuilder()
                    .port(fake.baseUrl.port + 1)
                    .build()
            val confirmed = TestHttp(listOf(fake.baseUrl))
            expectThrows<CleartextNotAllowedException> { confirmed.api(other).info() }
        }

    @Test fun `redirects are not followed`() =
        runTest {
            fake.on("GET", "/api/v1/info") {
                MockResponse
                    .Builder()
                    .code(302)
                    .addHeader("Location", "http://elsewhere.example/")
                    .build()
            }
            val e = expectThrows<ApiException> { api().info() }
            assertEquals(302, e.status)
        }

    private fun workDetailJson(id: Long) =
        """{"id":$id,"title":"Nine","authors":[],"items":[],"locked_fields":[],"created_at":1,"updated_at":2}"""
}
