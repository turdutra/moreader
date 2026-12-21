package app.moreader.data.phone

import org.apache.commons.codec.digest.Blake3
import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * The server's content fingerprint (ADR 0004), a port of `server/crates/scanner/src/fingerprint.rs`; both are tested
 * against `fixtures/phone/expected.json`.
 *
 * `v2:{size}-{blake3}` over the size and the first and last 64 KB; a file named `.mp3` is `v2:mp3:{size}-{blake3}` over
 * its audio only (ID3v2 at the start, ID3v1 and APEv2 at the end left out), so re-tagging keeps it.
 */
object Fingerprint {
    private const val CHUNK = 64L * 1024

    /** [name] is the file name the server would see: its extension picks the scheme. */
    fun of(
        file: File,
        name: String = file.name,
    ): String =
        RandomAccessFile(file, "r").use { input ->
            val size = input.length()
            val dot = name.lastIndexOf('.')
            if (dot > 0 && name.substring(dot + 1).equals("mp3", ignoreCase = true)) {
                val (start, length) = mp3Payload(input, size)
                "v2:mp3:$length-" + hash(input, start, length, "mp3-payload")
            } else {
                "v2:$size-" + hash(input, 0, size, "raw")
            }
        }

    private fun hash(
        input: RandomAccessFile,
        start: Long,
        length: Long,
        domain: String,
    ): String {
        val hasher = Blake3.initHash()
        hasher.update(domain.toByteArray())
        hasher.update(
            ByteBuffer
                .allocate(Long.SIZE_BYTES)
                .order(ByteOrder.LITTLE_ENDIAN)
                .putLong(length)
                .array(),
        )
        hasher.update(input.read(start, minOf(length, CHUNK).toInt()))
        if (length > CHUNK) {
            val tail = maxOf(length - CHUNK, CHUNK)
            hasher.update(input.read(start + tail, (length - tail).toInt()))
        }
        return hasher.doFinalize(32).joinToString("") { "%02x".format(it.toInt() and 0xff) }
    }

    private fun RandomAccessFile.read(
        at: Long,
        count: Int,
    ): ByteArray {
        val buffer = ByteArray(count)
        seek(at)
        readFully(buffer)
        return buffer
    }

    /** Where the audio of an MP3 starts and how long it is; a file whose tags look wrong is all payload. */
    private fun mp3Payload(
        input: RandomAccessFile,
        size: Long,
    ): Pair<Long, Long> {
        var start = 0L
        var end = size
        // A few rounds: some files carry two ID3v2 tags back to back.
        repeat(4) {
            if (end - start < 10) return@repeat
            val header = input.read(start, 10)
            if (header.ascii(0, 3) != "ID3" || header[3] == 0xFF.toByte() || header[4] == 0xFF.toByte()) return@repeat
            if ((6..9).any { header[it].toInt() and 0x80 != 0 }) return@repeat
            val body = (6..9).fold(0L) { total, i -> (total shl 7) or (header[i].toLong() and 0x7f) }
            val footer = if (header[5].toInt() and 0x10 != 0) 10 else 0
            val next = start + 10 + body + footer
            if (next > end) return 0L to size
            start = next
        }
        if (end - start >= 128 && input.read(end - 128, 3).ascii(0, 3) == "TAG") end -= 128
        if (end - start >= 32) {
            val footer = input.read(end - 32, 32)
            if (footer.ascii(0, 8) == "APETAGEX") {
                val words = ByteBuffer.wrap(footer).order(ByteOrder.LITTLE_ENDIAN)
                val tag = words.getInt(12).toLong() and 0xffffffffL
                // The size counts the items and the footer; a header, if there is one, comes on top.
                val total = tag + if (words.getInt(20) < 0) 32 else 0
                if (total in 32..(end - start)) end -= total
            }
        }
        return if (end <= start) 0L to size else start to end - start
    }

    private fun ByteArray.ascii(
        from: Int,
        count: Int,
    ) = String(this, from, count, Charsets.ISO_8859_1)
}
