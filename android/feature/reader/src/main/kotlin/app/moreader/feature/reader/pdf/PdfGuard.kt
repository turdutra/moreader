package app.moreader.feature.reader.pdf

import java.io.File
import java.io.IOException

/**
 * The new PDF view is the default, so a file it cannot show must not lock its owner out of it (ADR 0039, 9). A small
 * file on the disk says "this book is on screen in the new view". It is removed when the reader is left, and when it
 * goes to the background (Android ending a process that is not looked at is no failure). Found at the next opening, it
 * means the app died with that book open: the book then opens in the simple view, which is said once, until the new one
 * is asked for again. The same when the isolated process that parses the file died.
 *
 * Nothing here says which book: the names are made from the path and the length.
 */
internal class PdfGuard(
    private val dir: File,
) {
    /** How the book is to be opened. */
    data class Verdict(
        /** In the simple view, because the new one failed with this file. */
        val simple: Boolean,
        /** This has not been said yet. */
        val say: Boolean,
    )

    /** Looks at what the last time with [book] left behind; call before [opening]. It counts the notice as said. */
    fun check(book: File): Verdict {
        val open = marker(book, OPEN)
        if (open.exists()) failed(book)
        val failed = marker(book, FAILED)
        if (!failed.exists()) return Verdict(simple = false, say = false)
        val told = marker(book, TOLD)
        val say = !told.exists()
        if (say) write(told)
        return Verdict(simple = true, say = say)
    }

    /** The new view is about to open [book], or is looked at again. */
    fun opening(book: File) = write(marker(book, OPEN))

    /** The reader was left, or is in the background. */
    fun left(book: File) {
        marker(book, OPEN).delete()
    }

    /** The new view does not work with [book]. */
    fun failed(book: File) {
        write(marker(book, FAILED))
        marker(book, TOLD).delete()
        left(book)
    }

    /** The user wants the new view again. */
    fun tryAgain(book: File) {
        marker(book, FAILED).delete()
        marker(book, TOLD).delete()
        left(book)
    }

    private fun marker(
        book: File,
        kind: String,
    ) = File(dir, "${Integer.toHexString(book.absolutePath.hashCode())}-${book.length()}.$kind")

    private fun write(marker: File) {
        try {
            dir.mkdirs()
            marker.createNewFile()
        } catch (_: IOException) {
            // A full disk: the book still opens.
        }
    }

    private companion object {
        const val OPEN = "open"
        const val FAILED = "failed"
        const val TOLD = "told"
    }
}
