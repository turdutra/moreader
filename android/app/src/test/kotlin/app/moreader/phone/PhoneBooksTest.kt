package app.moreader.phone

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.download.DownloadLayout
import app.moreader.data.download.OpenBooks
import app.moreader.data.model.ContributorRole
import app.moreader.data.model.ItemKind
import app.moreader.data.phone.AudioTagReader
import app.moreader.data.phone.AudioTags
import app.moreader.data.phone.ComicArchives
import app.moreader.data.phone.ImportProblem
import app.moreader.data.phone.ImportSource
import app.moreader.data.phone.ImportSummary
import app.moreader.data.phone.Media3AudioTags
import app.moreader.data.phone.PhoneBooks
import app.moreader.data.phone.PhoneIds
import app.moreader.support.PhoneFixtures
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File
import java.io.InputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream

/** Importing books from the phone (ADR 0024): the copy, what is read from the files, limits, cancel, removal. */
@RunWith(RobolectricTestRunner::class)
class PhoneBooksTest {
    @get:Rule val folder = TemporaryFolder()
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val db = MoreaderDatabase.inMemory(context)
    private val open = OpenBooks()
    private var free = Long.MAX_VALUE / 2
    private val filesDir by lazy { folder.newFolder("files") }

    /** Robolectric cannot run the platform's PdfRenderer: the first page is a stand-in. */
    private val firstPage = PhoneFixtures.file("comic.cbz").readBytes()
    private val books by lazy {
        PhoneBooks(
            filesDir,
            db,
            Media3AudioTags(context),
            isOpen = open::isOpen,
            usableSpace = { free },
            pdfCover = { firstPage },
        )
    }

    @After fun tearDown() = db.close()

    private fun import(
        vararg sources: ImportSource,
        limit: Long = 0,
        other: Long = 0,
        check: Boolean = false,
    ): ImportSummary = runBlocking { books.import(sources.toList(), limit, other, check) }

    private fun only(summary: ImportSummary) = summary.added.single().also { assertTrue(summary.failures.isEmpty()) }

    private fun manifest(row: app.moreader.data.db.PhoneBookEntity) = runBlocking { books.manifest(PhoneIds.itemId(row.id))!! }

    private fun cover(row: app.moreader.data.db.PhoneBookEntity) = books.coverFile(PhoneIds.itemId(row.id))

    /** Nothing but the books' own directories is left: no staging. */
    private fun directories() = File(filesDir, "phone").list().orEmpty().toList()

    @Test fun `an EPUB gives its title, author and cover, and a manifest the readers open`() {
        val row = only(import(PhoneFixtures.source("book.epub", called = "download (3).epub")))

        assertEquals("The Phone & the Book", row.title)
        assertEquals("Ada Example", row.author)
        assertEquals(ItemKind.Epub.wire, row.kind)
        assertNotNull(cover(row))
        val m = manifest(row)
        assertEquals(-row.id, m.itemId)
        assertEquals(-row.id, m.item!!.id)
        assertEquals(
            ContributorRole.Author,
            m.item!!
                .authors
                .single()
                .role,
        )
        val book = runBlocking { books.bookFile(-row.id) }!!
        assertArrayEquals(PhoneFixtures.file("book.epub").readBytes(), book.file.readBytes())
        assertEquals("download (3).epub", book.sourceName)
        assertEquals(listOf(row.id.toString()), directories())
    }

    @Test fun `books whose database was thrown away are listed again, with their files`() {
        val epub = only(import(PhoneFixtures.source("book.epub")))
        val comic = only(import(PhoneFixtures.source("comic.cbz")))
        val broken = only(import(PhoneFixtures.source("book.fb2")))
        File(filesDir, "phone/${broken.id}").listFiles()!!.first { it.name.startsWith("f") }.writeText("cut short")
        // What Android does with a database it finds damaged.
        runBlocking { db.phone().run { all().forEach { delete(it.id) } } }

        runBlocking { books.recover() }

        val found = runBlocking { books.all() }.associateBy { it.id }
        assertEquals(setOf(epub.id, comic.id), found.keys)
        assertEquals("The Phone & the Book", found.getValue(epub.id).title)
        assertEquals("Ada Example", found.getValue(epub.id).author)
        assertEquals("the server still knows it by its content", epub.fingerprints, found.getValue(epub.id).fingerprints)
        assertEquals(epub.bytes, found.getValue(epub.id).bytes)
        assertEquals(comic.title, found.getValue(comic.id).title)
        assertNotNull(runBlocking { books.bookFile(-epub.id) })

        // The next import does not take their place, nor sweep them up.
        val next = only(import(PhoneFixtures.source("doc.pdf")))
        assertTrue(next.id !in listOf(epub.id, comic.id))
        assertEquals(setOf(epub.id, comic.id, next.id).map { it.toString() }.toSet(), directories().toSet())
    }

    @Test fun `a book that was erased does not come back`() {
        val row = only(import(PhoneFixtures.source("book.epub")))
        runBlocking {
            books.erase(-row.id)
            books.recover()
            assertEquals(emptyList<Any>(), books.all())
        }
        assertEquals(emptyList<String>(), directories())
    }

    @Test fun `an audiobook of many files holds its cover once while it is added`() {
        val picture = "\u0089PNG and the rest".toByteArray(Charsets.ISO_8859_1)
        val held = mutableListOf<java.lang.ref.WeakReference<ByteArray>>()
        val reader =
            AudioTagReader { file ->
                val cover = picture.copyOf().also { held += java.lang.ref.WeakReference(it) }
                AudioTags(title = file.name, album = "Long book", track = file.name.substringBefore('.').toInt() + 1, cover = cover)
            }
        val many = PhoneBooks(filesDir, db, reader, usableSpace = { free }, pdfCover = { null })
        val sources = (1..40).map { ImportSource("%02d.mp3".format(it), 5, null, null) { "ID3$it".padEnd(5).byteInputStream() } }
        var most = 0
        val summary =
            runBlocking {
                many.import(sources, 0, 0, false) {
                    System.gc()
                    most = maxOf(most, held.count { ref -> ref.get() != null })
                }
            }
        assertEquals(40, runBlocking { many.manifest(-summary.added.single().id) }!!.files.size)
        assertNotNull(many.coverFile(-summary.added.single().id))
        assertTrue("held $most covers", most <= 3)
    }

    @Test fun `PDF, MOBI, FB2 and zipped FB2 give what they say about themselves`() {
        val pdf = only(import(PhoneFixtures.source("doc.pdf")))
        assertEquals("Phone PDF – notes", pdf.title)
        assertEquals("Grace (G.) Example", pdf.author)
        assertArrayEquals(firstPage, cover(pdf)!!.readBytes())

        val mobi = only(import(PhoneFixtures.source("book.mobi", called = "x.azw3")))
        assertEquals("A MOBI from the phone", mobi.title)
        assertEquals("Herman Example", mobi.author)
        assertNotNull(cover(mobi))

        val fb2 = only(import(PhoneFixtures.source("book.fb2")))
        assertEquals("Телефонная книга", fb2.title)
        assertEquals("Лев Пример", fb2.author)
        assertNotNull(cover(fb2))

        val zipped = only(import(PhoneFixtures.source("zipped.fb2.zip")))
        assertEquals(ItemKind.Fb2.wire, zipped.kind)
        assertEquals("Телефонная книга", zipped.title)
        assertEquals("zipped.fb2.zip", manifest(zipped).files.single().path)
    }

    @Test fun `a comic becomes page files in the server's order, with ComicInfo's title`() {
        val row = only(import(PhoneFixtures.source("comic.cbz")))

        assertEquals("Phone Comic", row.title)
        assertEquals("Pia Example", row.author)
        val m = manifest(row)
        assertEquals(listOf("pages/1.png", "pages/2.png", "pages/10.png"), m.pages.map { it.name })
        assertEquals(20, m.pages.first().width)
        val dir = books.dirOf(-row.id)
        assertTrue((0..2).all { File(dir, DownloadLayout.pageName(it)).length() > 0 })
        assertNotNull(cover(row))
        assertTrue("the archive itself is not kept", dir.list()!!.none { it.endsWith(".cbz") })
    }

    @Test fun `a CBR (RAR 5) opens too, and a zip named cbr`() {
        val rar = only(import(PhoneFixtures.source("comic.cbr")))
        assertEquals(1, manifest(rar).pages.size)
        assertEquals("comic", rar.title)
        val zip = only(import(PhoneFixtures.source("comic.cbz", called = "really a zip.cbr")))
        assertEquals(3, manifest(zip).pages.size)
    }

    @Test fun `tracks picked together with one album make one audiobook, in track order`() {
        val row =
            only(
                import(
                    PhoneFixtures.source("track2.mp3", called = "b.mp3"),
                    PhoneFixtures.source("track1.mp3", called = "z.mp3"),
                ),
            )

        assertEquals("The Phone Sessions", row.title)
        assertEquals("Nina Example", row.author)
        val files = manifest(row).files
        assertEquals(listOf("z.mp3", "b.mp3"), files.map { it.path })
        assertEquals(listOf(1L, 2L), files.map { it.trackNo })
        assertEquals(2, row.fingerprints.lines().size)
        assertTrue(row.fingerprints.lines().all { it.startsWith("v2:mp3:") })
    }

    @Test fun `the same file again, or the same audio with other tags, is not added twice`() {
        only(import(PhoneFixtures.source("track1.mp3")))
        val again = import(PhoneFixtures.source("track1-retagged.mp3"))
        assertEquals(0, again.added.size)
        assertEquals(1, again.duplicates)
        assertEquals(1, runBlocking { books.all() }.size)
    }

    @Test fun `what is not a book says so and leaves nothing behind`() {
        val junk = folder.newFile("notes.txt").apply { writeText("hello") }
        val broken = folder.newFile("broken.epub").apply { writeText("not a zip") }
        val summary =
            import(
                ImportSource("notes.txt", junk.length(), "text/plain", null) { junk.inputStream() },
                ImportSource("broken.epub", broken.length(), null, null) { broken.inputStream() },
                PhoneFixtures.source("book.epub"),
            )

        assertEquals(1, summary.added.size)
        assertEquals(
            listOf("notes.txt" to ImportProblem.Unsupported, "broken.epub" to ImportProblem.Unreadable),
            summary.failures.map { it.name to it.problem },
        )
        assertEquals(1, directories().size)
    }

    @Test fun `the storage limit counts the downloads too, and free space is kept`() {
        val size = PhoneFixtures.file("book.epub").length()
        val over = import(PhoneFixtures.source("book.epub"), limit = size + 100, other = 200)
        assertEquals(listOf(ImportProblem.OverLimit), over.failures.map { it.problem })
        assertTrue(over.added.isEmpty())

        free = PhoneBooks.MIN_FREE_BYTES + 100
        val full = import(PhoneFixtures.source("book.epub"), PhoneFixtures.source("doc.pdf"))
        assertEquals(listOf(ImportProblem.NoSpace, ImportProblem.NoSpace), full.failures.map { it.problem })
        assertEquals(0, directories().size)
    }

    @Test fun `a source that does not say its size is stopped when it passes the limit`() {
        val big = ByteArray(9 * 1024 * 1024) { it.toByte() }
        val summary = import(ImportSource("big.pdf", null, null, null) { big.inputStream() }, limit = 5L * 1024 * 1024)
        assertEquals(listOf(ImportProblem.OverLimit), summary.failures.map { it.problem })
        assertEquals(0, directories().size)
    }

    @Test fun `cancelling stops the copy and removes the half file`() =
        runBlocking {
            lateinit var job: kotlinx.coroutines.Job
            val endless =
                object : InputStream() {
                    var served = 0L

                    override fun read(): Int = 0

                    override fun read(
                        b: ByteArray,
                        off: Int,
                        len: Int,
                    ): Int {
                        served += len
                        if (served > 1024 * 1024) job.cancel()
                        return len
                    }
                }
            job =
                launch(Dispatchers.IO, start = CoroutineStart.LAZY) {
                    books.import(listOf(ImportSource("endless.pdf", null, null, null) { endless }), 0, 0, false)
                }
            job.start()
            job.join()

            assertTrue(job.isCancelled)
            assertEquals(0, books.all().size)
            assertEquals(0, File(filesDir, "phone").list().orEmpty().size)
        }

    @Test fun `removing deletes the copy with what was read and marked, once it is closed`() =
        runBlocking {
            val row = only(import(PhoneFixtures.source("book.epub")))
            val id = PhoneIds.itemId(row.id)
            val release = open.hold(id)

            books.delete(id)
            assertTrue(books.get(id)!!.removeWhenClosed)
            assertTrue(books.dirOf(id).isDirectory)

            release()
            books.removePending()
            assertNull(books.get(id))
            assertTrue(!books.dirOf(id).exists())
        }

    // ---- files that lie, or are too much ----

    private fun source(file: File) = ImportSource(file.name, file.length(), null, null) { file.inputStream() }

    @Test fun `a comic is charged what comes out of it, not what it says is in it`() {
        val liar = folder.newFile("liar.cbz")
        ZipOutputStream(liar.outputStream()).use { zip ->
            zip.putNextEntry(ZipEntry("1.png"))
            val megabyte = ByteArray(1024 * 1024)
            repeat(6) { zip.write(megabyte) }
            zip.closeEntry()
        }
        // The central directory now says the page is 10 bytes (uncompressed size, at 24 in its header).
        val bytes = liar.readBytes()
        val header = (0..bytes.size - 4).first { String(bytes, it, 4, Charsets.ISO_8859_1) == "PK\u0001\u0002" }
        for (i in 0..3) bytes[header + 24 + i] = if (i == 0) 10 else 0
        liar.writeBytes(bytes)
        ZipFile(liar).use { assertEquals(10L, it.getEntry("1.png").size) }

        val summary = import(source(liar), limit = 3L * 1024 * 1024)

        assertEquals(listOf(ImportProblem.OverLimit), summary.failures.map { it.problem })
        assertEquals(0, directories().size)
    }

    @Test fun `an archive with too many entries is refused`() {
        val many = folder.newFile("many.cbz")
        ZipOutputStream(many.outputStream()).use { zip ->
            repeat(ComicArchives.MAX_ENTRIES + 1) {
                zip.putNextEntry(ZipEntry("$it.txt"))
                zip.closeEntry()
            }
        }

        assertEquals(listOf(ImportProblem.Unreadable), import(source(many)).failures.map { it.problem })
    }

    @Test fun `an oversized FB2 is read only at its start`() {
        val big = folder.newFile("big.fb2")
        big.bufferedWriter().use { out ->
            out.write("<?xml version=\"1.0\" encoding=\"utf-8\"?><FictionBook xmlns:l=\"http://www.w3.org/1999/xlink\">")
            out.write("<description><title-info><book-title>Very long</book-title>")
            out.write("<coverpage><image l:href=\"#c\"/></coverpage></title-info></description><body><section>")
            val paragraph = "<p>" + "words ".repeat(200) + "</p>\n"
            repeat(34 * 1024 * 1024 / paragraph.length) { out.write(paragraph) }
            out.write("</section></body><binary id=\"c\">iVBORw0KGgoAAAANSUhEUg==</binary></FictionBook>")
        }
        assertTrue(big.length() > 33L * 1024 * 1024)

        val row = only(import(source(big)))

        assertEquals("Very long", row.title)
        assertNull("the cover lies past what is read", cover(row))
    }

    @Test fun `running out of memory on one file loses that file only`() {
        val hungry =
            PhoneBooks(filesDir, db, Media3AudioTags(context), usableSpace = { free }, pdfCover = { throw OutOfMemoryError() })

        val summary =
            runBlocking { hungry.import(listOf(PhoneFixtures.source("doc.pdf"), PhoneFixtures.source("book.epub")), 0, 0, false) }

        assertEquals(listOf("doc.pdf" to ImportProblem.Unreadable), summary.failures.map { it.name to it.problem })
        assertEquals(listOf("The Phone & the Book"), summary.added.map { it.title })
        assertEquals(1, directories().size)
    }

    @Test fun `files left by a removal that was cut short are swept up`() =
        runBlocking {
            val row = only(import(PhoneFixtures.source("book.epub")))
            // Killed after the row went, before the files did.
            File(filesDir, "phone/${row.id}/.erased").createNewFile()
            db.phone().delete(row.id)

            books.recover()
            assertEquals(0, books.all().size)
            books.removePending()

            assertEquals(0, directories().size)
        }
}
