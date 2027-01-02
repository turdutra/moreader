package app.moreader.api

import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.library.LibraryFilter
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
import okhttp3.ResponseBody.Companion.asResponseBody
import okio.Buffer
import okio.ForwardingSource
import okio.buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException
import java.util.concurrent.CopyOnWriteArraySet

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

    @Test fun `an answer is read on another thread than the caller's`() =
        runTest {
            fake.json("GET", "/api/v1/info", """{"name":"Shelf","version":"1.2.3","setup_required":true}""")
            fake.json("GET", "/api/v1/auth/me", """{"error":"unauthorized","message":"no"}""", 401)
            val base = api().baseUrl
            val readers = CopyOnWriteArraySet<Thread>()
            val watched =
                http.client
                    .newBuilder()
                    .addInterceptor { chain ->
                        val response = chain.proceed(chain.request())
                        val body = response.body
                        val source =
                            object : ForwardingSource(body.source()) {
                                override fun read(
                                    sink: Buffer,
                                    byteCount: Long,
                                ): Long {
                                    readers += Thread.currentThread()
                                    return super.read(sink, byteCount)
                                }
                            }
                        response.newBuilder().body(source.buffer().asResponseBody(body.contentType(), body.contentLength())).build()
                    }.build()
            val api = MoreaderApi(base, watched)
            assertEquals("Shelf", api.info().name)
            expectThrows<ApiException> { api.me() }
            assertTrue(readers.isNotEmpty())
            assertFalse("the main thread must not wait for the network or parse", Thread.currentThread() in readers)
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
            val page = api().listWorks(
                limit = 50,
                offset = 100,
                query = "  dune  ",
                filter = LibraryFilter(formats = setOf(ItemKind.Audio)).serverFilter(),
            )
            val url = fake.requests.single().url
            assertEquals("50", url.queryParameter("limit"))
            assertEquals("100", url.queryParameter("offset"))
            assertEquals("dune", url.queryParameter("q"))
            assertEquals("""{"all":[{"any":[{"kind":"audio"}]}]}""", url.queryParameter("filter"))
            assertEquals("Dune", page.items.single().title)
        }

    @Test fun `listWorks omits empty search and no kind`() =
        runTest {
            fake.json("GET", "/api/v1/works", Json.page(0, 0))
            api().listWorks(50, 0, "  ", null)
            val url = fake.requests.single().url
            assertNull(url.queryParameter("q"))
            assertNull(url.queryParameter("filter"))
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

    // ---- audio, progress and series (6b-2) ----

    @Test fun `progress is null when nothing was saved yet`() =
        runTest {
            fake.json("GET", "/api/v1/items/5/progress", "null")
            assertNull(api().progress(5))
        }

    @Test fun `a stored position comes back as saved`() =
        runTest {
            fake.json(
                "PUT",
                "/api/v1/items/5/progress",
                """{"item_id":5,"locator":{"type":"comic","page":3,"pages":10},"percent":30.0,"updated_at":9,"changed_at":10}""",
            )
            val result = api().putProgress(
                5,
                app.moreader.audio.ProgressBodies
                    .comic(3, 10, 9),
            )
            assertTrue(result is app.moreader.data.api.PutProgressResult.Saved)
            val sent = fake.requests.single()
            assertEquals("PUT", sent.method)
            assertEquals(
                """{"locator":{"type":"comic","page":3,"pages":10},"percent":30.0,"updated_at":9}""",
                sent.body!!.utf8(),
            )
        }

    @Test fun `409 on a progress PUT is the server's newer position, not an error`() =
        runTest {
            fake.json(
                "PUT",
                "/api/v1/items/5/progress",
                """{"error":"stale_progress","message":"newer","current":{"item_id":5,"locator":{"type":"comic","page":8,"pages":10},""" +
                    """"percent":80.0,"updated_at":99,"changed_at":100}}""",
                409,
            )
            val result = api().putProgress(
                5,
                app.moreader.audio.ProgressBodies
                    .comic(3, 10, 9),
            )
            val stale = result as app.moreader.data.api.PutProgressResult.Stale
            assertEquals(80.0, stale.current.percent, 0.0)
            assertEquals(99L, stale.current.updatedAt)
        }

    @Test fun `other errors of the progress PUT stay errors`() =
        runTest {
            fake.json("PUT", "/api/v1/items/5/progress", """{"error":"bad_request","message":"page past the end"}""", 400)
            val e = expectThrows<ApiException> {
                api().putProgress(
                    5,
                    app.moreader.audio.ProgressBodies
                        .comic(30, 10, 9),
                )
            }
            assertEquals(400, e.status)
        }

    @Test fun `a listening chunk is posted with its client id`() =
        runTest {
            fake.json("POST", "/api/v1/items/5/listening", """{"id":1,"item_id":5,"seconds":60,"started_at":100}""", 201)
            api().addListening(
                5,
                app.moreader.data.api
                    .ListeningRequestDto(60, "uuid-1", 100),
            )
            assertEquals(
                """{"seconds":60,"client_id":"uuid-1","started_at":100}""",
                fake.requests
                    .single()
                    .body!!
                    .utf8(),
            )
        }

    @Test fun `series are listed with search and paging`() =
        runTest {
            fake.json(
                "GET",
                "/api/v1/series",
                """{"total":2,"limit":50,"offset":0,"items":[""" +
                    """{"id":1,"name":"Akira","work_count":6,"finished_count":2,"cover_url":"/api/v1/works/9/cover"},""" +
                    """{"id":2,"name":"Berserk","work_count":40,"finished_count":0}]}""",
            )
            val page = api().series(limit = 50, offset = 0, query = " ber ")
            assertEquals(2, page.items.size)
            assertEquals("Akira", page.items[0].name)
            assertEquals(2L, page.items[0].finishedCount)
            val url = fake.requests.single().url
            assertEquals("ber", url.queryParameter("q"))
            assertEquals("50", url.queryParameter("limit"))
        }

    @Test fun `a series detail has its works in server order with the progress of each`() =
        runTest {
            fake.json(
                "GET",
                "/api/v1/series/7",
                """{"id":7,"name":"Akira","work_count":2,"finished_count":1,"authors":[{"id":1,"name":"Otomo","role":"author"}],""" +
                    """"genres":["Sci-Fi"],"tags":["cyberpunk"],"reading_direction":"rtl","age_rating":"Mature","works":[""" +
                    """{"id":1,"title":"Akira v1","kinds":["comic"],"missing":false,"item_id":11,"volume_number":1.0,""" +
                    """"progress_percent":100.0,"my_read_status":"finished"},""" +
                    """{"id":2,"title":"Akira v2","kinds":["comic","mobi"],"missing":false,"item_id":21,"volume_number":2.0}]}""",
            )
            val d = api().seriesDetail(7)
            assertEquals(listOf(1L, 2L), d.works.map { it.id })
            assertEquals(app.moreader.data.model.ReadingDirection.Rtl, d.readingDirection)
            assertEquals(listOf(ItemKind.Comic, ItemKind.Mobi), d.works[1].kinds)
            assertEquals(100.0, d.works[0].progressPercent!!, 0.0)
            assertNull(d.works[1].progressPercent)
        }

    @Test fun `new item kinds and reading directions are known, unknown ones decode to unknown`() =
        runTest {
            fake.json(
                "GET",
                "/api/v1/works/1",
                """{"id":1,"title":"T","authors":[],"items":[""" +
                    """{"id":1,"library_id":1,"kind":"fb2","files_count":1,"missing":false,"added_at":1},""" +
                    """{"id":2,"library_id":1,"kind":"holographic","files_count":1,"missing":false,"added_at":1}],"locked_fields":[],""" +
                    """"created_at":1,"updated_at":1,"genres":["Fantasy"],"tags":[],"reading_direction":"sideways","volume_number":2.0,"chapter_number":10.0}""",
            )
            val w = api().work(1)
            assertEquals(listOf(ItemKind.Fb2, ItemKind.Unknown), w.items.map { it.kind })
            assertEquals(app.moreader.data.model.ReadingDirection.Unknown, w.readingDirection)
            assertEquals(2.0, w.volumeNumber!!, 0.0)
            assertEquals(listOf("Fantasy"), w.genres)
        }

    @Test fun `a file URL is under the server address`() {
        val api = api()
        assertEquals(fake.baseUrl.toString() + "api/v1/files/8/content", api.fileUrl(8).toString())
    }

    @Test fun `an answer without an end is refused before it fills the memory`() =
        runTest {
            val api = MoreaderApi(api().baseUrl, http.client, maxAnswerBytes = 1_000)
            fake.json("GET", "/api/v1/items/1/chapters", "[" + " ".repeat(900) + "]")
            assertEquals(emptyList<Any>(), api.chapters(1))
            fake.json("GET", "/api/v1/items/1/chapters", "[" + " ".repeat(1_000) + "]")
            assertTrue(runCatching { api.chapters(1) }.exceptionOrNull() is BadResponseException)
        }
}
