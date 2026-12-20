package app.moreader.net

import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The cleartext rule (only hosts the user confirmed) lives in one OkHttpClient. The platform's own
 * network security config allows cleartext, so code that opens connections some other way would
 * bypass the rule. This fails if main code does.
 */
class StrayNetworkingTest {
    private val forbidden =
        listOf(
            "HttpURLConnection",
            "openConnection(",
            "java.net.URL(",
            "URL(\"",
            "OkHttpClient(",
            "OkHttpClient.Builder(",
            "HttpsURLConnection",
            "android.net.http.",
        )

    @Test fun `only the HTTP factory builds network clients`() {
        val root = File("src/main/kotlin")
        assertTrue("run from the app module: ${File(".").absolutePath}", root.isDirectory)
        val offenders =
            root
                .walkTopDown()
                .filter { it.isFile && it.extension == "kt" && it.name != "Http.kt" }
                .flatMap { file ->
                    file
                        .readLines()
                        .withIndex()
                        .filter { (_, line) -> !line.trimStart().startsWith("//") && forbidden.any { it in line } }
                        .map { (i, line) -> "${file.relativeTo(root)}:${i + 1}: ${line.trim()}" }
                }.toList()
        assertTrue("network access outside data/net/Http.kt:\n" + offenders.joinToString("\n"), offenders.isEmpty())
    }
}
