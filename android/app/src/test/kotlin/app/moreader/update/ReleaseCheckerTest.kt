package app.moreader.update

import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ReleaseCheckerTest {
    private val github = FakeGitHub()
    private val checker = ReleaseChecker(github.http, "0.1.9", listOf("arm64-v8a", "armeabi-v7a"), github.latest)

    @After fun tearDown() = github.stop()

    private fun check() = runBlocking { checker.check() }

    @Test fun `a newer release is offered, and the request says nothing personal`() {
        github.release("v0.1.10")
        val found = check() as CheckResult.Available
        assertEquals("0.1.10", found.update.version.toString())
        assertEquals("Fixes.", found.update.notes)
        val request = github.requests("/latest").single()
        assertEquals("moreader-test", request.headers["User-Agent"])
        assertNull(request.headers["Authorization"])
        assertEquals("application/vnd.github+json", request.headers["Accept"])
    }

    @Test fun `the same, older, draft and pre-releases are nothing new`() {
        listOf("v0.1.9", "v0.1.8").forEach {
            github.release(it)
            assertEquals(it, CheckResult.UpToDate, check())
        }
        github.release("v0.2.0", draft = true)
        assertEquals(CheckResult.UpToDate, check())
        github.release("v0.2.0", prerelease = true)
        assertEquals(CheckResult.UpToDate, check())
        github.release("v0.2.0-rc1")
        assertEquals(CheckResult.UpToDate, check())
    }

    @Test fun `a release whose file for this device is not there yet does not use up the day`() {
        github.release("v0.2.0", abi = "armeabi-v7a")
        assertEquals(CheckResult.Failed(UpdateError.NoApkForDevice, counts = false), check())
    }

    @Test fun `a device that releases are not built for is told, once a day`() {
        github.release("v0.2.0")
        val x86 = ReleaseChecker(github.http, "0.1.9", listOf("x86_64", "x86"), github.latest)
        assertEquals(CheckResult.Failed(UpdateError.NoApkForDevice), runBlocking { x86.check() })
    }

    @Test fun `GitHub's refusals are told apart`() {
        github.server.on("GET", "/latest") {
            MockResponse
                .Builder()
                .code(403)
                .addHeader("x-ratelimit-remaining", "0")
                .build()
        }
        assertEquals(CheckResult.Failed(UpdateError.RateLimited), check())
        github.server.json("GET", "/latest", "{}", code = 404)
        assertEquals(CheckResult.Failed(UpdateError.NoRelease), check())
        github.server.json("GET", "/latest", "{}", code = 500)
        assertEquals(CheckResult.Failed(UpdateError.Server), check())
        github.server.json("GET", "/latest", "<html>")
        assertEquals(CheckResult.Failed(UpdateError.Server), check())
    }

    @Test fun `no network is offline, and does not use up the day`() {
        github.stop()
        assertEquals(CheckResult.Failed(UpdateError.Offline, counts = false), check())
    }
}
