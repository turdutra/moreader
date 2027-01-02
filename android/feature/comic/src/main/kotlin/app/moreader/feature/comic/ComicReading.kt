package app.moreader.feature.comic

import androidx.compose.runtime.compositionLocalOf

/**
 * The app's side of timing what is read (ADR 0039, slice 3), handed down to the reader so that its parameters stay as
 * they are.
 */
data class ComicReading(
    /** The pages on screen (1-based, both the same for a single one) of [Int] in all. */
    val onScreen: (first: Int, last: Int, count: Int) -> Unit = { _, _, _ -> },
    /** "12 min left in book", shown by the page number. */
    val timeLeft: String? = null,
    /** The switch "Show time left", shared with the ebook reader. */
    val showTimeLeft: Boolean = true,
    /** Null leaves the switch out. */
    val onShowTimeLeft: ((Boolean) -> Unit)? = null,
)

val LocalComicReading = compositionLocalOf { ComicReading() }
