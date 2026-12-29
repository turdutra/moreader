package app.moreader.support

import mockwebserver3.MockResponse
import mockwebserver3.RecordedRequest
import mockwebserver3.SocketEffect
import okio.Buffer

/**
 * Ebooks on a [FakeServer]: work `n` has the EPUB item `100 + n` with the one file `200 + n`, of [SIZE] bytes. File
 * answers honour `Range` and `If-None-Match`, and can be made to break off part way.
 */
class FakeBooks(
    private val fake: FakeServer,
) {
    fun bytes(work: Long) = ByteArray(SIZE) { (it * 7 + work).toByte() }

    fun item(work: Long) = 100 + work

    fun filePath(work: Long) = "/api/v1/files/${200 + work}/content"

    fun add(vararg works: Long) {
        for (w in works) {
            fake.json(
                "GET",
                "/api/v1/works/$w",
                """{"id":$w,"title":"Work $w","authors":[],"items":[{"id":${item(w)},"library_id":1,"kind":"epub",""" +
                    """"files_count":1,"missing":false,"added_at":1}],"locked_fields":[],"created_at":1,"updated_at":2}""",
            )
            fake.json(
                "GET",
                "/api/v1/items/${item(w)}",
                """{"id":${item(w)},"work_id":$w,"work_title":"Work $w","authors":[],"library_id":1,"kind":"epub",""" +
                    """"files_count":1,"missing":false}""",
            )
            fake.json(
                "GET",
                "/api/v1/items/${item(w)}/files",
                """[{"id":${200 + w},"path":"b$w.epub","size":$SIZE,"missing":false,"content_type":"application/epub+zip",""" +
                    """"content_url":"${filePath(w)}"}]""",
            )
            serve(w)
        }
    }

    /**
     * Serves the file of [work] from here on. With [cutAfter] the answer announces the whole rest, sends that many
     * bytes and drops the connection. [before] runs on the server's thread before the answer.
     */
    fun serve(
        work: Long,
        cutAfter: Int? = null,
        before: (RecordedRequest) -> Unit = {},
    ) {
        val data = bytes(work)
        fake.on("GET", filePath(work)) { request ->
            before(request)
            // `bytes=5-` (the rest of a download) or `bytes=0-0` (only whether the file changed).
            val range = request.headers["Range"]?.removePrefix("bytes=")
            val from = range?.substringBefore('-')?.toInt()
            val end = range?.substringAfter('-')?.toIntOrNull() ?: (data.size - 1)
            val builder = MockResponse.Builder().addHeader("ETag", "\"e$work\"")
            if (request.headers["If-None-Match"] == "\"e$work\"") return@on builder.code(304).build()
            builder.code(if (from == null) 200 else 206)
            if (from != null) builder.addHeader("Content-Range", "bytes $from-$end/${data.size}")
            val start = from ?: 0
            if (cutAfter == null) {
                builder.body(Buffer().write(data, start, end - start + 1))
            } else {
                builder.body(Buffer().write(data, start, cutAfter))
                builder.setHeader("Content-Length", (data.size - start).toString())
                builder.onResponseBody(SocketEffect.CloseSocket())
            }
            builder.build()
        }
    }

    fun fileRequests(work: Long) = fake.requests.filter { it.url.encodedPath == filePath(work) }

    companion object {
        const val SIZE = 200_000
    }
}
