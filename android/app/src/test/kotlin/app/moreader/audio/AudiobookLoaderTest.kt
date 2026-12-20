package app.moreader.audio

import app.moreader.data.api.FileDto
import app.moreader.support.FakeServer
import app.moreader.support.TestHttp
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AudiobookLoaderTest {
    private val fake = FakeServer()

    @After fun tearDown() = fake.stop()

    private fun file(
        id: Long,
        path: String,
        duration: Double?,
        trackNo: Long? = null,
        missing: Boolean = false,
        size: Long = 1_000_000,
    ) =
        """{"id":$id,"path":"$path","size":$size,"missing":$missing,"content_type":"audio/mpeg",""" +
            """"content_url":"/api/v1/files/$id/content"""" +
            (if (duration != null) ""","duration_s":$duration""" else "") + (if (trackNo != null) ""","track_no":$trackNo""" else "") + "}"

    private fun serve(
        files: List<String>,
        chapters: String = "[]",
        progress: String = "null",
    ): AudiobookLoader {
        fake.json(
            "GET",
            "/api/v1/items/9",
            """{"id":9,"work_id":3,"work_title":"Dune","authors":[{"id":1,"name":"Frank Herbert","role":"author"},""" +
                """{"id":2,"name":"Scott Brick","role":"narrator"}],"library_id":1,"kind":"audio","files_count":${files.size},""" +
                """"missing":false,"cover_url":"/api/v1/works/3/cover","duration_s":350.0}""",
        )
        fake.json("GET", "/api/v1/items/9/files", files.joinToString(",", "[", "]"))
        fake.json("GET", "/api/v1/items/9/chapters", chapters)
        fake.json("GET", "/api/v1/items/9/progress", progress)
        fake.start()
        return AudiobookLoader(TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl))
    }

    @Test fun `files are played in track order and the timeline is the sum of the durations`() =
        runTest {
            val loader =
                serve(
                    listOf(
                        file(12, "Dune/10 - Ten.mp3", 50.0),
                        file(11, "Dune/02 - Two.mp3", 200.0),
                        file(10, "Dune/01 - One.mp3", 100.0),
                    ),
                )
            val book = loader.load(9)
            assertEquals(listOf(10L, 11L, 12L), book.tracks.map { it.spec.fileId })
            assertEquals(350.0, book.timeline.totalS, 0.0)
            assertEquals("Dune", book.title)
            assertEquals("Frank Herbert", book.authors) // the narrator is not an author
            assertTrue(book.tracks[0].url.endsWith("/api/v1/files/10/content"))
            assertTrue(book.coverUrl!!.endsWith("/api/v1/works/3/cover?size=full"))
        }

    @Test fun `a track number wins over the file name`() =
        runTest {
            val book = serve(listOf(file(1, "a.mp3", 10.0, trackNo = 2), file(2, "b.mp3", 10.0, trackNo = 1))).load(9)
            assertEquals(listOf(2L, 1L), book.tracks.map { it.spec.fileId })
        }

    @Test fun `files that are gone from the disk are left out, and a book with none cannot play`() =
        runTest {
            val book = serve(listOf(file(1, "a.mp3", 10.0), file(2, "b.mp3", 10.0, missing = true))).load(9)
            assertEquals(listOf(1L), book.tracks.map { it.spec.fileId })
            fake.stop()
            val none = FakeServer()
            none.json(
                "GET",
                "/api/v1/items/9",
                """{"id":9,"work_id":3,"work_title":"X","authors":[],"library_id":1,"kind":"audio","files_count":1,"missing":true}""",
            )
            none.json("GET", "/api/v1/items/9/files", "[${file(1, "a.mp3", 10.0, missing = true)}]")
            none.start()
            try {
                AudiobookLoader(TestHttp(listOf(none.baseUrl)).api(none.baseUrl)).load(9)
                throw AssertionError("expected NoAudioFilesException")
            } catch (_: NoAudioFilesException) {
            } finally {
                none.stop()
            }
        }

    @Test fun `chapters come from the server, else one per file`() =
        runTest {
            val files = listOf(file(1, "a.mp3", 100.0), file(2, "b.mp3", 250.0))
            val withChapters =
                serve(
                    files,
                    chapters = """[{"position":1,"title":"Part II","start_s":120.0},{"position":0,"title":"Part I","start_s":0.0}]""",
                ).load(9)
            assertEquals(listOf("Part I", "Part II"), withChapters.chapters.map { it.title })
        }

    @Test fun `without a chapter list each file is a chapter`() =
        runTest {
            val book = serve(listOf(file(1, "01 One.mp3", 100.0), file(2, "02 Two.mp3", 250.0))).load(9)
            assertEquals(listOf("01 One", "02 Two"), book.chapters.map { it.title })
            assertEquals(listOf(0.0, 100.0), book.chapters.map { it.startS })
        }

    @Test fun `the saved position is read and resumes the timeline`() =
        runTest {
            val progress =
                """{"item_id":9,"locator":{"file_id":2,"position_s":150.0,"offset_s":50.0},"percent":42.0,"updated_at":10,"changed_at":11,"position_s":150.0}"""
            val book = serve(listOf(file(1, "a.mp3", 100.0), file(2, "b.mp3", 250.0)), progress = progress).load(9)
            assertEquals(SavedPosition(150.0, 42.0), book.saved)
            assertEquals(150.0, book.timeline.resumePosition(book.saved), 0.0)
        }

    @Test fun `no saved position starts at the beginning`() =
        runTest {
            val book = serve(listOf(file(1, "a.mp3", 100.0))).load(9)
            assertNull(book.saved)
            assertEquals(0.0, book.timeline.resumePosition(book.saved), 0.0)
        }

    @Test fun `chapters and progress are optional - the book still loads when they fail`() =
        runTest {
            fake.json(
                "GET",
                "/api/v1/items/9",
                """{"id":9,"work_id":3,"work_title":"Dune","authors":[],"library_id":1,"kind":"audio","files_count":1,"missing":false}""",
            )
            fake.json("GET", "/api/v1/items/9/files", "[${file(1, "a.mp3", 100.0)}]")
            fake.json("GET", "/api/v1/items/9/chapters", """{"error":"boom","message":"x"}""", 500)
            fake.json("GET", "/api/v1/items/9/progress", """{"error":"boom","message":"x"}""", 500)
            fake.start()
            val book = AudiobookLoader(TestHttp(listOf(fake.baseUrl)).api(fake.baseUrl)).load(9)
            assertEquals(1, book.chapters.size)
            assertNull(book.saved)
        }

    @Test fun `a file without a length gets an estimate from its size, a one-file book trusts the item total`() =
        runTest {
            val estimated = serve(listOf(file(1, "a.mp3", null, size = 12_000_000))).load(9)
            // one file without a length: the item says 350 s
            assertEquals(350.0, estimated.timeline.totalS, 0.0)
            assertEquals(1000.0, AudiobookLoader.estimateSeconds(12_000_000), 0.0)
        }

    @Test fun `natural order compares numbers as numbers`() {
        fun f(path: String) = FileDto(1, path, 1, false, "audio/mpeg", "/x")
        val sorted = AudiobookLoader.sortTracks(listOf(f("d/10.mp3"), f("d/2.mp3"), f("d/1.mp3"), f("d/02a.mp3")))
        assertEquals(listOf("d/1.mp3", "d/2.mp3", "d/02a.mp3", "d/10.mp3"), sorted.map { it.path })
    }
}
