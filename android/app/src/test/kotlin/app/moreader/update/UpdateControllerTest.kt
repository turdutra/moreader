package app.moreader.update

import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import app.moreader.update.FakeGitHub.Companion.APK
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

private const val HOUR = 60L * 60 * 1000

@RunWith(RobolectricTestRunner::class)
class UpdateControllerTest {
    @get:Rule val folder = TemporaryFolder()

    private val github = FakeGitHub()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default.limitedParallelism(1))
    private var time = 1_800_000_000_000L
    private var archive: PackageInfo? = packageInfo(code = 200_002)

    private val installer =
        object : ApkInstaller {
            var allowed = true
            val installed = mutableListOf<File>()
            val abandoned = mutableListOf<Int>()

            override fun canInstall() = allowed

            override suspend fun install(
                apk: File,
                onSession: (Int) -> Unit,
            ) {
                onSession(41)
                installed += apk
            }

            override fun abandon(sessionId: Int) {
                abandoned += sessionId
            }
        }

    private val packages =
        object : PackageInfos {
            override fun installed() = packageInfo(code = 100_902)

            override fun archive(file: File) = this@UpdateControllerTest.archive
        }

    private val directory by lazy { File(folder.root, "updates") }
    private val prefs by lazy {
        UpdatePrefs(PreferenceDataStoreFactory.create(scope = scope) { File(folder.root, "updates.preferences_pb") })
    }

    /** A new one is what a new process has: the same preferences and files, nothing else. */
    private fun controller(current: String = "0.1.9") =
        UpdateController(
            scope = scope,
            checker = ReleaseChecker(github.http, current, listOf("arm64-v8a"), github.latest),
            downloader = github.downloader(),
            packages = packages,
            installer = installer,
            prefs = prefs,
            directory = directory,
            currentVersion = current,
            now = { time },
        )

    private val controller by lazy { controller() }

    @After fun tearDown() {
        scope.cancel()
        github.stop()
    }

    private fun UpdateController.auto() = runBlocking { checkAutomatically()?.join() }

    private fun UpdateController.manual() = runBlocking { checkManually()?.join() }

    private inline fun <reified T : UpdateState> UpdateController.await(): T =
        runBlocking { withTimeout(10_000) { state.first { it is T } as T } }

    private fun available() {
        github.release("v0.2.0")
        github.serve()
    }

    @Test fun `the automatic check asks at most once a day`() {
        github.release("v0.1.9")
        controller.auto()
        time += 23 * HOUR
        controller.auto()
        assertEquals(1, github.requests("/latest").size)
        time += 2 * HOUR
        controller.auto()
        assertEquals(2, github.requests("/latest").size)
        assertEquals(UpdateState.Idle, controller.state.value)
        // a clock set back does not stop the checks
        time -= 1000 * HOUR
        controller.auto()
        assertEquals(3, github.requests("/latest").size)
    }

    @Test fun `offline, the automatic check is quiet and tries again next time`() {
        github.server.on("GET", "/latest") {
            mockwebserver3.MockResponse
                .Builder()
                .onResponseStart(mockwebserver3.SocketEffect.CloseSocket())
                .build()
        }
        controller.auto()
        assertEquals(UpdateState.Idle, controller.state.value)
        github.release("v0.2.0")
        controller.auto()
        assertTrue(controller.state.value is UpdateState.Available)
    }

    @Test fun `a release still being uploaded is asked about again at the next start`() {
        github.release("v0.2.0", abi = "armeabi-v7a")
        controller.auto()
        assertEquals(UpdateState.Idle, controller.state.value)
        available()
        controller.auto()
        assertTrue(controller.state.value is UpdateState.Available)
    }

    @Test fun `the manual check always asks and always answers`() {
        github.release("v0.1.9")
        controller.auto()
        controller.manual()
        assertEquals(UpdateState.UpToDate, controller.state.value)
        assertEquals(2, github.requests("/latest").size)
        controller.dismiss()
        github.server.json("GET", "/latest", "{}", code = 500)
        controller.manual()
        assertEquals(UpdateState.Failed(UpdateError.Server), controller.state.value)
    }

    @Test fun `Later hides this version until there is a newer one`() {
        available()
        controller.auto()
        assertTrue(controller.state.value is UpdateState.Available)
        controller.later()
        assertEquals(UpdateState.Idle, controller.state.value)
        runBlocking { withTimeout(5_000) { while (prefs.skippedVersion() != "0.2.0") kotlinx.coroutines.delay(10) } }

        time += 25 * HOUR
        val next = controller()
        next.auto()
        assertEquals(UpdateState.Idle, next.state.value)
        // asked for, it is shown all the same
        next.manual()
        assertTrue(next.state.value is UpdateState.Available)
        next.dismiss()

        github.release("v0.2.1")
        time += 25 * HOUR
        next.auto()
        assertEquals("0.2.1", (next.state.value as UpdateState.Available).update.version.toString())
    }

    @Test fun `a known newer version is waiting, also after Later and after a restart, until it is installed`() {
        available()
        val first = controller()
        assertNull(first.waiting.value)
        first.manual()
        assertEquals("0.2.0", first.waiting.value)
        first.later()
        assertEquals("0.2.0", first.waiting.value)

        // Within a day of the check: nothing is asked, what was found is remembered.
        val again = controller()
        again.auto()
        assertEquals("0.2.0", again.waiting.value)

        // The new version is the one running now.
        val updated = controller(current = "99.0.0")
        updated.auto()
        assertNull(updated.waiting.value)
    }

    @Test fun `Update downloads, verifies, installs and cleans up`() {
        available()
        controller.manual()
        controller.update()
        controller.await<UpdateState.Installing>()
        runBlocking { withTimeout(5_000) { while (installer.installed.isEmpty()) kotlinx.coroutines.delay(10) } }
        val apk = installer.installed.single()
        assertEquals(APK.size.toLong(), apk.length())

        val confirm = Intent("confirm")
        controller.onInstallStatus(7, PackageInstaller.STATUS_FAILURE, "another session", null)
        controller.onInstallStatus(41, PackageInstaller.STATUS_PENDING_USER_ACTION, null, confirm)
        assertEquals(confirm, (controller.state.value as UpdateState.Confirm).intent)
        controller.confirmationOpened()
        assertTrue((controller.state.value as UpdateState.Confirm).opened)

        controller.onInstallStatus(41, PackageInstaller.STATUS_SUCCESS, null, null)
        assertEquals(UpdateState.Idle, controller.state.value)
        assertFalse(apk.exists())
    }

    @Test fun `closing the installing notice does not lose Android's question`() {
        available()
        controller.manual()
        controller.update()
        controller.await<UpdateState.Installing>()
        controller.dismiss()
        runBlocking { withTimeout(5_000) { while (installer.installed.isEmpty()) kotlinx.coroutines.delay(10) } }
        controller.onInstallStatus(41, PackageInstaller.STATUS_PENDING_USER_ACTION, null, Intent("confirm"))
        assertTrue(controller.state.value is UpdateState.Confirm)
        // Cancel there abandons the session, and its late status changes nothing.
        controller.dismiss()
        assertEquals(listOf(41), installer.abandoned)
        controller.onInstallStatus(41, PackageInstaller.STATUS_FAILURE_ABORTED, null, null)
        assertEquals(UpdateState.Idle, controller.state.value)
    }

    @Test fun `No in Android's dialog keeps the file, a failure removes it and says why`() {
        available()
        controller.manual()
        controller.update()
        controller.await<UpdateState.Installing>()
        controller.onInstallStatus(41, PackageInstaller.STATUS_FAILURE_ABORTED, "aborted", null)
        assertTrue(controller.state.value is UpdateState.Available)
        assertTrue(File(directory, "moreader-0.2.0.apk").exists())

        controller.update()
        controller.await<UpdateState.Installing>()
        assertEquals(1, github.requests("/download").size)
        controller.onInstallStatus(41, PackageInstaller.STATUS_FAILURE_STORAGE, "no space", null)
        assertEquals(UpdateState.Failed(UpdateError.Install, "no space"), controller.state.value)
        assertFalse(File(directory, "moreader-0.2.0.apk").exists())
    }

    @Test fun `an APK signed with another key is not installed`() {
        available()
        archive = packageInfo(code = 200_002, signer = "bb22")
        controller.manual()
        controller.update()
        assertEquals(UpdateError.WrongSignature, controller.await<UpdateState.Failed>().error)
        assertTrue(installer.installed.isEmpty())
        assertFalse(File(directory, "moreader-0.2.0.apk").exists())
    }

    @Test fun `a file that does not match the digest is not installed`() {
        github.release("v0.2.0")
        github.serve(ByteArray(APK.size))
        controller.manual()
        controller.update()
        assertEquals(UpdateError.DigestMismatch, controller.await<UpdateState.Failed>().error)
        assertTrue(installer.installed.isEmpty())
    }

    @Test fun `without the permission it waits for the user, then goes on`() {
        available()
        installer.allowed = false
        controller.manual()
        controller.update()
        controller.await<UpdateState.NeedsPermission>()
        controller.permissionReturned()
        assertTrue(controller.state.value is UpdateState.NeedsPermission)
        installer.allowed = true
        controller.permissionReturned()
        controller.await<UpdateState.Installing>()
        assertEquals(1, github.requests("/download").size)
    }

    @Test fun `a process killed on the settings page offers the update again at once`() {
        available()
        installer.allowed = false
        controller.manual()
        controller.update()
        controller.await<UpdateState.NeedsPermission>()

        val next = controller()
        next.auto()
        assertTrue(next.state.value is UpdateState.Available)
    }

    @Test fun `downloads of versions that are installed by now are removed`() {
        directory.mkdirs()
        val old = listOf("moreader-0.1.9.apk", "moreader-0.1.8.apk.part", "junk").map { File(directory, it).apply { writeText("x") } }
        val newer = File(directory, "moreader-0.2.0.apk.part").apply { writeText("x") }
        github.release("v0.1.9")
        controller.auto()
        assertEquals(emptyList<File>(), old.filter { it.exists() })
        assertTrue(newer.exists())
    }
}
