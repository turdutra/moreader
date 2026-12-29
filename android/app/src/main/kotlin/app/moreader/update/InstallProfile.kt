package app.moreader.update

import android.os.Build
import java.io.File
import java.io.IOException
import java.util.zip.ZipFile

/**
 * The profile that goes with an APK ("dex metadata", `.dm`): what Android compiles ahead of time while it installs, instead
 * of a night later, when the phone is idle on its charger. It is only advice. Without one, or when Android will not have
 * it, the APK is installed as it always was (android/README.md, "Updating the app").
 */
fun GitHubRelease.profileFor(
    version: SemanticVersion,
    abis: List<String>,
    sdk: Int = Build.VERSION.SDK_INT,
): GitHubAsset? {
    // Android takes one in an installation from version 9 on.
    if (sdk < Build.VERSION_CODES.P) return null
    val abi = releasedAbi(abis) ?: return null
    // Its format changes with Android: each file is named after the first version that reads it.
    val name = Regex("${Regex.escape("moreader-$version-$abi")}-api(\\d{2})\\.dm")
    return assets
        .mapNotNull { asset ->
            name
                .matchEntire(asset.name)
                ?.groupValues
                ?.get(1)
                ?.toInt()
                ?.let { it to asset }
        }.filter { (since, _) -> since <= sdk }
        .maxByOrNull { (since, _) -> since }
        ?.second
        ?.takeIf { it.size in 1..MAX_PROFILE_BYTES && it.sha256 != null }
}

/** Ours has 20 KB. */
const val MAX_PROFILE_BYTES = 1L * 1024 * 1024

private const val PROFILE = "primary.prof"
private val ENTRIES = setOf(PROFILE, "primary.profm")
private val MAGIC = "pro\u0000".toByteArray(Charsets.US_ASCII)

/** Whether [file] is what Android expects: a zip with a profile and what belongs to it, and nothing else. */
fun isInstallProfile(file: File): Boolean =
    try {
        ZipFile(file).use { zip ->
            val names = zip
                .entries()
                .asSequence()
                .map { it.name }
                .toList()
            PROFILE in names &&
                names.all { it in ENTRIES } &&
                zip.getInputStream(zip.getEntry(PROFILE)).use { input ->
                    val start = ByteArray(MAGIC.size)
                    input.read(start) == start.size && start.contentEquals(MAGIC)
                }
        }
    } catch (_: IOException) {
        false
    } catch (_: IllegalArgumentException) {
        false
    }
