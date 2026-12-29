package app.moreader.update

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/** The parts of GitHub's "latest release" answer the updater reads. */
@Serializable
data class GitHubRelease(
    @SerialName("tag_name") val tagName: String,
    val body: String? = null,
    val draft: Boolean = false,
    val prerelease: Boolean = false,
    val assets: List<GitHubAsset> = emptyList(),
) {
    companion object {
        private val json = Json { ignoreUnknownKeys = true }

        fun parse(text: String): GitHubRelease = json.decodeFromString(serializer(), text)
    }
}

@Serializable
data class GitHubAsset(
    val name: String,
    val size: Long = 0,
    /** `sha256:<hex>`, computed by GitHub when the asset was uploaded. */
    val digest: String? = null,
    @SerialName("browser_download_url") val downloadUrl: String,
)

/** A newer release with an APK for this device. */
data class AvailableUpdate(
    val version: SemanticVersion,
    /** The release notes as plain text. */
    val notes: String,
    val asset: GitHubAsset,
    /** What Android may compile while it installs [asset]; null: the release has none for this phone. */
    val profile: GitHubAsset? = null,
)

private val DIGEST = Regex("sha256:([0-9a-fA-F]{64})")

/** The asset's SHA-256 in lower case, or null when GitHub gave none (such a file is never installed). */
val GitHubAsset.sha256: String?
    get() =
        digest
            ?.let { DIGEST.matchEntire(it) }
            ?.groupValues
            ?.get(1)
            ?.lowercase()

/** The ABIs every release has an APK for (`splits` in `app/build.gradle.kts`). */
private val RELEASED_ABIS = setOf("arm64-v8a", "armeabi-v7a")

/** The APK this device should run: the best of [abis] (`Build.SUPPORTED_ABIS`) that releases are built for. */
fun releasedAbi(abis: List<String>): String? = abis.firstOrNull { it in RELEASED_ABIS }

/**
 * The release's `moreader-<version>-<abi>.apk` for that ABI only. Never a lesser one instead: a 64-bit phone given the
 * 32-bit APK would keep it, as the same version is not offered again.
 */
fun GitHubRelease.apkFor(
    version: SemanticVersion,
    abis: List<String>,
): GitHubAsset? {
    val abi = releasedAbi(abis) ?: return null
    return assets.firstOrNull { it.name == "moreader-$version-$abi.apk" }
}

private const val NOTES_LIMIT = 4_000

/** The markdown of release notes as readable plain text: the marks go, the words stay. */
fun plainNotes(markdown: String): String {
    val text =
        markdown
            .replace("\r", "")
            .replace(Regex("<!--.*?-->", RegexOption.DOT_MATCHES_ALL), "")
            .replace(Regex("""!\[[^\]]*]\([^)]*\)"""), "")
            .replace(Regex("""\[([^\]]+)]\([^)]*\)"""), "$1")
            .replace(Regex("""(?m)^\s{0,3}#{1,6}\s+"""), "")
            .replace(Regex("""(?m)^(\s*)[*+-]\s+"""), "$1• ")
            .replace("**", "")
            .replace("__", "")
            .replace("`", "")
            .replace(Regex("\n{3,}"), "\n\n")
            .trim()
    return if (text.length <= NOTES_LIMIT) text else text.take(NOTES_LIMIT).trimEnd() + "…"
}
