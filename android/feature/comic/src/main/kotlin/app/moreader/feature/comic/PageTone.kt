package app.moreader.feature.comic

/**
 * Brightness, warmth and grey as one 4x5 colour matrix, applied while the page is drawn. It is what the web reader's
 * `filter: grayscale(1) brightness(b) sepia(a)` does (the matrices of CSS Filter Effects). Null: nothing to change.
 * [brightness] is in percent (100: as it is), [warmth] 0 to 100.
 */
internal fun toneMatrix(brightness: Int, warmth: Int, grey: Boolean): FloatArray? {
    if (brightness == 100 && warmth == 0 && !grey) return null
    var m = floatArrayOf(1f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 1f)
    if (grey) m = floatArrayOf(0.2126f, 0.7152f, 0.0722f, 0.2126f, 0.7152f, 0.0722f, 0.2126f, 0.7152f, 0.0722f)
    val b = brightness / 100f
    m = FloatArray(9) { m[it] * b }
    val s = 1f - warmthAmount(warmth)
    val sepia =
        floatArrayOf(
            0.393f + 0.607f * s, 0.769f - 0.769f * s, 0.189f - 0.189f * s,
            0.349f - 0.349f * s, 0.686f + 0.314f * s, 0.168f - 0.168f * s,
            0.272f - 0.272f * s, 0.534f - 0.534f * s, 0.131f + 0.869f * s,
        )
    val out = FloatArray(9) { i -> (0 until 3).fold(0f) { sum, k -> sum + sepia[i / 3 * 3 + k] * m[k * 3 + i % 3] } }
    return floatArrayOf(
        out[0], out[1], out[2], 0f, 0f,
        out[3], out[4], out[5], 0f, 0f,
        out[6], out[7], out[8], 0f, 0f,
        0f, 0f, 0f, 1f, 0f,
    )
}

/** Warmth 100 is this much of CSS `sepia()`: more would wash the colours out. */
internal fun warmthAmount(warmth: Int): Float = warmth.coerceIn(0, 100) / 200f
