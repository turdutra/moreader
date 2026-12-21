package app.moreader.support

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** A test that picks another Application would skip the clean-up that keeps the UI tests after it working. */
class TestApplicationsTest {
    private val chosen = Regex("""application\s*=\s*([A-Za-z0-9_.]+)::class""")
    private val allowed = setOf("PlainTestApplication", "TestMoreaderApplication")

    @Test fun `every test runs with an application that runs the queued main work`() {
        val tests = File("src/test/kotlin")
        assertTrue("run from the app module: ${File(".").absolutePath}", tests.isDirectory)
        val others =
            tests
                .walkTopDown()
                .filter { it.isFile && it.extension == "kt" }
                .flatMap { file ->
                    chosen
                        .findAll(file.readText())
                        .map { it.groupValues[1] }
                        .filterNot { it in allowed }
                        .map { "${file.name}: $it" }
                }.toList()
        assertEquals("use PlainTestApplication (see TestApplications.kt)", emptyList<String>(), others)
        val defaults = File("src/test/resources/robolectric.properties").readText()
        assertTrue(defaults, "application=app.moreader.support.TestMoreaderApplication" in defaults)
    }
}
