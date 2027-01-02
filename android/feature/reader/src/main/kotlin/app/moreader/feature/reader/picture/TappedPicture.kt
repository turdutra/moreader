package app.moreader.feature.reader.picture

import app.moreader.feature.reader.PageAction

/** A picture of the book that was tapped (ADR 0039). [load] reads its bytes from the book; null: they cannot be had. */
class TappedPicture(
    /** The book's words for it, when it has any. */
    val alt: String?,
    val load: suspend () -> ByteArray?,
)

/** A picture smaller than this either way is decoration (an ornament, a rule, a drop cap): a tap on it turns the page. */
const val MIN_PICTURE_DP = 48f

/** A picture this wide, as a share of the page, leaves no room beside it to turn the page. */
private const val PAGE_WIDE = 0.8f

fun isWorthEnlarging(
    widthDp: Float,
    heightDp: Float,
): Boolean = widthDp >= MIN_PICTURE_DP && heightDp >= MIN_PICTURE_DP

/**
 * Whether a tap on a picture opens it. One that fills the page (a cover) still turns the page when its outer quarters are
 * tapped, as on the web. [action] is what the tap would do without a picture there.
 */
internal fun tapOpensPicture(
    action: PageAction,
    pictureWidth: Float,
    pageWidth: Float,
): Boolean = action == PageAction.ToggleChrome || pageWidth <= 0 || pictureWidth / pageWidth < PAGE_WIDE
