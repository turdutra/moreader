package app.moreader.update

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.content.pm.Signature
import android.os.Build
import androidx.core.content.pm.PackageInfoCompat
import java.io.File
import java.security.MessageDigest

/** What Android knows about the installed app and about an APK file. */
interface PackageInfos {
    fun installed(): PackageInfo

    fun archive(file: File): PackageInfo?
}

class AndroidPackageInfos(
    private val context: Context,
) : PackageInfos {
    override fun installed(): PackageInfo = context.packageManager.getPackageInfo(context.packageName, flags())

    override fun archive(file: File): PackageInfo? = context.packageManager.getPackageArchiveInfo(file.path, flags())

    // GET_SIGNATURES as well: before Android 9 it is the only way, and some later versions leave
    // signingInfo empty for an APK file.
    @Suppress("DEPRECATION")
    private fun flags(): Int =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            PackageManager.GET_SIGNING_CERTIFICATES or PackageManager.GET_SIGNATURES
        } else {
            PackageManager.GET_SIGNATURES
        }
}

/**
 * Is this file an update of this app? The same package, signed with the same certificate(s) and a higher
 * versionCode. Android checks the signature again when it installs; this says so before asking it, in words.
 */
object ApkVerifier {
    /** Null when the APK may be installed. */
    fun check(
        archive: PackageInfo?,
        installed: PackageInfo,
    ): UpdateError? {
        if (archive == null) return UpdateError.NotAPackage
        if (archive.packageName != installed.packageName) return UpdateError.WrongPackage
        val theirs = signers(archive)
        val ours = signers(installed)
        if (ours.isEmpty() || theirs != ours) return UpdateError.WrongSignature
        if (PackageInfoCompat.getLongVersionCode(archive) <= PackageInfoCompat.getLongVersionCode(installed)) {
            return UpdateError.NotNewer
        }
        return null
    }

    /** The SHA-256 of every certificate the package is signed with. */
    @Suppress("DEPRECATION")
    private fun signers(info: PackageInfo): Set<String> {
        val current: Array<Signature>? =
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) info.signingInfo?.apkContentsSigners else null
        val certificates = current?.takeIf { it.isNotEmpty() } ?: info.signatures
        return certificates
            .orEmpty()
            .map { MessageDigest.getInstance("SHA-256").digest(it.toByteArray()).toHex() }
            .toSet()
    }
}
