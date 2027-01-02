package app.moreader.feature.reader.picture

/** A picture of the book that was tapped (ADR 0039). [load] reads its bytes from the book; null: they cannot be had. */
class TappedPicture(
    /** The book's words for it, when it has any. */
    val alt: String?,
    val load: suspend () -> ByteArray?,
)

/** A picture smaller than this on both sides is decoration (an ornament, a drop cap): a tap on it turns the page. */
const val MIN_PICTURE_DP = 48f

fun isWorthEnlarging(
    widthDp: Float,
    heightDp: Float,
): Boolean = widthDp >= MIN_PICTURE_DP || heightDp >= MIN_PICTURE_DP
