package app.moreader.support

import android.graphics.Bitmap
import java.io.ByteArrayOutputStream

/** A picture that can really be decoded, of at least [bytes] bytes (what follows the end of a PNG is not looked at). */
fun picture(
    width: Int = 128,
    height: Int = 192,
    bytes: Int = 0,
): ByteArray {
    val png = ByteArrayOutputStream()
    Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).compress(Bitmap.CompressFormat.PNG, 100, png)
    return png.toByteArray().let { it.copyOf(maxOf(it.size, bytes)) }
}
