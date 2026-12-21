package app.moreader.update

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GitHubReleaseTest {
    private val release =
        GitHubRelease.parse(
            javaClass.classLoader!!.getResource("update/latest_release.json")!!.readText(),
        )
    private val version = SemanticVersion(0, 1, 10)

    @Test fun `GitHub's answer is read, digest included`() {
        assertEquals("v0.1.10", release.tagName)
        assertEquals(false, release.draft)
        assertEquals(false, release.prerelease)
        val arm64 = release.assets.first()
        assertEquals("moreader-0.1.10-arm64-v8a.apk", arm64.name)
        assertEquals(41234567L, arm64.size)
        assertEquals("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08", arm64.sha256)
        assertNull(release.assets[1].sha256)
    }

    @Test fun `a digest that is not a sha256 counts as none`() {
        listOf("sha512:" + "a".repeat(128), "sha256:abc", "a".repeat(64), "sha256:" + "g".repeat(64)).forEach {
            assertNull(it, GitHubAsset("x", digest = it, downloadUrl = "https://example.org").sha256)
        }
    }

    @Test fun `the APK of the device's best released ABI is chosen, and no lesser one in its place`() {
        fun name(vararg abis: String) = release.apkFor(version, abis.toList())?.name
        assertEquals("moreader-0.1.10-arm64-v8a.apk", name("arm64-v8a", "armeabi-v7a", "armeabi"))
        assertEquals("moreader-0.1.10-armeabi-v7a.apk", name("armeabi-v7a", "armeabi"))
        assertEquals("moreader-0.1.10-armeabi-v7a.apk", name("x86_64", "armeabi-v7a"))
        assertNull(name("x86_64", "x86"))
        assertNull(release.apkFor(SemanticVersion(0, 1, 11), listOf("arm64-v8a")))
        // Its arm64 file not attached yet: a 64-bit phone waits rather than take the 32-bit one.
        val half = release.copy(assets = release.assets.filterNot { "arm64" in it.name })
        assertNull(half.apkFor(version, listOf("arm64-v8a", "armeabi-v7a")))
        assertEquals("moreader-0.1.10-armeabi-v7a.apk", half.apkFor(version, listOf("armeabi-v7a"))?.name)
    }

    @Test fun `release notes become plain text`() {
        assertEquals(
            "What's Changed\n• In-app updates by @turdutra in #12\n\n" +
                "Full Changelog: https://github.com/turdutra/moreader/compare/v0.1.9...v0.1.10",
            plainNotes(release.body!!),
        )
        assertEquals(4001, plainNotes("x".repeat(10_000)).length)
    }
}
