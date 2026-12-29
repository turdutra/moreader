package app.moreader.data.net

import okhttp3.Call
import okhttp3.EventListener
import java.io.IOException
import java.util.concurrent.atomic.AtomicInteger

/**
 * Whether anything is on its way over the app's client, to the last byte of its answer: what is only fetched ahead waits
 * until nothing is (ADR 0035).
 */
class LineUse : EventListener.Factory {
    private val calls = AtomicInteger()

    val busy: Boolean get() = calls.get() > 0

    override fun create(call: Call): EventListener =
        object : EventListener() {
            override fun callStart(call: Call) {
                calls.incrementAndGet()
            }

            override fun callEnd(call: Call) {
                calls.decrementAndGet()
            }

            override fun callFailed(
                call: Call,
                ioe: IOException,
            ) {
                calls.decrementAndGet()
            }
        }
}
