package app.moreader.crash

import android.app.ActivityManager
import android.app.ActivityManager.RunningAppProcessInfo
import android.app.ApplicationExitInfo
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.BuildConfig
import app.moreader.support.PlainTestApplication
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowActivityManager.ApplicationExitInfoBuilder
import java.io.ByteArrayOutputStream
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class)
class CrashLogTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val before = Thread.getDefaultUncaughtExceptionHandler()
    private var time = 1_700_000_000_000L
    private val log = CrashLog(context) { time }

    @After fun tearDown() = Thread.setDefaultUncaughtExceptionHandler(before)

    private fun exit(
        reason: Int,
        importance: Int = RunningAppProcessInfo.IMPORTANCE_FOREGROUND,
        at: Long = time,
        process: String = context.packageName,
    ) = shadowOf(context.getSystemService(ActivityManager::class.java)).addApplicationExitInfo(
        ApplicationExitInfoBuilder
            .newBuilder()
            .setProcessName(process)
            .setReason(reason)
            .setImportance(importance)
            .setTimestamp(at)
            .setDescription("reason $reason")
            .build(),
    )

    @Test fun `an uncaught exception is written with its context, and the earlier handler still runs`() {
        var passedOn: Throwable? = null
        Thread.setDefaultUncaughtExceptionHandler { _, e -> passedOn = e }
        log.install()
        log.install() // does not stack
        log.visited("book/{id}")
        val error = IllegalStateException("boom", RuntimeException("the cause"))

        Thread.getDefaultUncaughtExceptionHandler()!!.uncaughtException(Thread.currentThread(), error)

        assertSame(error, passedOn)
        val text = log.text()
        for (part in listOf("exception, 2023-11-14", BuildConfig.VERSION_NAME, "Screen: book/{id}", "boom", "Caused by", "CrashLogTest")) {
            assertTrue("$part in $text", part in text)
        }
        log.collectExits()
        assertEquals(1, log.count.value)
    }

    @Test fun `a report that cannot be written does not stop the earlier handler`() {
        File(context.filesDir, "crashes").writeText("a file where the folder should be")
        var passedOn = false
        Thread.setDefaultUncaughtExceptionHandler { _, _ -> passedOn = true }
        log.install()

        Thread.getDefaultUncaughtExceptionHandler()!!.uncaughtException(Thread.currentThread(), RuntimeException())

        assertTrue(passedOn)
    }

    @Test fun `what the app survives is kept once for each place in a run`() {
        fun fails(text: String) = IllegalStateException(text)
        repeat(3) {
            time += 1000
            log.caught(fails("page $it"))
        }
        time += 1000
        log.caught(IllegalArgumentException("something else"))

        assertEquals(2, log.count.value)
        val text = log.text()
        for (part in listOf("background-error", "page 0", "something else")) assertTrue("$part in $text", part in text)
        assertFalse("page 1" in text)
    }

    @Test fun `only the newest reports are kept, newest first`() {
        repeat(CrashLog.KEPT + 5) {
            time += 1000
            log.write(Thread.currentThread(), RuntimeException("crash-$it."))
        }
        log.collectExits()

        assertEquals(CrashLog.KEPT, log.count.value)
        assertFalse("crash-4." in log.text())
        assertTrue("crash-24." in log.preview()!!)
    }

    @Test fun `what Android noted is read once, without ordinary exits`() {
        exit(ApplicationExitInfo.REASON_ANR, at = time)
        exit(ApplicationExitInfo.REASON_CRASH_NATIVE, at = time + 1)
        exit(ApplicationExitInfo.REASON_LOW_MEMORY, at = time + 2)
        exit(ApplicationExitInfo.REASON_LOW_MEMORY, importance = RunningAppProcessInfo.IMPORTANCE_CACHED, at = time + 3)
        exit(ApplicationExitInfo.REASON_USER_REQUESTED, at = time + 4)
        exit(ApplicationExitInfo.REASON_CRASH, at = time + 5) // the handler wrote that one
        exit(ApplicationExitInfo.REASON_CRASH_NATIVE, at = time + 6, process = "com.android.webview:sandboxed")

        log.collectExits()
        assertEquals(3, log.count.value)
        for (kind in listOf("not-responding", "native-crash", "low-memory")) assertTrue(kind, kind in log.text())

        log.clear()
        assertEquals(0, log.count.value)
        assertNull(log.preview())
        CrashLog(context).collectExits()
        assertEquals("deleted reports do not come back", "", log.text())
    }

    @Test fun `a long trace keeps its start and its end`() {
        val clipped = CrashLog.clip("start" + "x".repeat(500_000) + "end")
        assertTrue(clipped.length < 110_000 && clipped.startsWith("start") && clipped.endsWith("end"))
    }

    // ---- native crashes ----

    private fun field(
        number: Int,
        value: Any,
    ): ByteArray {
        val out = ByteArrayOutputStream()

        fun varint(v: Long) {
            var rest = v
            while (rest and 0x7f.inv() != 0L) {
                out.write((rest.toInt() and 0x7f) or 0x80)
                rest = rest ushr 7
            }
            out.write(rest.toInt())
        }
        if (value is Long) {
            varint(number.toLong() shl 3)
            varint(value)
        } else {
            val bytes = if (value is String) value.toByteArray() else value as ByteArray
            varint(number.toLong() shl 3 or 2)
            varint(bytes.size.toLong())
            out.write(bytes)
        }
        return out.toByteArray()
    }

    private fun thread(
        id: Long,
        name: String,
        function: String,
    ): ByteArray {
        val frame = field(1, 0x1234L) + field(4, function) + field(5, 8L) + field(6, "/lib/libpdfium.so") + field(8, "abc")
        val dump = field(5, field(4, "secret token"))
        return field(16, field(1, id) + field(2, field(1, id) + field(2, name) + field(4, frame) + dump))
    }

    @Test fun `a native crash gives the signal and the crashed thread, and no memory`() {
        val signal = field(1, 11L) + field(2, "SIGSEGV") + field(4, "SEGV_MAPERR") + field(9, 16L)
        val bytes =
            field(6, 300L) + field(10, signal) + field(15, field(1, "null pointer dereference")) +
                thread(299, "main", "idle") + thread(300, "pdf", "FPDF_LoadPage")

        val text = Tombstone.summary(bytes)

        assertEquals(
            """
            Signal: SIGSEGV (SEGV_MAPERR), address 0x10
            Cause: null pointer dereference
            Thread: pdf
              #00 pc 1234  /lib/libpdfium.so (FPDF_LoadPage+8) (BuildId: abc)

            """.trimIndent(),
            text,
        )
    }
}
