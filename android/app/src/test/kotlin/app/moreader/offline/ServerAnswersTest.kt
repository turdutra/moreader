package app.moreader.offline

import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.net.AuthState
import app.moreader.data.net.BoundedDns
import app.moreader.data.net.HttpTimeouts
import app.moreader.data.net.Reachability
import app.moreader.data.net.ServerProblem
import app.moreader.support.Broken
import app.moreader.support.FakeServer
import app.moreader.support.Json
import app.moreader.support.TestHttp
import app.moreader.support.expectThrows
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import okhttp3.Dns
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.io.IOException
import java.net.InetAddress
import java.net.NoRouteToHostException
import java.net.UnknownHostException
import java.security.cert.CertificateException
import javax.net.ssl.SSLHandshakeException

/** What counts as "the server cannot be reached", and coming back from it (ADR 0015). */
class ServerAnswersTest {
    private val fake = FakeServer()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var http: TestHttp
    private lateinit var reachability: Reachability

    @Before fun setUp() {
        fake.json("GET", "/api/v1/info", Json.SERVER_INFO)
        fake.start()
        reachability =
            Reachability(
                scope,
                // The real probe, through MoreaderApi: it is tried although other reads fail at once meanwhile.
                probe = { http.api(fake.baseUrl).info().let { true } },
                failFastMs = 60_000,
                delaysMs = listOf(50),
                settleMs = 50,
            )
        http = TestHttp(listOf(fake.baseUrl), HttpTimeouts(callMs = 1_000, readMs = 1_000), reachability)
        http.auth.credentials = AuthState.Credentials(fake.baseUrl, "tok")
    }

    @After fun tearDown() {
        scope.cancel()
        fake.stop()
    }

    private suspend fun unreachableThenBack(
        name: String,
        break_: () -> Unit,
        mend: () -> Unit,
    ) {
        val before = reachability.recoveries.value
        break_()
        val error = runCatching { http.api(fake.baseUrl).info() }.exceptionOrNull()
        assertTrue("$name: $error", error is IOException)
        // Confirmed by /info, which fails too.
        withTimeout(10_000) { reachability.online.first { !it } }
        mend()
        // Nothing else asks: the probe notices by itself.
        withTimeout(10_000) { reachability.recoveries.first { it > before } }
        assertTrue(name, reachability.online.value)
    }

    @Test fun `every answer that is not the server's means unreachable, and it comes back by itself`() =
        runBlocking {
            for (mode in Broken.entries) {
                unreachableThenBack(mode.name, { fake.broken = mode }, { fake.broken = null })
            }
            for (fault in listOf(NoRouteToHostException(), UnknownHostException(), SSLHandshakeException("bad certificate"))) {
                unreachableThenBack(
                    fault.javaClass.simpleName,
                    {
                        http.client.connectionPool.evictAll()
                        http.down = fault
                    },
                    { http.down = null },
                )
            }
        }

    @Test fun `one endpoint that answers 502 or a web 404 leaves the app online and reloads nothing`() =
        runBlocking {
            fake.on("GET", "/api/v1/works") { Broken.BadGateway.answer() }
            fake.on("GET", "/api/v1/series") {
                MockResponse
                    .Builder()
                    .code(404)
                    .body("no such page")
                    .build()
            }
            repeat(3) {
                expectThrows<IOException> { http.api(fake.baseUrl).listWorks(10, 0, null, null) }
                expectThrows<IOException> { http.api(fake.baseUrl).series(10, 0, null) }
            }
            delay(500)
            assertTrue(reachability.online.value)
            assertEquals(0, reachability.recoveries.value)
        }

    @Test fun `a bad certificate and a server name that does not exist have their own words`() =
        runBlocking {
            var othersResolve = false
            val named = Reachability(scope, probe = { false }, delaysMs = listOf(50), otherNamesResolve = { othersResolve })
            named.suspect(SSLHandshakeException("handshake").apply { initCause(CertificateException("expired")) })
            withTimeout(10_000) { named.problem.first { it == ServerProblem.Certificate } }

            named.reset()
            named.suspect(UnknownHostException("books.example"))
            delay(300)
            assertNull("no network at all says nothing about the address", named.problem.value)
            othersResolve = true
            withTimeout(10_000) { named.problem.first { it == ServerProblem.UnknownHost } }
            named.reached()
            assertNull(named.problem.value)
        }

    @Test fun `our own JSON errors are answers, whatever their status`() =
        runBlocking {
            for (code in listOf(401, 403, 404, 500, 503)) {
                fake.json("GET", "/api/v1/info", """{"error":"e$code","message":"m"}""", code = code)
                val error = expectThrows<ApiException> { http.api(fake.baseUrl).info() }
                assertEquals(code, error.status)
                assertTrue(reachability.online.value)
            }
        }

    @Test fun `JSON of another shape is a version mismatch, other text is not the server`() =
        runBlocking {
            fake.json("GET", "/api/v1/info", """{"unexpected":1}""")
            expectThrows<BadResponseException> { http.api(fake.baseUrl).info() }
            fake.json("GET", "/api/v1/info", "OK")
            val error = expectThrows<IOException> { http.api(fake.baseUrl).info() }
            assertTrue(error.message!!.contains("cannot be reached"))
        }

    @Test fun `while just unreachable a read fails at once`() =
        runBlocking {
            val slow = Reachability(scope, probe = { false }, failFastMs = 60_000, delaysMs = listOf(60_000))
            val other = TestHttp(listOf(fake.baseUrl), reachability = slow)
            other.auth.credentials = AuthState.Credentials(fake.baseUrl, "tok")
            other.down = NoRouteToHostException()
            expectThrows<IOException> { other.api(fake.baseUrl).me() }
            withTimeout(10_000) { slow.online.first { !it } }
            other.down = null
            val asked = fake.requests.size
            expectThrows<IOException> { other.api(fake.baseUrl).me() }
            assertEquals("not even tried", asked, fake.requests.size)
            slow.retryNow()
            runCatching { other.api(fake.baseUrl).me() }
            assertEquals(asked + 1, fake.requests.size)
        }

    @Test fun `a resolver that never answers does not hold a request`() {
        val stuck =
            object : Dns {
                override fun lookup(hostname: String): List<InetAddress> {
                    Thread.sleep(30_000)
                    return emptyList()
                }
            }
        val started = System.currentTimeMillis()
        val error = runCatching { BoundedDns(stuck, timeoutMs = 200).lookup("books.example") }.exceptionOrNull()
        assertTrue(error is UnknownHostException)
        assertTrue(System.currentTimeMillis() - started < 5_000)
    }
}
