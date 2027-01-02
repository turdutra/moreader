package app.moreader.feature.reader.pdf

import android.os.Build
import android.os.ext.SdkExtensions

/**
 * Whether this phone can run the PDF view of `androidx.pdf` with everything it is there for (ADR 0039, 9). The one place
 * that decides it: where it says no, nothing of this package that touches `androidx.pdf` is called, so its classes are
 * never loaded (the app's minSdk is 26, the library's 28).
 *
 * The library draws pages from API 28, but its text (selection, search, reading it, links) needs the PDF APIs of
 * Android 15, which Android 11 to 14 have only with SDK extension 13 of Android 12 (`areCorePdfApisAvailableInSdk`).
 * Without them the new view would offer nothing the present one does not, so it is not offered.
 */
internal object PdfSupport {
    private const val TEXT_EXTENSION = 13

    fun available(
        sdk: Int = Build.VERSION.SDK_INT,
        extension: () -> Int = ::textExtension,
    ): Boolean = sdk >= Build.VERSION_CODES.R && extension() >= TEXT_EXTENSION

    private fun textExtension(): Int =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            SdkExtensions.getExtensionVersion(Build.VERSION_CODES.S)
        } else {
            0
        }
}
