package app.moreader.data.phone

import android.graphics.BitmapFactory
import app.moreader.audio.AudiobookLoader
import app.moreader.data.api.PageInfoDto
import app.moreader.data.download.DownloadLayout
import com.github.junrar.Archive
import com.github.junrar.ArchiveOptions
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.io.RandomAccessFile
import java.util.zip.ZipFile

/** The pages of a comic, written out one file each as a downloaded comic has them, and what `ComicInfo.xml` says. */
data class ExtractedComic(
    val pages: List<PageInfoDto>,
    val title: String?,
    val author: String?,
)

/**
 * Reads CBZ (zip) and CBR (RAR, also RAR 5) as the server's scanner does (`scanner/src/archive.rs`): the same entries
 * count as pages, in the same natural order, so that page N here is page N there. Entry names are only compared and
 * sorted, never used as paths.
 */
object ComicArchives {
    private const val MAX_PAGES = 5_000
    private const val MAX_PAGE_BYTES = 64L * 1024 * 1024
    private const val MAX_INFO_BYTES = 1L * 1024 * 1024

    /** All entries of the archive, pages or not: every one of them is held in memory. */
    const val MAX_ENTRIES = 10_000

    /** The largest RAR 5 dictionary taken (the decoder allocates it); WinRAR's default is 32 MB. */
    private const val MAX_DICTIONARY_BYTES = 64L * 1024 * 1024
    private val IMAGES = setOf("jpg", "jpeg", "png", "webp", "avif", "gif")

    private class Entry(
        val name: String,
        val size: Long,
        val copy: (OutputStream) -> Unit,
    )

    /**
     * @param onBytes called as pages are written, with the bytes written so far in all (what really comes out, whatever
     * the archive declares); it throws when there is no room
     * @throws IOException when it is not a comic archive or has no pages, or what [onBytes] threw
     */
    fun extract(
        archive: File,
        into: File,
        onBytes: (Long) -> Unit,
    ): ExtractedComic {
        val head = ByteArray(4)
        RandomAccessFile(archive, "r").use { it.read(head) }
        val magic = String(head, Charsets.ISO_8859_1)
        // By content, not by name: many a .cbr is a zip and the other way round.
        return when {
            magic.startsWith("PK") -> {
                ZipFile(archive).use { zip ->
                    if (zip.size() > MAX_ENTRIES) throw IOException("The archive has too many entries.")
                    val entries =
                        zip.entries().asSequence().filterNot { it.isDirectory }.map { e ->
                            Entry(normalise(e.name), e.size) { out -> zip.getInputStream(e).use { copy(it, out) } }
                        }
                    write(entries.toList(), into, onBytes)
                }
            }

            magic.startsWith("Rar!") -> {
                // What [onBytes] throws must come out as it is, not as the library wraps it.
                var refused: IOException? = null
                try {
                    val options = ArchiveOptions.builder().maxDictionarySize(MAX_DICTIONARY_BYTES).build()
                    Archive(archive, options).use { rar ->
                        if (rar.fileHeaders.size > MAX_ENTRIES) throw IOException("The archive has too many entries.")
                        val entries =
                            rar.fileHeaders.filterNot { it.isDirectory }.map { header ->
                                Entry(normalise(header.fileName), header.fullUnpackSize) { out -> rar.extractFile(header, out) }
                            }
                        write(entries, into) { total ->
                            try {
                                onBytes(total)
                            } catch (e: IOException) {
                                refused = e
                                throw e
                            }
                        }
                    }
                } catch (e: Exception) {
                    throw refused ?: e as? IOException ?: IOException("The RAR archive cannot be read.", e)
                }
            }

            else -> {
                throw IOException("Not a zip or RAR archive.")
            }
        }
    }

    private fun write(
        entries: List<Entry>,
        into: File,
        onBytes: (Long) -> Unit,
    ): ExtractedComic {
        val pages =
            entries
                .filter { isPageName(it.name) }
                .sortedWith { a, b -> AudiobookLoader.naturalCompare(a.name, b.name) }
        if (pages.isEmpty()) throw IOException("The archive has no images.")
        if (pages.size > MAX_PAGES) throw IOException("The archive has too many pages.")
        into.mkdirs()
        var total = 0L
        val written =
            pages.mapIndexed { index, entry ->
                if (entry.size > MAX_PAGE_BYTES) throw IOException("A page is too large.")
                val file = File(into, DownloadLayout.pageName(index))
                file.outputStream().use { out ->
                    entry.copy(
                        Capped(out, MAX_PAGE_BYTES) { n ->
                            total += n
                            onBytes(total)
                        },
                    )
                }
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(file.path, bounds)
                PageInfoDto(index, entry.name, bounds.outWidth.takeIf { it > 0 }, bounds.outHeight.takeIf { it > 0 })
            }
        val info =
            entries
                .filter { it.name.substringAfterLast('/').equals("comicinfo.xml", ignoreCase = true) && it.size < MAX_INFO_BYTES }
                .minByOrNull { it.name.count { c -> c == '/' } }
                ?.let { entry ->
                    runCatching {
                        val out = java.io.ByteArrayOutputStream()
                        entry.copy(Capped(out, MAX_INFO_BYTES))
                        String(out.toByteArray(), Charsets.UTF_8)
                    }.getOrNull()
                }

        fun tag(name: String) =
            info
                ?.let { Regex("<$name>([^<]*)</$name>").find(it)?.groupValues?.get(1) }
                ?.replace("&amp;", "&")
                ?.trim()
                ?.takeIf { it.isNotEmpty() }
        return ExtractedComic(written, tag("Title") ?: tag("Series"), tag("Writer"))
    }

    fun isPageName(name: String): Boolean =
        name.substringAfterLast('.', "").lowercase() in IMAGES &&
            name.split('/').none {
                it.startsWith(".") || it.equals("__MACOSX", ignoreCase = true) || it.equals("thumbs.db", ignoreCase = true)
            }

    private fun normalise(raw: String): String {
        var name = raw.replace('\\', '/')
        while (name.startsWith("./")) name = name.removePrefix("./")
        return name.trimStart('/')
    }

    /** An entry's declared size is not trusted: writing stops at [limit], and [onWritten] hears of every byte. */
    private class Capped(
        private val out: OutputStream,
        private val limit: Long,
        private val onWritten: (Int) -> Unit = {},
    ) : OutputStream() {
        private var written = 0L

        override fun write(b: Int) {
            count(1)
            out.write(b)
        }

        override fun write(
            b: ByteArray,
            off: Int,
            len: Int,
        ) {
            count(len)
            out.write(b, off, len)
        }

        private fun count(n: Int) {
            written += n
            if (written > limit) throw IOException("An entry is too large.")
            onWritten(n)
        }
    }

    private fun copy(
        input: InputStream,
        out: OutputStream,
    ) {
        input.copyTo(out)
    }
}
