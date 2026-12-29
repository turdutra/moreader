package app.moreader.update

import android.content.Context
import android.content.IntentSender
import android.content.pm.PackageInstaller
import androidx.test.core.app.ApplicationProvider
import app.moreader.support.expectThrows
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.OutputStream

@RunWith(RobolectricTestRunner::class)
class PackageInstallerApkInstallerTest {
    @get:Rule val folder = TemporaryFolder()

    private class FakeSessions : InstallSessions {
        var createFails: RuntimeException? = null
        var writeFails: Exception? = null
        var left = listOf<Int>()
        var size = 0L
        val abandoned = mutableListOf<Int>()
        val written = ByteArrayOutputStream()
        val names = mutableListOf<String>()
        val events = mutableListOf<String>()

        override fun mine() = left

        override fun create(params: PackageInstaller.SessionParams): Int {
            createFails?.let { throw it }
            return 5
        }

        override fun open(id: Int) =
            object : InstallSession {
                override fun openWrite(
                    name: String,
                    length: Long,
                ): OutputStream {
                    size = length
                    names += name
                    writeFails?.let { throw it }
                    return written
                }

                override fun fsync(output: OutputStream) {
                    events += "fsync"
                }

                override fun commit(status: IntentSender) {
                    events += "commit"
                }

                override fun close() {
                    events += "close"
                }
            }

        override fun abandon(id: Int) {
            abandoned += id
        }
    }

    private val sessions = FakeSessions()
    private val installer = PackageInstallerApkInstaller(ApplicationProvider.getApplicationContext<Context>(), sessions)
    private val bytes = ByteArray(100_000) { it.toByte() }
    private val apk by lazy { File(folder.root, "a.apk").apply { writeBytes(bytes) } }
    private val told = mutableListOf<Int>()

    private suspend fun refused() = expectThrows<UpdateException> { installer.install(apk) { told += it } }.error

    @Test fun `the whole APK is written and committed, after older sessions are abandoned`() {
        sessions.left = listOf(1, 2)
        runBlocking { installer.install(apk) { told += it } }
        assertEquals(listOf(1, 2), sessions.abandoned)
        assertEquals(listOf(5), told)
        assertEquals(bytes.size.toLong(), sessions.size)
        assertArrayEquals(bytes, sessions.written.toByteArray())
        assertEquals(listOf("fsync", "commit", "close"), sessions.events)
    }

    @Test fun `a profile goes into the same session under the same name`() {
        val profile = File(folder.root, "p.dm").apply { writeText("a profile") }
        runBlocking { installer.install(apk, profile) { told += it } }
        assertEquals(listOf("moreader.apk", "moreader.dm"), sessions.names)
        assertArrayEquals(bytes + profile.readBytes(), sessions.written.toByteArray())
        assertEquals(listOf("fsync", "fsync", "commit", "close"), sessions.events)
    }

    @Test fun `a session Android will not create is a failed installation, not a crash`() =
        runBlocking {
            listOf(IllegalStateException("too many sessions"), SecurityException("no")).forEach {
                sessions.createFails = it
                assertEquals(UpdateError.Install, refused())
            }
            assertTrue(sessions.abandoned.isEmpty())
            assertTrue(told.isEmpty())
        }

    @Test fun `a write that fails abandons the session`() =
        runBlocking {
            listOf(IOException("no space"), IllegalStateException("sealed")).forEach {
                sessions.writeFails = it
                assertEquals(UpdateError.Install, refused())
            }
            assertEquals(listOf(5, 5), sessions.abandoned)
            assertEquals(listOf("close", "close"), sessions.events)
        }
}
