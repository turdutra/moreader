package app.moreader.support

import mockwebserver3.MockResponse
import mockwebserver3.RecordedRequest
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit

/**
 * A server far away: every answer takes [delayMs], as over a phone's connection to a server at home (200 ms). For each
 * request it notes the *wave*: 1 for what was asked for before any answer had come, 2 for what was asked for after an
 * answer of the first wave, and so on. The wave of a page is how many round trips one waits for it, whatever the machine
 * that runs the test is doing meanwhile.
 */
class Waves(
    private val fake: FakeServer,
    private val delayMs: Long = 200,
) {
    private val arrived = ConcurrentHashMap<String, Int>()

    @Volatile
    private var answered = 0

    fun json(
        path: String,
        body: String,
        code: Int = 200,
    ) = on(path) { _ -> FakeServer.jsonResponse(body, code) }

    fun on(
        path: String,
        answer: (RecordedRequest) -> MockResponse,
    ) = fake.on("GET", path) { request ->
        val wave = synchronized(this) { answered + 1 }
        arrived.putIfAbsent(path, wave)
        Thread.sleep(delayMs)
        synchronized(this) { answered = maxOf(answered, wave) }
        answer(request)
    }

    /** What was asked for and answered until now does not count. */
    fun restart() =
        synchronized(this) {
            arrived.clear()
            answered = 0
        }

    /** The wave of the first request for [path]; null when it was never asked for. */
    fun of(path: String): Int? = arrived[path]

    /** Waits until [path] is asked for; its wave. */
    fun await(path: String): Int {
        val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(10)
        while (System.nanoTime() < end) {
            arrived[path]?.let { return it }
            Thread.sleep(5)
        }
        throw AssertionError("never asked for: $path; asked for: ${arrived.toSortedMap()}")
    }
}
