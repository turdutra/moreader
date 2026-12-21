package app.moreader.data.phone

import android.graphics.BitmapFactory
import app.moreader.audio.AudiobookLoader
import app.moreader.data.api.PageInfoDto
import app.moreader.data.download.DownloadLayout
import com.github.junrar.Archive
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
    private val IMAGES = setOf("jpg", "jpeg", "png", "webp", "avif", "gif")

    private class Entry(
        val name: String,
        val size: Long,
        val copy: (OutputStream) -> Unit,
    )

    /**
     * @param onBytes called with the size of each page before it is written; it throws when there is no room
     * @throws IOException when it is not a comic archive or has no pages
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
                    val entries =
                        zip.entries().asSequence().filterNot { it.isDirectory }.map { e ->
                            Entry(normalise(e.name), e.size) { out -> zip.getInputStream(e).use { copy(it, out) } }
                        }
                    write(entries.toList(), into, onBytes)
                }
            }

            magic.startsWith("Rar!") -> {
                try {
                    Archive(archive).use { rar ->
                        val entries =
                            rar.fileHeaders.filterNot { it.isDirectory }.map { header ->
                                Entry(normalise(header.fileName), header.fullUnpackSize) { out ->
                                    rar.extractFile(header, Capped(out))
                                }
                            }
                        write(entries, into, onBytes)
                    }
                } catch (e: IOException) {
                    throw e
                } catch (e: Exception) {
                    throw IOException("The RAR archive cannot be read.", e)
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
        val written =
            pages.mapIndexed { index, entry ->
                if (entry.size > MAX_PAGE_BYTES) throw IOException("A page is too large.")
                onBytes(entry.size)
                val file = File(into, DownloadLayout.pageName(index))
                file.outputStream().use(entry.copy)
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(file.path, bounds)
                PageInfoDto(index, entry.name, bounds.outWidth.takeIf { it > 0 }, bounds.outHeight.takeIf { it > 0 })
            }
        val info =
            entries
                .filter { it.name.substringAfterLast('/').equals("comicinfo.xml", ignoreCase = true) && it.size < 1024 * 1024 }
                .minByOrNull { it.name.count { c -> c == '/' } }
                ?.let { entry ->
                    runCatching {
                        val out = java.io.ByteArrayOutputStream()
                        entry.copy(out)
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

    /** A page's declared size is not trusted: writing stops at the cap. */
    private class Capped(
        private val out: OutputStream,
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
            if (written > MAX_PAGE_BYTES) throw IOException("A page is too large.")
        }
    }

    private fun copy(
        input: InputStream,
        out: OutputStream,
    ) {
        input.copyTo(Capped(out))
    }
}
