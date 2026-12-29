package app.moreader.marks

import okhttp3.Call
import okhttp3.Connection
import okhttp3.Dispatcher
import okhttp3.EventListener
import okhttp3.Handshake
import okhttp3.HttpUrl
import okhttp3.Protocol
import okhttp3.Request
import okhttp3.Response
import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Proxy
import java.util.Locale
import java.util.concurrent.atomic.AtomicInteger

/**
 * One line when a request is asked for and one when it is over, with where the time went, in milliseconds:
 * `queue` waiting for one of the client's places, `dns`, `tcp` (one round trip), `tls`, `wait` from the request being
 * sent to the first byte of the answer (one round trip and what the server needs), `body`. `new=1`: over a new connection.
 */
internal class CallMarks(
    private val id: Int,
) : EventListener() {
    private val began = MarkLog.now()
    private var queued: Double? = null
    private var queue = 0.0
    private var from = began
    private var dns = 0.0
    private var tcp = 0.0
    private var tls = 0.0
    private var sent = 0.0
    private var first = 0.0
    private var wait = 0.0
    private var body = 0.0
    private var bytes = 0L
    private var code = 0
    private var attempts = 0
    private var fresh = false
    private var protocol: Protocol? = null

    override fun callStart(call: Call) = MarkLog.write("net.start #$id ${name(call.request())}", began)

    override fun dispatcherQueueStart(
        call: Call,
        dispatcher: Dispatcher,
    ) {
        queued = MarkLog.now()
        MarkLog.write("net.queued #$id running=${dispatcher.runningCallsCount()} waiting=${dispatcher.queuedCallsCount()}")
    }

    override fun dispatcherQueueEnd(
        call: Call,
        dispatcher: Dispatcher,
    ) {
        queue = MarkLog.now() - (queued ?: return)
    }

    override fun dnsStart(
        call: Call,
        domainName: String,
    ) {
        from = MarkLog.now()
    }

    override fun dnsEnd(
        call: Call,
        domainName: String,
        inetAddressList: List<InetAddress>,
    ) {
        dns += MarkLog.now() - from
    }

    override fun connectStart(
        call: Call,
        inetSocketAddress: InetSocketAddress,
        proxy: Proxy,
    ) {
        fresh = true
        attempts++
        from = MarkLog.now()
    }

    override fun secureConnectStart(call: Call) {
        tcp += MarkLog.now() - from
        from = MarkLog.now()
    }

    override fun secureConnectEnd(
        call: Call,
        handshake: Handshake?,
    ) {
        tls += MarkLog.now() - from
        from = MarkLog.now()
    }

    override fun connectEnd(
        call: Call,
        inetSocketAddress: InetSocketAddress,
        proxy: Proxy,
        protocol: Protocol?,
    ) {
        if (tls == 0.0) tcp += MarkLog.now() - from
    }

    override fun connectFailed(
        call: Call,
        inetSocketAddress: InetSocketAddress,
        proxy: Proxy,
        protocol: Protocol?,
        ioe: IOException,
    ) = MarkLog.write("net.refused #$id after=${ms(MarkLog.now() - from)} why=${ioe.javaClass.simpleName}")

    override fun connectionAcquired(
        call: Call,
        connection: Connection,
    ) {
        protocol = connection.protocol()
    }

    override fun requestHeadersEnd(
        call: Call,
        request: Request,
    ) {
        sent = MarkLog.now()
    }

    override fun requestBodyEnd(
        call: Call,
        byteCount: Long,
    ) {
        sent = MarkLog.now()
    }

    override fun responseHeadersStart(call: Call) {
        first = MarkLog.now()
        wait = first - sent
    }

    override fun responseHeadersEnd(
        call: Call,
        response: Response,
    ) {
        code = response.code
    }

    override fun responseBodyEnd(
        call: Call,
        byteCount: Long,
    ) {
        body = MarkLog.now() - first
        bytes = byteCount
    }

    override fun callEnd(call: Call) = over(call, if (call.isCanceled()) "cancelled" else "ok")

    override fun callFailed(
        call: Call,
        ioe: IOException,
    ) = over(call, if (call.isCanceled()) "cancelled" else ioe.javaClass.simpleName)

    private fun over(
        call: Call,
        how: String,
    ) = MarkLog.write(
        "net.end #$id ${name(call.request())} $how code=$code total=${ms(MarkLog.now() - began)} queue=${ms(queue)} " +
            "dns=${ms(dns)} tcp=${ms(tcp)} tls=${ms(tls)} wait=${ms(wait)} body=${ms(body)} bytes=$bytes " +
            "new=${if (fresh) 1 else 0} tries=$attempts over=${protocol ?: "-"}",
    )

    private fun ms(value: Double) = "%.0f".format(Locale.ROOT, value)

    object Factory : EventListener.Factory {
        private val calls = AtomicInteger()

        override fun create(call: Call): EventListener = CallMarks(calls.incrementAndGet())
    }

    companion object {
        /** What may be told of a request: no address, no search, no fingerprint of a file; only our API and its numbers. */
        internal fun name(request: Request): String = "${request.method} ${pathOf(request.url)}"

        private val TOLD = setOf("width", "size", "limit", "offset")
        private val WORD = Regex("[a-z][a-z_-]*|[0-9]+|[0-9a-f]{8}-[0-9a-f-]{27}")

        internal fun pathOf(url: HttpUrl): String {
            val at = url.encodedPath.indexOf(API)
            if (at < 0) return "(elsewhere)"
            val path =
                url.encodedPath
                    .substring(at + API.length)
                    .split('/')
                    .joinToString("/") { if (WORD.matches(it)) it else "*" }
            val query = TOLD.mapNotNull { key -> url.queryParameter(key)?.toIntOrNullOrWord()?.let { "$key=$it" } }
            return "/$path" + if (query.isEmpty()) "" else query.joinToString("&", "?")
        }

        private fun String.toIntOrNullOrWord() = takeIf { it.toIntOrNull() != null || it == "thumb" || it == "full" }

        private const val API = "/api/v1/"
    }
}
