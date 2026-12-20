package app.moreader.feature.reader

/** What a tap on the page asks the reader to do (`pageActions.ts` of the web client). */
enum class PageAction {
    Previous,
    Next,
    ToggleChrome,
}

/**
 * The outer quarters of the page turn it, the middle half shows or hides the bars. With
 * [rtl] (right-to-left books) the left quarter goes forward.
 */
fun tapAction(
    x: Float,
    width: Float,
    rtl: Boolean,
): PageAction {
    if (width <= 0f) return PageAction.ToggleChrome
    val f = x / width
    return when {
        f < 0.25f -> if (rtl) PageAction.Next else PageAction.Previous
        f > 0.75f -> if (rtl) PageAction.Previous else PageAction.Next
        else -> PageAction.ToggleChrome
    }
}
