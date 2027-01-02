package app.moreader.marks

import android.content.Context

/**
 * What `tools/perf.py` asks the test app to do instead of tapping where a button happened to be on one phone. The signed-in
 * app fills it in; only the build type `perf` has something that calls it.
 */
class Steering(
    /** Opens an item as the "Read" button does; false when the app has no reader for [kind] (`epub`, `comic`, ...). */
    val open: (itemId: Long, kind: String) -> Boolean,
    /** Goes to a tab as its button does: `library`, `journal` or `menu`. */
    val tab: (name: String) -> Unit,
    val back: () -> Unit,
    /** Drops what is kept of `pages` or `books`, as if they had never been opened on this phone. */
    val forget: suspend (context: Context, what: String) -> Unit,
    /** The items this phone knows: id, kind and pages, no titles. */
    val items: suspend () -> List<String>,
)

/** "Listen" of the ebook on screen, for `tools/perf.py`: the reader fills it in. */
class VoiceSteering(
    /** False when there is none for this book, or not yet. */
    val listen: () -> Boolean,
    /** Pauses, or goes on. */
    val toggle: () -> Unit,
)
