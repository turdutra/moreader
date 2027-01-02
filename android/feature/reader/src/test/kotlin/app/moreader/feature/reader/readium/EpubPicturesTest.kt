package app.moreader.feature.reader.readium

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.readium.r2.shared.util.AbsoluteUrl
import org.readium.r2.shared.util.Try
import org.readium.r2.shared.util.data.ReadError
import org.readium.r2.shared.util.resource.Resource

/** A tapped picture is read into memory: a hostile book says what it likes about its size. */
class EpubPicturesTest {
    /** An entry that says it has [claimed] bytes and has [real]. */
    private class Entry(
        private val claimed: Long,
        private val real: Int,
    ) : Resource {
        var asked: LongRange? = null
        var whole = false

        override val sourceUrl: AbsoluteUrl? = null

        override suspend fun properties(): Try<Resource.Properties, ReadError> = Try.success(Resource.Properties())

        override suspend fun length(): Try<Long, ReadError> = Try.success(claimed)

        override suspend fun read(range: LongRange?): Try<ByteArray, ReadError> {
            asked = range
            if (range == null) whole = true
            val size = if (range == null) real else minOf(real.toLong(), range.last - range.first + 1).toInt()
            return Try.success(ByteArray(size))
        }

        override fun close() = Unit
    }

    private fun read(entry: Entry) = runBlocking { readBounded(entry, most = 1_000) }

    @Test fun `a picture is read as a whole`() = assertArrayEquals(ByteArray(900), read(Entry(900, 900)))

    @Test fun `one that is too large is not read at all`() {
        val entry = Entry(1_001, 1_001)
        assertNull(read(entry))
        assertNull(entry.asked)
    }

    @Test fun `one that is larger than it says is not read to its end`() {
        val entry = Entry(10, 1_000_000)
        assertNull(read(entry))
        assertEquals("one byte more than it should have", 0L..10L, entry.asked)
    }
}
