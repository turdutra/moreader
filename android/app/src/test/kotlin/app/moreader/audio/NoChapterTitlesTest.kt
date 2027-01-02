package app.moreader.audio

import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.datasource.ByteArrayDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.extractor.DefaultExtractorInput
import androidx.media3.extractor.DiscardingTrackOutput
import androidx.media3.extractor.Extractor
import androidx.media3.extractor.ExtractorOutput
import androidx.media3.extractor.PositionHolder
import androidx.media3.extractor.SeekMap
import androidx.media3.extractor.TrackOutput
import androidx.media3.extractor.mp4.Mp4Extractor
import androidx.media3.extractor.text.SubtitleParser
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** A minute of silence in six chapters, made with ffmpeg: a track of sound and one of titles. */
private const val BOOK = "/audio/six-chapters.m4b"

@RunWith(RobolectricTestRunner::class)
class NoChapterTitlesTest {
    private val book = checkNotNull(javaClass.getResourceAsStream(BOOK)).use { it.readBytes() }

    private class Prepared(
        val requests: Int,
        val tracks: List<Int>,
        val durationUs: Long,
    )

    /** What the player does before it plays: reads until it knows the places in the file and what every track is. */
    private fun prepare(source: DataSource): Prepared {
        val tracks = mutableListOf<Int>()
        var map: SeekMap? = null
        var formats = 0

        fun ready() = map != null && formats >= tracks.size
        val extractor = Mp4Extractor(SubtitleParser.Factory.UNSUPPORTED)
        extractor.init(
            object : ExtractorOutput {
                override fun track(
                    id: Int,
                    type: Int,
                ): TrackOutput {
                    tracks += type
                    return object : TrackOutput by DiscardingTrackOutput() {
                        override fun format(format: Format) {
                            formats++
                        }
                    }
                }

                override fun endTracks() = Unit

                override fun seekMap(seekMap: SeekMap) {
                    map = seekMap
                }
            },
        )
        var requests = 0
        val place = PositionHolder()
        while (!ready()) {
            requests++
            val length = source.open(DataSpec(ANY, place.position, C.LENGTH_UNSET.toLong()))
            val input = DefaultExtractorInput(source, place.position, place.position + length)
            var result = Extractor.RESULT_CONTINUE
            while (!ready() && result == Extractor.RESULT_CONTINUE) result = extractor.read(input, place)
            source.close()
            check(result != Extractor.RESULT_END_OF_INPUT)
        }
        return Prepared(requests, tracks, checkNotNull(map).durationUs)
    }

    @Test fun `a book is ready after one request, however many chapters it has`() {
        val plain = prepare(ByteArrayDataSource(book))
        assertTrue("${plain.requests}: Media3 no longer fetches the titles, this class can go", plain.requests > 5)

        val quick = prepare(NoChapterTitles(ByteArrayDataSource(book)))
        assertEquals(1, quick.requests)
        assertEquals(listOf(C.TRACK_TYPE_AUDIO), quick.tracks)
        assertEquals(plain.durationUs, quick.durationUs)
    }

    @Test fun `two letters are changed and nothing else, however the bytes come`() {
        for (step in listOf(1, 3, 16, 4096)) {
            val source = NoChapterTitles(ByteArrayDataSource(book))
            source.open(DataSpec(ANY))
            val read = ByteArray(book.size)
            var at = 0
            while (at < read.size) at += source.read(read, at, minOf(step, read.size - at))
            val changed = read.indices.filter { read[it] != book[it] }
            assertEquals("in steps of $step", listOf("chap", "text"), changed.map { String(book, it - 3, 4, Charsets.US_ASCII) })
            changed.forEach { read[it] = book[it] }
            assertArrayEquals(book, read)
        }
    }

    private companion object {
        val ANY: android.net.Uri = android.net.Uri.parse("https://books.example/a.m4b")
    }
}
