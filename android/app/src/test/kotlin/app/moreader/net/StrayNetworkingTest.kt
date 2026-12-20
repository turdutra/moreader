package app.moreader.net

import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The cleartext rule (only hosts the user confirmed) lives in one OkHttpClient. The platform's own
 * network security config allows cleartext, so code that opens connections some other way would
 * bypass the rule. This fails if main code does: the app's, and the feature modules' (the readers
 * never touch the network: they open files the app downloaded, ADR 0013).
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
        val app = File("src/main/kotlin")
        assertTrue("run from the app module: ${File(".").absolutePath}", app.isDirectory)
        val features = File("../feature")
            .listFiles { f ->
                f.isDirectory
            }.orEmpty()
            .map { File(it, "src/main/kotlin") }
            .filter { it.isDirectory }
        assertTrue("no feature modules found next to the app", features.isNotEmpty())
        val offenders =
            (listOf(app) + features)
                .flatMap { root ->
                    root
                        .walkTopDown()
                        .filter { it.isFile && it.extension == "kt" && it.name != "Http.kt" }
                        .flatMap { file ->
                            file
                                .readLines()
                                .withIndex()
                                .filter { (_, line) -> !line.trimStart().startsWith("//") && forbidden.any { it in line } }
                                .map { (i, line) -> "${file.relativeTo(root.parentFile.parentFile)}:${i + 1}: ${line.trim()}" }
                        }.toList()
                }
        assertTrue("network access outside data/net/Http.kt:\n" + offenders.joinToString("\n"), offenders.isEmpty())
    }
}
