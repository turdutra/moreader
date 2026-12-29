package app.moreader.update

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class InstallProfileTest {
    @get:Rule val folder = TemporaryFolder()

    private val version = SemanticVersion.parse("0.4.0")!!

    private fun asset(
        name: String,
        size: Long = 20_000,
        digest: String? = "sha256:" + "a".repeat(64),
    ) = GitHubAsset(name, size, digest, "https://github.com/x/$name")

    private val release =
        GitHubRelease(
            "v0.4.0",
            assets =
                listOf(
                    asset("moreader-0.4.0-arm64-v8a.apk"),
                    asset("moreader-0.4.0-arm64-v8a-api28.dm"),
                    asset("moreader-0.4.0-arm64-v8a-api31.dm"),
                    asset("moreader-0.4.0-armeabi-v7a-api31.dm"),
                ),
        )

    private fun chosen(
        sdk: Int,
        abi: String = "arm64-v8a",
        from: GitHubRelease = release,
    ) = from.profileFor(version, listOf(abi), sdk)?.name

    @Test fun `a phone gets the profile of its processor in the format of its Android`() {
        assertNull("Android 8 takes none", chosen(27))
        assertEquals("moreader-0.4.0-arm64-v8a-api28.dm", chosen(28))
        assertEquals("moreader-0.4.0-arm64-v8a-api28.dm", chosen(30))
        assertEquals("moreader-0.4.0-arm64-v8a-api31.dm", chosen(31))
        assertEquals("moreader-0.4.0-arm64-v8a-api31.dm", chosen(37))
        assertEquals("moreader-0.4.0-armeabi-v7a-api31.dm", chosen(37, "armeabi-v7a"))
        assertNull(chosen(28, "armeabi-v7a"))
    }

    @Test fun `a release without one, or with one that cannot be checked, is installed without`() {
        assertNull(chosen(37, from = GitHubRelease("v0.4.0", assets = release.assets.take(1))))
        assertNull(chosen(37, from = GitHubRelease("v0.4.0", assets = listOf(asset("moreader-0.4.0-arm64-v8a-api31.dm", digest = null)))))
        assertNull(chosen(37, from = GitHubRelease("v0.4.0", assets = listOf(asset("moreader-0.4.0-arm64-v8a-api31.dm", 5_000_000)))))
        assertNull(chosen(37, from = GitHubRelease("v0.4.0", assets = listOf(asset("moreader-0.3.0-arm64-v8a-api31.dm")))))
    }

    private fun zip(vararg entries: Pair<String, String>): File =
        folder.newFile().apply {
            ZipOutputStream(outputStream()).use { out ->
                for ((name, text) in entries) {
                    out.putNextEntry(ZipEntry(name))
                    out.write(text.toByteArray(Charsets.US_ASCII))
                }
            }
        }

    @Test fun `only a zip with a profile and nothing else is handed to Android`() {
        assertTrue(isInstallProfile(zip("primary.prof" to "pro\u0000015\u0000rest", "primary.profm" to "prm")))
        assertFalse("no profile", isInstallProfile(zip("primary.profm" to "prm")))
        assertFalse("something else in it", isInstallProfile(zip("primary.prof" to "pro\u0000015\u0000", "classes.vdex" to "x")))
        assertFalse("not a profile", isInstallProfile(zip("primary.prof" to "what")))
        assertFalse("not a zip", isInstallProfile(folder.newFile().apply { writeText("<html>") }))
        assertFalse("not there", isInstallProfile(File(folder.root, "missing")))
    }
}
