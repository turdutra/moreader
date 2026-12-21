package app.moreader.export

import app.moreader.data.api.ApiException
import app.moreader.data.export.AnnotationExporter
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import app.moreader.support.expectThrows
import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

/** The Markdown export: what was marked offline goes first, then the file is downloaded through the app's client. */
class AnnotationExporterTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private val order = mutableListOf<String>()

    @Before fun setUp() {
        fake.start()
        fake.on("GET", "/api/v1/items/5") {
            order += "item"
            FakeServer.jsonResponse(
                """{"id":5,"work_id":2,"library_id":1,"kind":"epub","files_count":1,"missing":false,"added_at":1,""" +
                    """"work_title":"Dune: Part/One?","authors":[]}""",
            )
        }
    }

    @After fun tearDown() = fake.stop()

    private fun exporter(cache: File) =
        AnnotationExporter(TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl), cache) { order += "flush" }

    @Test fun `the export is flushed for, downloaded and named after the book`() =
        runBlocking {
            val cache = folder.newFolder("cache")
            val old = File(AnnotationExporter.dir(cache).apply { mkdirs() }, "old.md").apply { writeText("old") }
            fake.on("GET", "/api/v1/works/2/annotations/export.md") {
                MockResponse
                    .Builder()
                    .addHeader("Content-Type", "text/markdown; charset=utf-8")
                    .body("# Dune\n\n> fear is the mind-killer\n")
                    .build()
            }
            val file = exporter(cache).export(5)
            assertEquals("Dune Part One - notes.md", file.name)
            assertEquals("# Dune\n\n> fear is the mind-killer\n", file.readText())
            assertEquals(AnnotationExporter.dir(cache), file.parentFile)
            assertEquals(listOf("flush", "item"), order)
            assertFalse("only the latest export is kept", old.exists())
        }

    @Test fun `a refused export leaves no file`() =
        runBlocking {
            val cache = folder.newFolder("cache")
            expectThrows<ApiException> { exporter(cache).export(5) }
            assertTrue(
                AnnotationExporter
                    .dir(cache)
                    .listFiles()
                    .orEmpty()
                    .isEmpty(),
            )
        }

    @Test fun `a title is never a path`() {
        assertEquals("etc passwd - notes.md", AnnotationExporter.fileName("../../etc/passwd"))
        assertEquals("book - notes.md", AnnotationExporter.fileName("///"))
        assertTrue(AnnotationExporter.fileName("x".repeat(500)).length < 100)
    }
}
