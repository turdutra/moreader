package app.moreader.crash

/**
 * The useful part of Android's record of a native crash (protobuf, AOSP `debuggerd/proto/tombstone.proto`): the signal, the
 * causes and the stack of the thread that crashed. The rest is left out on purpose: it has memory dumps and log lines,
 * which can hold a token or a book's text.
 */
internal object Tombstone {
    private const val VARINT = 0
    private const val FIXED64 = 1
    private const val BYTES = 2
    private const val FIXED32 = 5
    private const val MAX_FRAMES = 128

    fun summary(bytes: ByteArray): String {
        val root = Message(bytes)
        return buildString {
            root.message(10)?.let { signal ->
                val address = signal.number(9)?.let { ", address 0x${it.toULong().toString(16)}" }.orEmpty()
                appendLine("Signal: ${signal.text(2)} (${signal.text(4)})$address")
            }
            root.text(14)?.takeIf { it.isNotEmpty() }?.let { appendLine("Abort message: $it") }
            root.messages(15).forEach { appendLine("Cause: ${it.text(1)}") }
            val crashed = root.number(6)
            // map<uint32, Thread>: entries of key 1 and value 2.
            val thread = root.messages(16).firstOrNull { it.number(1) == crashed }?.message(2) ?: return@buildString
            appendLine("Thread: ${thread.text(2)}")
            thread.messages(4).take(MAX_FRAMES).forEachIndexed { index, frame ->
                val function = frame
                    .text(4)
                    ?.takeIf { it.isNotEmpty() }
                    ?.let { " ($it+${frame.number(5) ?: 0})" }
                    .orEmpty()
                val build = frame
                    .text(8)
                    ?.takeIf { it.isNotEmpty() }
                    ?.let { " (BuildId: $it)" }
                    .orEmpty()
                appendLine(
                    "  #%02d pc %x  %s%s%s".format(java.util.Locale.ROOT, index, frame.number(1) ?: 0L, frame.text(6), function, build),
                )
            }
        }
    }

    /** One protobuf message: its fields by number. Throws on malformed bytes. */
    private class Message(
        private val bytes: ByteArray,
    ) {
        private var at = 0
        private val fields = mutableMapOf<Int, MutableList<Any>>()

        init {
            while (at < bytes.size) {
                val tag = varint().toInt()
                val value: Any =
                    when (tag and 7) {
                        VARINT -> varint()
                        FIXED64 -> take(8)
                        BYTES -> take(varint().toInt())
                        FIXED32 -> take(4)
                        else -> throw IllegalArgumentException("wire type ${tag and 7}")
                    }
                fields.getOrPut(tag ushr 3) { mutableListOf() } += value
            }
        }

        fun number(field: Int): Long? = fields[field]?.lastOrNull() as? Long

        fun text(field: Int): String? = (fields[field]?.lastOrNull() as? ByteArray)?.decodeToString()

        fun message(field: Int): Message? = messages(field).lastOrNull()

        fun messages(field: Int): List<Message> = fields[field].orEmpty().filterIsInstance<ByteArray>().map(::Message)

        private fun varint(): Long {
            var result = 0L
            for (shift in 0..63 step 7) {
                val byte = bytes[at++].toInt()
                result = result or ((byte and 0x7f).toLong() shl shift)
                if (byte and 0x80 == 0) return result
            }
            throw IllegalArgumentException("varint too long")
        }

        private fun take(size: Int): ByteArray {
            require(size >= 0 && size <= bytes.size - at) { "field too long" }
            return bytes.copyOfRange(at, at + size).also { at += size }
        }
    }
}
