package app.moreader.sync

import app.moreader.data.api.ApiJson
import app.moreader.data.sync.AnnotationRepository
import app.moreader.data.sync.Mark
import app.moreader.data.sync.MarkRefusal
import app.moreader.data.sync.MarkResult
import app.moreader.support.AccountFixture
import app.moreader.support.FakeServer
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** Highlights and bookmarks offline first (ADR 0020): Room, the outbox against a scripted server, and the sync back. */
@RunWith(RobolectricTestRunner::class)
class AnnotationRepositoryTest {
    @get:Rule val folder = TemporaryFolder()
    private val fake = FakeServer()
    private lateinit var a: AccountFixture
    private lateinit var marks: AnnotationRepository
    private var ids = 0

    @Before fun setUp() {
        fake.start()
        a = AccountFixture(fake, folder.newFolder("files"))
        marks = AnnotationRepository(a.db.personal(), a.writer, { a.seconds }, newId = { "00000000-0000-0000-0000-00000000000${++ids}" })
    }

    @After fun tearDown() {
        a.close()
        fake.stop()
    }

    private fun locator(text: String = "kicked the bucket") =
        ApiJson.parseToJsonElement(
            """{"href":"OEBPS/ch1.xhtml","locations":{"totalProgression":0.2},"text":{"before":"he ","highlight":"$text","after":"."}}""",
        ) as JsonObject

    private fun answer(
        id: String,
        kind: String = "highlight",
        updatedAt: Long = a.seconds,
        color: String = "yellow",
        note: String? = null,
    ) = """{"id":"$id","item_id":5,"kind":"$kind","locator":${locator()},"color":"$color",""" +
        (if (note != null) "\"note\":\"$note\"," else "") +
        """"created_at":1,"updated_at":$updatedAt}"""

    private fun sent() = fake.requests.map { "${it.method} ${it.url.encodedPath} ${it.body?.utf8().orEmpty()}" }

    private val id1 = "00000000-0000-0000-0000-000000000001"

    @Test fun `a highlight is there at once and goes out with its id, then edits and deletes`() =
        runBlocking {
            val made = marks.highlight(5, locator(), "green", "  an idiom  ")
            assertEquals(MarkResult.Added(id1), made)
            val shown = marks.observe(5).first().single()
            assertEquals("green", shown.color)
            assertEquals("an idiom", shown.note)
            assertTrue(shown.isHighlight)

            fake.on("POST", "/api/v1/items/5/annotations") { FakeServer.jsonResponse(answer(id1, color = "green", note = "an idiom"), 201) }
            assertEquals(1, a.drain().sent)
            val post = sent().single()
            assertTrue(post, post.startsWith("POST /api/v1/items/5/annotations "))
            val body = ApiJson.parseToJsonElement(post.substringAfter("annotations ")).jsonObject
            assertEquals(id1, body["id"]!!.jsonPrimitive.content)
            assertEquals("highlight", body["kind"]!!.jsonPrimitive.content)
            assertEquals("green", body["color"]!!.jsonPrimitive.content)
            assertEquals(
                "kicked the bucket",
                body["locator"]!!
                    .jsonObject["text"]!!
                    .jsonObject["highlight"]!!
                    .jsonPrimitive.content,
            )

            a.seconds += 10
            marks.edit(id1, "blue", "")
            fake.on("PATCH", "/api/v1/annotations/$id1") { FakeServer.jsonResponse(answer(id1, color = "blue")) }
            assertEquals(1, a.drain().sent)
            assertEquals("PATCH /api/v1/annotations/$id1 {\"color\":\"blue\",\"note\":null}", sent().last())

            a.seconds += 10
            marks.remove(id1)
            assertTrue(marks.observe(5).first().isEmpty())
            fake.on("DELETE", "/api/v1/annotations/$id1") { FakeServer.jsonResponse("", 204) }
            assertEquals(1, a.drain().sent)
            assertEquals("DELETE /api/v1/annotations/$id1 ", sent().last())
        }

    @Test fun `bookmarks of an ebook and of an audiobook`() =
        runBlocking {
            marks.bookmark(5, locator())
            marks.audioBookmark(9, 75.5, fileId = 3, note = "here")
            val audio = marks.observe(9).first().single()
            assertEquals(Mark.KIND_BOOKMARK, audio.kind)
            assertEquals(75.5, audio.audioSeconds!!, 0.0)
            assertEquals(3L, audio.audioFileId)
            assertNull(
                marks
                    .observe(5)
                    .first()
                    .single()
                    .audioSeconds,
            )

            fake.on("POST", "/api/v1/items/5/annotations") { FakeServer.jsonResponse(answer(id1, "bookmark"), 201) }
            fake.on("POST", "/api/v1/items/9/annotations") {
                FakeServer.jsonResponse(
                    """{"id":"00000000-0000-0000-0000-000000000002","item_id":9,"kind":"bookmark",""" +
                        """"locator":{"type":"audio","position_s":75.5,"file_id":3},"note":"here","created_at":1,"updated_at":2}""",
                    201,
                )
            }
            assertEquals(2, a.drain().sent)
            assertTrue(sent().last().contains("\"locator\":{\"type\":\"audio\",\"position_s\":75.5,\"file_id\":3}"))
        }

    @Test fun `what the server would refuse is refused here, long notes are cut`() =
        runBlocking {
            val tooLong = marks.highlight(5, locator("é".repeat(2_049)), "yellow")
            assertEquals(MarkResult.Refused(MarkRefusal.TextTooLong), tooLong)
            assertEquals(MarkResult.Refused(MarkRefusal.LocatorTooLarge), marks.bookmark(5, locator("x".repeat(20_000))))
            assertEquals(0, a.db.outbox().countAll())
            marks.highlight(5, locator(), "yellow", "😀".repeat(5_000))
            val note = marks.list(5).single().note!!
            assertEquals(AnnotationRepository.MAX_NOTE_BYTES, note.toByteArray().size)
            assertTrue("no half character", note.length % 2 == 0)
        }

    @Test fun `a create the server refuses for good is taken back`() =
        runBlocking {
            marks.highlight(5, locator(), "yellow")
            fake.json("POST", "/api/v1/items/5/annotations", """{"error":"invalid_request","message":"no"}""", 400)
            assertEquals(1, a.drain().dropped)
            assertTrue(marks.list(5).isEmpty())
        }

    @Test fun `marks of other devices arrive with the changes feed and tombstones remove them`() =
        runBlocking {
            var deleted = false
            var updated = 100L
            fake.on("GET", "/api/v1/me/changes") {
                FakeServer.jsonResponse(
                    """{"server_time":$updated,"reviews":[],"reads":[],"collections":[],"collection_works":[],"hidden_works":[],""" +
                        """"annotations":[${answer("web-made-1", updatedAt = updated).dropLast(1)},"deleted":$deleted}]}""",
                )
            }
            fake.json("GET", "/api/v1/progress", """{"server_time":1,"progress":[]}""")

            a.sync.sync()
            assertEquals("web-made-1", marks.list(5).single().id)

            // Changed here and not sent yet: an older row from the server does not undo it.
            marks.edit("web-made-1", "pink", null)
            assertEquals("pink", marks.list(5).single().color)
            fake.json("PATCH", "/api/v1/annotations/web-made-1", """{"error":"server","message":"later"}""", 503)
            a.sync.sync()
            assertEquals("pink", marks.list(5).single().color)

            updated = a.seconds + 100
            deleted = true
            a.sync.sync()
            assertTrue(marks.list(5).isEmpty())
        }
}
