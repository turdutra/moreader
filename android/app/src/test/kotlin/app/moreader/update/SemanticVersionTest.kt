package app.moreader.update

import app.moreader.BuildConfig
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SemanticVersionTest {
    private fun version(text: String) = SemanticVersion.parse(text)!!

    @Test fun `versions compare by number, not by letter`() {
        assertTrue(version("0.1.10") > version("0.1.9"))
        assertTrue(version("0.10.0") > version("0.9.9"))
        assertTrue(version("1.0.0") > version("0.99.99"))
        assertEquals(version("v0.1.4"), version("0.1.4"))
    }

    @Test fun `pre-releases and anything else are not versions`() {
        listOf("0.2.0-rc1", "v0.2.0-beta.2", "0.2", "0.2.0.1", "latest", "", "0.2.0+build").forEach {
            assertNull(it, SemanticVersion.parse(it))
        }
    }

    @Test fun `the versionCode grows with every release and stays within Android's limit`() {
        val codes =
            listOf("0.1.0", "0.1.4", "0.1.9", "0.1.10", "0.1.99", "0.2.0", "0.99.99", "1.0.0", "209.99.99")
                .map { version(it).baseVersionCode }
        assertEquals(codes.sorted().distinct(), codes)
        // with the ABI digit of the split APKs
        assertTrue(codes.last() * 10L + 2 < 2_100_000_000L)
        // the APKs released before had 1 * 10 + abi
        assertTrue(codes.first() * 10 + 1 > 12)
    }

    @Test fun `a release candidate is numbered between the release before and its own`() {
        fun code(name: String) = SemanticVersion.versionCodeOf(name)!!
        val inOrder =
            listOf("0.1.4", "0.1.5-rc.1", "0.1.5-rc.2", "0.1.5", "0.1.99", "0.2.0-rc.1", "0.2.0", "0.99.99", "1.0.0-rc.1", "1.0.0")
        assertEquals(inOrder.map(::code).sorted().distinct(), inOrder.map(::code))
        assertEquals(10_401, code("0.1.5-rc1"))
        listOf("0.1.5-beta", "0.1.5-rc.0", "0.1.5-rc.100", "0.1.100", "v0.1.5").forEach {
            assertNull(it, SemanticVersion.versionCodeOf(it))
        }
    }

    @Test fun `a release candidate is offered its release, not the one before`() {
        assertTrue(version("0.1.5").isNewerThan("0.1.5-rc.1"))
        assertTrue(version("0.1.6").isNewerThan("0.1.5-rc.1"))
        assertFalse(version("0.1.4").isNewerThan("0.1.5-rc.1"))
        assertFalse(version("0.1.5").isNewerThan("0.1.5"))
        assertFalse(version("0.1.5").isNewerThan("nonsense"))
    }

    @Test fun `the build script numbers this build as the app would`() {
        // BuildConfig has the code of one of the split APKs: the base code followed by the ABI digit.
        assertEquals(SemanticVersion.versionCodeOf(BuildConfig.VERSION_NAME), BuildConfig.VERSION_CODE / 10)
    }
}
