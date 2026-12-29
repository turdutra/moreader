package app.moreader.reader

import app.moreader.data.api.ApiException
import app.moreader.data.model.ItemKind
import app.moreader.data.net.AuthState
import app.moreader.data.repo.BookCache
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.NoReadableFileException
import app.moreader.data.repo.SaveOutcome
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.support.expectThrows
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import mockwebserver3.MockResponse
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.IOException

class BookRepositoryTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private var unauthorized = 0
    private var now = 1_800_000_000L

    private val book = ByteArray(300_000) { (it * 31).toByte() }

    @After fun tearDown() = fake.stop()

    private fun repo(max: Int = 6): BookRepository {
        fake.start()
        val http = TestHttp(listOf(fake.baseUrl))
        http.auth.credentials = AuthState.Credentials(fake.baseUrl, "tok-123")
        return BookRepository(http.api(fake.baseUrl), folder.newFolder("books"), { unauthorized++ }, clock = { now }, maxCachedBooks = max)
    }

    private fun files(
        itemId: Long,
        fileId: Long,
        path: String = "Dune/Dune.epub",
        size: Int = book.size,
        missing: Boolean = false,
    ) = fake.json(
        "GET",
        "/api/v1/items/$itemId/files",
        """[{"id":$fileId,"path":"$path","size":$size,"missing":$missing,"content_type":"application/epub+zip","content_url":"/api/v1/files/$fileId/content"}]""",
    )

    private fun content(
        fileId: Long,
        etag: String? = "\"e1\"",
        bytes: ByteArray = book,
    ) = fake.on("GET", "/api/v1/files/$fileId/content") { request ->
        if (etag != null && request.headers["If-None-Match"] == etag) {
            MockResponse
                .Builder()
                .code(304)
                .addHeader("ETag", etag)
                .build()
        } else {
            MockResponse
                .Builder()
                .code(200)
                .apply { if (etag != null) addHeader("ETag", etag) }
                .body(Buffer().write(bytes))
                .build()
        }
    }

    @Test fun `a book that arrives after the sign-out is not kept for the next user`() =
        runBlocking {
            fake.start()
            var signedIn = true
            val dir = folder.newFolder("books")
            val repo = BookRepository(TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl), dir, {}, signedIn = { signedIn })
            files(5, 11)
            content(11)
            expectThrows<IOException> { repo.prepare(5, ItemKind.Epub) { _, _ -> signedIn = false } }
            assertEquals(emptyList<String>(), dir.list()!!.toList())
        }

    @Test fun `a cached copy that is empty is none, and a damaged ETag is not sent`() =
        runBlocking {
            val repo = repo()
            files(5, 11)
            content(11)
            val local = repo.prepare(5, ItemKind.Epub)
            // What a phone that lost its power can leave.
            java.io.File(local.file.path + ".etag").writeBytes(ByteArray(12))
            repo.revalidate(5, ItemKind.Epub)
            assertArrayEquals(book, repo.prepare(5, ItemKind.Epub).file.readBytes())

            local.file.writeBytes(ByteArray(0))
            assertNull(repo.onDevice(5, ItemKind.Epub))
            assertArrayEquals("fetched again", book, repo.prepare(5, ItemKind.Epub).file.readBytes())
        }

    @Test fun `downloads the book with the app's token into the cache`() =
        runBlocking {
            val repo = repo()
            files(5, 11)
            content(11)
            val progress = mutableListOf<Long>()
            val local = repo.prepare(5, ItemKind.Epub) { bytes, _ -> progress += bytes }
            assertEquals(BookFormat.Epub, local.format)
            assertEquals("Dune.epub", local.sourceName)
            assertArrayEquals(book, local.file.readBytes())
            assertTrue(local.file.path, local.file.name.startsWith("5-11-") && local.file.name.endsWith(".epub"))
            // every request carried the bearer token: the bytes came over the authenticated client
            val content = fake.requests.first { it.url.encodedPath.endsWith("/content") }
            assertEquals("Bearer tok-123", content.headers["Authorization"])
            assertEquals(book.size.toLong(), progress.last())
            assertTrue(
                local.file.parentFile!!
                    .listFiles()!!
                    .none { it.name.endsWith(".part") },
            )
        }

    @Test fun `a second open asks the server with the etag and keeps the copy on 304`() =
        runBlocking {
            val repo = repo()
            files(5, 11)
            content(11)
            repo.prepare(5, ItemKind.Epub)
            val again = repo.prepare(5, ItemKind.Epub)
            assertArrayEquals(book, again.file.readBytes())
            val downloads = fake.requests.filter { it.url.encodedPath.endsWith("/content") }
            assertEquals(2, downloads.size)
            assertNull(downloads[0].headers["If-None-Match"])
            assertEquals("\"e1\"", downloads[1].headers["If-None-Match"])
        }

    @Test fun `a changed file is downloaded again`() =
        runBlocking {
            val repo = repo()
            files(5, 11)
            content(11, etag = "\"e1\"")
            repo.prepare(5, ItemKind.Epub)
            val changed = ByteArray(book.size) { 7 }
            content(11, etag = "\"e2\"", bytes = changed)
            val local = repo.prepare(5, ItemKind.Epub)
            assertArrayEquals(changed, local.file.readBytes())
        }

    @Test fun `with the server gone an earlier copy still opens`() =
        runBlocking {
            val repo = repo()
            files(5, 11)
            content(11)
            val first = repo.prepare(5, ItemKind.Epub)
            fake.stop()
            val offline = repo.prepare(5, ItemKind.Epub)
            assertEquals(first.file, offline.file)
            assertEquals("book.epub", offline.sourceName)
            // a book never opened before cannot
            expectThrows<IOException> { repo.prepare(6, ItemKind.Epub) }
            Unit
        }

    @Test fun `after the books cache is cleared at sign-out even the offline fallback has nothing`() =
        runBlocking {
            val cacheDir = folder.newFolder("cache")
            fake.start()
            val http = TestHttp(listOf(fake.baseUrl))
            http.auth.credentials = AuthState.Credentials(fake.baseUrl, "tok-123")
            val repo = BookRepository(http.api(fake.baseUrl), BookCache.dirFor(cacheDir, 1), {}, clock = { now })
            files(5, 11)
            content(11)
            repo.prepare(5, ItemKind.Epub)
            assertTrue(BookCache.root(cacheDir).walk().any { it.isFile })

            BookCache.clear(cacheDir)

            assertTrue("no file is left under cacheDir/books", BookCache.root(cacheDir).walk().none { it.isFile })
            fake.stop()
            // user B on the same server id, server unreachable: A's book is not served
            expectThrows<IOException> { repo.prepare(5, ItemKind.Epub) }
            Unit
        }

    @Test fun `a book with no file on disk is reported as such`() =
        runBlocking {
            val repo = repo()
            files(5, 11, missing = true)
            expectThrows<NoReadableFileException> { repo.prepare(5, ItemKind.Epub) }
            Unit
        }

    @Test fun `audio is not a book`() =
        runBlocking {
            val repo = repo()
            expectThrows<IOException> { repo.prepare(5, ItemKind.Audio) }
            Unit
        }

    @Test fun `the cache keeps the most recent books only`() =
        runBlocking {
            val repo = repo(max = 2)
            for (i in 1L..3L) {
                files(i, 10 + i, path = "b$i.epub")
                content(10 + i, etag = null)
                repo.prepare(i, ItemKind.Epub)
                Thread.sleep(20) // distinct modification times
            }
            val cached = folder.root
                .resolve("books")
                .listFiles()!!
                .map { it.name }
                .sorted()
            assertEquals(2, cached.size)
            assertTrue(cached.toString(), cached.none { it.startsWith("1-") })
        }

    @Test fun `the saved position is read, unless it belongs to another kind of book`() =
        runBlocking {
            val repo = repo()
            fake.json(
                "GET",
                "/api/v1/items/5/progress",
                """{"item_id":5,"locator":{"href":"OEBPS/ch2.xhtml","type":"application/xhtml+xml","locations":{"progression":0.25,"totalProgression":0.4,"cfi":"epubcfi(/6/4)"}},"percent":40.0,"updated_at":10,"changed_at":11}""",
            )
            fake.json("GET", "/api/v1/items/6/progress", "null")
            fake.json(
                "GET",
                "/api/v1/items/7/progress",
                """{"item_id":7,"locator":{"href":"pdf","locations":{"position":3}},"percent":30.0,"updated_at":10,"changed_at":11}""",
            )
            assertEquals(
                BookPosition("OEBPS/ch2.xhtml", "application/xhtml+xml", progression = 0.25, totalProgression = 0.4, cfi = "epubcfi(/6/4)"),
                repo.position(5, BookFormat.Epub),
            )
            assertNull(repo.position(6, BookFormat.Epub))
            assertNull(repo.position(7, BookFormat.Epub)) // a PDF locator is no place in an EPUB
            assertEquals(3, repo.position(7, BookFormat.Pdf)!!.position)
            assertEquals(40.0, repo.percent(5)!!, 0.0)
            assertNull(repo.percent(6))
        }

    @Test fun `saving sends the locator, the percent and the time`() =
        runBlocking {
            val repo = repo()
            fake.json(
                "PUT",
                "/api/v1/items/5/progress",
                """{"item_id":5,"locator":{"href":"a"},"percent":40.0,"updated_at":$now,"changed_at":$now}""",
            )
            val outcome = repo.save(5, BookPosition("OEBPS/ch2.xhtml", BookPosition.EPUB_TYPE, "Chapter 2", 0.25, 0.4))
            assertEquals(SaveOutcome.Saved, outcome)
            val request = fake.requests.single { it.method == "PUT" }
            assertEquals("Bearer tok-123", request.headers["Authorization"])
            val body = Json.parseToJsonElement(request.body!!.utf8()).jsonObject
            assertEquals("40.0", body["percent"]!!.jsonPrimitive.content)
            assertEquals(now.toString(), body["updated_at"]!!.jsonPrimitive.content)
            assertEquals("OEBPS/ch2.xhtml", body["locator"]!!.jsonObject["href"]!!.jsonPrimitive.content)
        }

    @Test fun `a newer position on the server comes back as an offer, with the time to beat`() =
        runBlocking {
            val repo = repo()
            fake.json(
                "PUT",
                "/api/v1/items/5/progress",
                """{"error":"stale_progress","message":"The stored position is newer.","current":{"item_id":5,"locator":{"href":"OEBPS/ch3.xhtml","locations":{"progression":0.5,"totalProgression":0.7}},"percent":70.0,"updated_at":${now + 50},"changed_at":${now + 51},"device_id":3}}""",
                code = 409,
            )
            val outcome = repo.save(5, BookPosition("OEBPS/ch1.xhtml", progression = 0.1, totalProgression = 0.1)) as SaveOutcome.Newer
            assertEquals(70.0, outcome.current.percent, 0.0)
            assertEquals(3L, outcome.current.deviceId)
            // ... and a write dated "not before" that time says so
            repo.save(5, BookPosition("OEBPS/ch1.xhtml", totalProgression = 0.1), notBefore = now + 50)
            val second = Json
                .parseToJsonElement(
                    fake.requests
                        .last { it.method == "PUT" }
                        .body!!
                        .utf8(),
                ).jsonObject
            assertEquals((now + 50).toString(), second["updated_at"]!!.jsonPrimitive.content)
        }

    @Test fun `a failing save is reported, not thrown, and a bad session is announced`() =
        runBlocking {
            val repo = repo()
            fake.json("PUT", "/api/v1/items/5/progress", """{"error":"unauthorized","message":"Sign in."}""", code = 401)
            val failed = repo.save(5, BookPosition("a", totalProgression = 0.1))
            assertTrue(failed is SaveOutcome.Failed && failed.error is ApiException)
            assertEquals(1, unauthorized)
            fake.json("PUT", "/api/v1/items/5/progress", """{"error":"boom","message":"no"}""", code = 500)
            assertTrue(repo.save(5, BookPosition("a", totalProgression = 0.1)) is SaveOutcome.Failed)
            assertEquals(1, unauthorized)
        }

    @Test fun `the device that wrote a position is looked up by id`() =
        runBlocking {
            val repo = repo()
            fake.json(
                "GET",
                "/api/v1/auth/devices",
                """[{"id":3,"name":"Kobo","created_at":1,"last_seen":2,"current":false},{"id":4,"name":"Pixel","created_at":1,"last_seen":2,"current":true}]""",
            )
            assertEquals("Kobo", repo.deviceName(3))
            assertNull(repo.deviceName(99))
            assertNull(repo.deviceName(null))
            fake.json("GET", "/api/v1/auth/devices", "{}", code = 500)
            assertNull(repo.deviceName(3))
        }

    @Test fun `two callers preparing one book take turns, and the cached file is whole`() =
        runBlocking {
            val repo = repo()
            files(5, 11)
            val atOnce = java.util.concurrent.atomic
                .AtomicInteger()
            val most = java.util.concurrent.atomic
                .AtomicInteger()
            fake.on("GET", "/api/v1/files/11/content") {
                most.accumulateAndGet(atOnce.incrementAndGet()) { a, b -> maxOf(a, b) }
                Thread.sleep(150)
                atOnce.decrementAndGet()
                MockResponse
                    .Builder()
                    .code(200)
                    .body(Buffer().write(book))
                    .build()
            }
            assertNull(repo.localCopy(5, ItemKind.Epub))
            val both =
                listOf(
                    async(Dispatchers.Default) { repo.prepare(5, ItemKind.Epub) },
                    async(Dispatchers.Default) { repo.prepare(5, ItemKind.Epub) },
                ).awaitAll()
            assertEquals(1, most.get())
            both.forEach { assertArrayEquals(book, it.file.readBytes()) }
            // What is on the phone is found without asking the server.
            val asked = fake.requests.size
            assertArrayEquals(book, repo.localCopy(5, ItemKind.Epub)!!.file.readBytes())
            assertEquals(asked, fake.requests.size)
        }
}
