package app.moreader.feature.reader.picture

import java.io.BufferedInputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.InputStreamReader
import java.io.RandomAccessFile
import java.io.Reader
import java.security.MessageDigest
import java.util.Base64
import java.util.zip.ZipInputStream

/**
 * Finds a picture in a MOBI, AZW3 or FB2 file by its size and SHA-256: what the reader page says about a tapped picture.
 * The page never sends the bytes; they are read from the book here. Both formats keep a picture as it is: a MOBI in a
 * record of its own, an FB2 as base64 in a `<binary>` element.
 */
object BookPictures {
    /** No picture larger than this is read into memory. */
    const val MAX_BYTES = 32 * 1024 * 1024

    fun find(
        file: File,
        fb2: Boolean,
        size: Int,
        sha256: String,
    ): ByteArray? {
        if (size !in 1..MAX_BYTES) return null
        return try {
            if (fb2) inFb2(file, size, sha256) else inMobi(file, size, sha256)
        } catch (_: IOException) {
            null
        } catch (_: IllegalArgumentException) {
            null
        }
    }

    private fun matches(
        bytes: ByteArray,
        size: Int,
        sha256: String,
    ): Boolean =
        bytes.size == size &&
            MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) } == sha256.lowercase()

    /** A MOBI is a Palm database: a count, then the offset of every record. */
    private fun inMobi(
        file: File,
        size: Int,
        sha256: String,
    ): ByteArray? =
        RandomAccessFile(file, "r").use { raf ->
            val length = raf.length()
            if (length < HEADER) return null
            raf.seek(COUNT_AT)
            val count = raf.readUnsignedShort()
            if (HEADER + count * ENTRY > length) return null
            val offsets = LongArray(count)
            for (i in 0 until count) {
                raf.seek(HEADER + i * ENTRY)
                offsets[i] = raf.readInt().toLong() and 0xffffffffL
            }
            for (i in 0 until count) {
                val from = offsets[i]
                val to = if (i + 1 < count) offsets[i + 1] else length
                if (to - from != size.toLong() || from < 0 || to > length) continue
                val bytes = ByteArray(size)
                raf.seek(from)
                raf.readFully(bytes)
                if (matches(bytes, size, sha256)) return bytes
            }
            null
        }

    private fun inFb2(
        file: File,
        size: Int,
        sha256: String,
    ): ByteArray? =
        BufferedInputStream(file.inputStream()).use { stream ->
            stream.mark(4)
            val zipped = stream.read() == 'P'.code && stream.read() == 'K'.code
            stream.reset()
            if (zipped) {
                val zip = ZipInputStream(stream)
                generateSequence { zip.nextEntry }
                    .firstOrNull { it.name.endsWith(".fb2", ignoreCase = true) }
                    ?: return null
                scan(BufferedInputStream(zip), size, sha256)
            } else {
                scan(stream, size, sha256)
            }
        }

    /** Reads over the XML without building it: only what stands between `<binary ...>` and the next `<` is kept. */
    private fun scan(
        stream: InputStream,
        size: Int,
        sha256: String,
    ): ByteArray? {
        stream.mark(2)
        val first = stream.read()
        val second = stream.read()
        stream.reset()
        // UTF-16 with its mark; every other encoding an FB2 uses writes these characters as ASCII does.
        val charset = if ((first == 0xff && second == 0xfe) || (first == 0xfe && second == 0xff)) Charsets.UTF_16 else Charsets.ISO_8859_1
        val reader: Reader = InputStreamReader(stream, charset).buffered()
        // Base64 of [size] bytes, with room for line breaks.
        val most = size / 3 * 4 + size / 16 + 1024
        val open = "<binary"
        var matched = 0
        while (true) {
            val c = reader.read()
            if (c < 0) return null
            matched = if (c.toChar() == open[matched]) {
                matched + 1
            } else if (c.toChar() == open[0]) {
                1
            } else {
                0
            }
            if (matched < open.length) continue
            matched = 0
            var last = c
            while (true) {
                val next = reader.read()
                if (next < 0) return null
                if (next == '>'.code) break
                last = next
            }
            // `<binary .../>` is empty.
            if (last == '/'.code) continue
            val text = StringBuilder()
            var tooLong = false
            while (true) {
                val next = reader.read()
                if (next < 0 || next == '<'.code) break
                if (next <= ' '.code) continue
                if (text.length < most) text.append(next.toChar()) else tooLong = true
            }
            if (tooLong || text.length < size / 3 * 4) continue
            val bytes =
                try {
                    Base64.getMimeDecoder().decode(text.toString())
                } catch (_: IllegalArgumentException) {
                    continue
                }
            if (matches(bytes, size, sha256)) return bytes
        }
    }

    private const val HEADER = 78L
    private const val COUNT_AT = 76L
    private const val ENTRY = 8L
}
