package app.moreader.update

import android.content.pm.PackageInfo
import android.content.pm.Signature
import android.content.pm.SigningInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** What Android says about an app, made by hand. */
@Suppress("DEPRECATION")
fun packageInfo(
    name: String = "app.moreader",
    code: Long = 100_002,
    signer: String = "aa11",
    oldStyle: Boolean = false,
): PackageInfo =
    PackageInfo().apply {
        packageName = name
        versionCode = code.toInt()
        // Before Android 9 there is neither a long versionCode nor signingInfo.
        if (oldStyle) {
            signatures = arrayOf(Signature(signer))
        } else {
            longVersionCode = code
            signingInfo = SigningInfo().also { shadowOf(it).setSignatures(arrayOf(Signature(signer))) }
        }
    }

@RunWith(RobolectricTestRunner::class)
class ApkVerifierTest {
    private val installed by lazy { packageInfo() }

    private fun check(archive: PackageInfo?) = ApkVerifier.check(archive, installed)

    @Test fun `a newer APK of the same app and key passes`() {
        assertNull(check(packageInfo(code = 100_102)))
    }

    @Test fun `anything else is refused, with the reason`() {
        assertEquals(UpdateError.NotAPackage, check(null))
        assertEquals(UpdateError.WrongPackage, check(packageInfo(name = "app.evil", code = 100_102)))
        assertEquals(UpdateError.WrongSignature, check(packageInfo(code = 100_102, signer = "bb22")))
        assertEquals(UpdateError.NotNewer, check(packageInfo(code = 100_002)))
        assertEquals(UpdateError.NotNewer, check(packageInfo(code = 12)))
    }

    @Test fun `an APK with no readable certificate is refused`() {
        val unsigned = packageInfo(code = 100_102).apply { signingInfo = null }
        assertEquals(UpdateError.WrongSignature, check(unsigned))
        assertEquals(UpdateError.WrongSignature, ApkVerifier.check(unsigned, unsigned))
    }

    @Test
    @Config(sdk = [27])
    fun `before Android 9 the old signatures field is compared`() {
        val old = packageInfo(oldStyle = true)
        assertNull(ApkVerifier.check(packageInfo(code = 100_102, oldStyle = true), old))
        assertEquals(UpdateError.WrongSignature, ApkVerifier.check(packageInfo(code = 100_102, signer = "bb22", oldStyle = true), old))
    }
}
