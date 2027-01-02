package app.moreader.audio

import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource

private const val HDLR = 0x68646C72
private const val TEXT = 0x74657874
private const val TREF = 0x74726566
private const val CHAP = 0x63686170

/** In place of the last letter of a name: no such track, no such reference. */
private const val NOTHING: Byte = 0

/**
 * An MP4 (M4B) audiobook without its track of chapter titles, for the player.
 *
 * The titles lie all over the file, each where its chapter begins. Media3 (1.11) reads every one of them before the book
 * plays, each with a request of its own, and has no setting for it: a book of 30 chapters began 30 seconds after the tap
 * over a slow line. The app has the chapters from the server.
 *
 * Two names in the file's header are made unknown as they pass, which makes the player skip what they name: the kind of
 * a text track (`hdlr`, 8 bytes, `text`) and the reference from the sound to its chapters (`tref`, a size, `chap`; they
 * may be pictures too). Lengths and places stay as they are.
 */
@OptIn(UnstableApi::class)
class NoChapterTitles(
    private val upstream: DataSource,
) : DataSource by upstream {
    /** The last 16 bytes, the newest in [d]. */
    private var a = 0
    private var b = 0
    private var c = 0
    private var d = 0

    override fun read(
        buffer: ByteArray,
        offset: Int,
        length: Int,
    ): Int {
        val count = upstream.read(buffer, offset, length)
        for (i in offset until offset + count) {
            a = (a shl 8) or (b ushr 24)
            b = (b shl 8) or (c ushr 24)
            c = (c shl 8) or (d ushr 24)
            d = (d shl 8) or (buffer[i].toInt() and 0xFF)
            if ((d == TEXT && a == HDLR) || (d == CHAP && b == TREF)) buffer[i] = NOTHING
        }
        return count
    }

    // Kotlin's `by` leaves out what a Java interface does by default.
    override fun getResponseHeaders(): Map<String, List<String>> = upstream.responseHeaders

    class Factory(
        private val upstream: DataSource.Factory,
    ) : DataSource.Factory {
        override fun createDataSource() = NoChapterTitles(upstream.createDataSource())
    }
}
