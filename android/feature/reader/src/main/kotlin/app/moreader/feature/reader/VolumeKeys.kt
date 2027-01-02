package app.moreader.feature.reader

import android.view.KeyEvent

/**
 * The volume keys while an ebook is open: the activity hands its key events here first, as the page inside a web view
 * would not pass them on. The reader that is on screen sets [handler] when they turn pages.
 */
object ReaderKeys {
    /** True: the key was used, and the phone does not change its volume. */
    var handler: ((KeyEvent) -> Boolean)? = null

    fun handle(event: KeyEvent): Boolean = handler?.invoke(event) == true
}

/**
 * What a volume key does: a page turn, or (null) its own work. While the book is read aloud or something plays, the keys
 * are the volume.
 */
internal fun volumeTurn(
    keyCode: Int,
    enabled: Boolean,
    playing: Boolean,
): PageTurn? =
    when {
        !enabled || playing -> null
        keyCode == KeyEvent.KEYCODE_VOLUME_DOWN -> PageTurn.Forward
        keyCode == KeyEvent.KEYCODE_VOLUME_UP -> PageTurn.Back
        else -> null
    }

internal enum class PageTurn {
    Forward,
    Back,
}
