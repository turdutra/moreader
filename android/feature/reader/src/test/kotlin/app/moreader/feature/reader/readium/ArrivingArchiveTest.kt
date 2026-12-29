package app.moreader.feature.reader.readium

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.feature.reader.ArrivingFile
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.Span
import app.moreader.feature.reader.TestFiles
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.readium.r2.shared.util.Try
import org.readium.r2.shared.util.Url
import org.robolectric.RobolectricTestRunner
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.RandomAccessFile
import java.util.zip.CRC32
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream
import kotlin.random.Random

/** An EPUB is read right although most of its file is zeros until somebody waits for it (ADR 0035). */
@RunWith(RobolectricTestRunner::class)
class ArrivingArchiveTest {
    @get:Rule val folder = TemporaryFolder()
    private val context: Context = ApplicationProvider.getApplicationContext()

    /** A file of zeros in which only that appears what was waited for; what was asked for and not waited for never does. */
    private inner class Patchy(
        private val whole: ByteArray,
    ) : ArrivingFile {
        val file: File = folder.newFile().apply { RandomAccessFile(this, "rw").use { it.setLength(whole.size.toLong()) } }
        val came = mutableListOf<Span>()
        val asked = mutableListOf<Span>()

        /** Set: nothing comes until it is done. */
        var held: CompletableDeferred<Unit>? = null
        override val size = whole.size.toLong()
        override val waiting = MutableStateFlow(0)
        override val trouble = MutableStateFlow(false)

        private val moving = Mutex()

        override suspend fun <T> withFile(block: suspend (File) -> T): T = moving.withLock { block(file) }

        override fun request(spans: List<Span>) {
            asked += spans
        }

        override suspend fun await(span: Span) {
            held?.await()
            synchronized(came) { came += span }
            RandomAccessFile(file, "rw").use {
                it.seek(span.from)
                it.write(whole, span.from.toInt(), span.length.toInt())
            }
        }

        /** As the real one: all of it is here once it has been moved, which nobody may be reading it for. */
        override suspend fun awaitAll() {
            await(Span(0, size))
            moving.withLock { }
        }

        override fun shown() = Unit
    }

    private fun open(
        file: File,
        arriving: ArrivingFile? = null,
    ): ReadiumBook =
        runBlocking {
            when (val opened = ReadiumBook.open(context, file, BookFormat.Epub, arriving)) {
                is Try.Success -> opened.value
                is Try.Failure -> throw AssertionError(opened.value.message)
            }
        }

    private fun ReadiumBook.read(path: String): ByteArray? =
        runBlocking { publication.get(checkNotNull(Url.fromDecodedPath(path)))?.read(null)?.getOrNull() }

    private val big = Random(1).nextBytes(300_000)
    private val chapters = 12

    /** An EPUB with a large picture in every chapter; [stored] entries are not compressed. */
    private fun epub(
        stored: Boolean = false,
        comment: String = "",
        more: Int = 0,
    ): ByteArray {
        val bytes = ByteArrayOutputStream()
        ZipOutputStream(bytes).use { zip ->
            zip.setComment(comment)

            fun add(
                name: String,
                content: ByteArray,
                asIs: Boolean = stored,
            ) {
                val entry = ZipEntry(name)
                if (asIs) {
                    entry.method = ZipEntry.STORED
                    entry.size = content.size.toLong()
                    entry.crc = CRC32().apply { update(content) }.value
                }
                zip.putNextEntry(entry)
                zip.write(content)
                zip.closeEntry()
            }
            add("mimetype", "application/epub+zip".toByteArray(), asIs = true)
            for (i in 1..chapters) add("OEBPS/img/p $i.jpg", big.copyOf().also { it[0] = i.toByte() })
            for (i in 1..chapters) {
                add(
                    "OEBPS/text/chapter $i.xhtml",
                    (
                        """<html xmlns="http://www.w3.org/1999/xhtml"><head><title>c$i</title></head><body><p>Text $i """ +
                            "word ".repeat(3_000) + """</p><img src="../img/p%20$i.jpg"/></body></html>"""
                    ).toByteArray(),
                )
            }
            for (i in 1..more) add("OEBPS/notes/a note with quite a long name $i.txt", "$i".toByteArray())
            add("OEBPS/style.css", "p { margin: 0 }".toByteArray())
            add(
                "OEBPS/content.opf",
                (
                    """<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">""" +
                        """<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier>""" +
                        """<dc:title>Large</dc:title><dc:language>en</dc:language></metadata><manifest>""" +
                        """<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>""" +
                        """<item id="css" href="style.css" media-type="text/css"/>""" +
                        (1..chapters).joinToString("") {
                            """<item id="c$it" href="text/chapter%20$it.xhtml" media-type="application/xhtml+xml"/>""" +
                                """<item id="i$it" href="img/p%20$it.jpg" media-type="image/jpeg"/>"""
                        } + "</manifest><spine>" + (1..chapters).joinToString("") { """<itemref idref="c$it"/>""" } + "</spine></package>"
                ).toByteArray(),
            )
            add(
                "OEBPS/nav.xhtml",
                (
                    """<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body>""" +
                        """<nav epub:type="toc"><ol>""" +
                        (1..chapters).joinToString("") { """<li><a href="text/chapter%20$it.xhtml">Chapter $it</a></li>""" } +
                        "</ol></nav></body></html>"
                ).toByteArray(),
            )
            add(
                "META-INF/container.xml",
                (
                    """<?xml version="1.0"?><container version="1.0" """ +
                        """xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles>""" +
                        """<rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"""
                ).toByteArray(),
            )
        }
        return bytes.toByteArray()
    }

    private fun here(bytes: ByteArray) = folder.newFile().apply { writeBytes(bytes) }

    @Test fun `the directory says where each entry is, header and all`() =
        runBlocking {
            val mini = TestFiles.resource("fixtures/mini.epub").readBytes()
            // Neither fits into the piece that is asked for first.
            val longer = listOf(epub(comment = "x".repeat(50_000)), epub(more = 400))
            for (bytes in listOf(epub(), epub(stored = true), epub(comment = "made by hand"), mini) + longer) {
                val index = ZipIndex.read(Patchy(bytes))!!
                ZipFile(here(bytes)).use { zip ->
                    val entries = zip.entries().toList()
                    assertEquals(entries.map { it.name }.toSet(), index.keys)
                    for (entry in entries) {
                        val span = index.getValue(entry.name)
                        val header = bytes.copyOfRange(span.from.toInt(), span.from.toInt() + 4)
                        assertArrayEquals(entry.name, byteArrayOf(0x50, 0x4b, 3, 4), header)
                        assertTrue(entry.name, span.length >= 30 + entry.name.length + entry.compressedSize)
                    }
                }
                val all = index.values.maxOf { it.until } - index.values.minOf { it.from }
                assertEquals("nothing twice", index.values.sumOf { it.length }, all)
            }
        }

    @Test fun `a zip that is not a plain one is left alone`() =
        runBlocking {
            val plain = epub()
            assertNull("something in front of it", ZipIndex.read(Patchy(ByteArray(100) + plain)))
            assertNull("no zip", ZipIndex.read(Patchy(Random(2).nextBytes(5_000))))
            assertNull("too short", ZipIndex.read(Patchy(ByteArray(10))))
            val end = plain.size - 22
            assertNull("a directory that is elsewhere", ZipIndex.read(Patchy(plain.copyOf().also { it[end + 17] = 1 })))
            assertNull("more entries than it has", ZipIndex.read(Patchy(plain.copyOf().also { it[end + 10] = 99 })))
            assertNull("fewer entries than it has", ZipIndex.read(Patchy(plain.copyOf().also { it[end + 10]-- })))
        }

    /** Where the directory of [zip] says something of its entry [name]: the record's place in the file. */
    private fun recordOf(
        zip: ByteArray,
        name: String,
    ): Int {
        val wanted = name.toByteArray()
        return (0 until zip.size - 46 - wanted.size).single { at ->
            zip[at] == 0x50.toByte() && zip[at + 1] == 0x4b.toByte() && zip[at + 2] == 1.toByte() && zip[at + 3] == 2.toByte() &&
                wanted.indices.all { zip[at + 46 + it] == wanted[it] }
        }
    }

    @Test fun `entries that lie over each other are not read one by one`() =
        runBlocking {
            val zip = epub()
            val record = recordOf(zip, "OEBPS/text/chapter 7.xhtml")
            // Its bytes would end in the middle of the next chapter, which has not come when it is read.
            zip[record + 21] = (zip[record + 21] + 1).toByte()
            assertNull(ZipIndex.read(Patchy(zip)))
        }

    @Test fun `a directory out of all proportion is not taken into memory`() =
        runBlocking {
            val bytes = ByteArray(9_000_000)
            val end = java.nio.ByteBuffer
                .wrap(bytes, bytes.size - 22, 22)
                .order(java.nio.ByteOrder.LITTLE_ENDIAN)
            end
                .putInt(0x06054b50)
                .putInt(0)
                .putShort(60_000.toShort())
                .putShort(60_000.toShort())
                .putInt(bytes.size - 22)
                .putInt(0)
                .putShort(0)
            val parts = Patchy(bytes)
            assertNull(ZipIndex.read(parts))
            assertTrue("asked for ${parts.came}", parts.came.sumOf { it.length } < 100_000)
        }

    @Test fun `of thousands of style sheets only some are asked for ahead`() {
        val index = (0 until 5_000).associate { "s$it.css" to Span(it * 100_000L, it * 100_000L + 50) } + ("c.xhtml" to Span(1, 9))
        val wanted = EpubAhead.wanted(index, "c.xhtml")
        assertEquals(Span(1, 9), wanted.first())
        assertTrue("${wanted.size}", wanted.size in 10..100)
    }

    @Test fun `a file whose name is not in the index is waited for without a dead end`() {
        // The book is recognised by files that are read while the file cannot be moved.
        val zip = epub().also { it[it.size - 22 + 10]-- }
        val parts = Patchy(zip)
        val book = runBlocking { withTimeout(20_000) { ReadiumBook.open(context, parts.file, BookFormat.Epub, parts) } }
        (book as? Try.Success)?.value?.let {
            assertNotNull(it.read("OEBPS/text/chapter 7.xhtml"))
            it.close()
        }
    }

    @Test fun `a book opened in parts is the book, and its pictures have not come yet`() {
        for (bytes in listOf(epub(), epub(stored = true), TestFiles.resource("fixtures/mini.epub").readBytes())) {
            val whole = open(here(bytes))
            val parts = Patchy(bytes)
            val arriving = open(parts.file, parts)
            assertEquals(whole.title, arriving.title)
            assertEquals(whole.toc, arriving.toc)
            assertEquals("the places in it are the same", whole.positionCount, arriving.positionCount)
            if (bytes.size > 1_000_000) {
                assertTrue("came: ${parts.came.sumOf { it.length }} of ${bytes.size}", parts.came.sumOf { it.length } < bytes.size / 4)
                val picture = runBlocking { ZipIndex.read(Patchy(bytes)) }!!.getValue("OEBPS/img/p 6.jpg")
                val there = parts.file.readBytes().copyOfRange(picture.from.toInt(), picture.until.toInt())
                assertTrue("a picture nobody looked at", there.all { it == 0.toByte() })
            }
            for (link in whole.publication.readingOrder + whole.publication.resources) {
                val path = link.url().path!!
                assertArrayEquals(path, whole.read(path), arriving.read(path))
            }
            arriving.close()
            whole.close()
        }
    }

    @Test fun `a book whose zip cannot be made out is waited for as a whole`() {
        val parts = Patchy(ByteArray(100) + epub())
        val arriving = open(parts.file, parts)
        assertTrue(Span(0, parts.size) in parts.came)
        assertNotNull(arriving.read("OEBPS/text/chapter 7.xhtml"))
        arriving.close()
    }

    @Test fun `what the first page needs is asked for at once, the chapter that was read first of all`() =
        runBlocking {
            val parts = Patchy(epub())
            EpubAhead.prepare(parts) { "OEBPS/text/chapter 7.xhtml" }
            val index = ZipIndex.read(parts)!!
            // TCP begins slowly: what everything else waits for is little.
            assertTrue("first: ${parts.asked.take(2)}", parts.asked.take(2).sumOf { it.length } <= 32 * 1024)
            val wanted = parts.asked.drop(2)
            assertEquals(index["OEBPS/text/chapter 7.xhtml"], wanted.first())
            for (name in listOf("META-INF/container.xml", "OEBPS/content.opf", "OEBPS/nav.xhtml", "OEBPS/style.css")) {
                assertTrue(name, index[name] in wanted)
            }
            assertEquals("nothing else", 5, wanted.size)
        }

    @Test fun `a book that was not read yet has its beginning asked for, beside the rest of a long directory`() =
        runBlocking {
            val parts = Patchy(epub(more = 400))
            EpubAhead.prepare(parts) { null }
            assertEquals(Span(0, 64 * 1024), parts.asked[2])
            val index = ZipIndex.read(Patchy(epub(more = 400)))!!
            assertTrue(index["OEBPS/content.opf"] in parts.asked)
        }

    @Test fun `closing the book lets go of a page that waits for a part`() =
        runBlocking {
            val parts = Patchy(epub())
            val book = open(parts.file, parts)
            parts.held = CompletableDeferred()
            val page = async(Dispatchers.IO) { book.read("OEBPS/text/chapter 9.xhtml") }
            delay(200)
            assertFalse("it waits", page.isCompleted)
            book.close()
            assertNull(withTimeout(5_000) { page.await() })
        }
}
