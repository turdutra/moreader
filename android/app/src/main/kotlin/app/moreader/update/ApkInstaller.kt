package app.moreader.update

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentSender
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.IntentCompat
import app.moreader.MoreaderApplication
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.io.Closeable
import java.io.File
import java.io.IOException
import java.io.OutputStream

interface ApkInstaller {
    /** Whether the user allows this app to install apps ("install unknown apps"). */
    fun canInstall(): Boolean

    /**
     * Hands [apk] to Android, with the [profile] of what to compile right away, if there is one. What becomes of it
     * arrives at [UpdateInstallReceiver], with the session id that [onSession] is told before anything can arrive.
     */
    suspend fun install(
        apk: File,
        profile: File? = null,
        onSession: (Int) -> Unit,
    )

    fun abandon(sessionId: Int)
}

/** The system page where "install unknown apps" is allowed for this app. */
fun unknownSourcesSettings(context: Context): Intent =
    Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))

/** The calls of Android's PackageInstaller the updater makes. */
interface InstallSessions {
    /** The sessions this app has open. */
    fun mine(): List<Int>

    fun create(params: PackageInstaller.SessionParams): Int

    fun open(id: Int): InstallSession

    fun abandon(id: Int)
}

interface InstallSession : Closeable {
    fun openWrite(
        name: String,
        length: Long,
    ): OutputStream

    fun fsync(output: OutputStream)

    fun commit(status: IntentSender)
}

class AndroidInstallSessions(
    private val context: Context,
) : InstallSessions {
    private val installer get() = context.packageManager.packageInstaller

    override fun mine() = installer.mySessions.map { it.sessionId }

    override fun create(params: PackageInstaller.SessionParams) = installer.createSession(params)

    override fun open(id: Int): InstallSession {
        val session = installer.openSession(id)
        return object : InstallSession {
            override fun openWrite(
                name: String,
                length: Long,
            ) = session.openWrite(name, 0, length)

            override fun fsync(output: OutputStream) = session.fsync(output)

            override fun commit(status: IntentSender) = session.commit(status)

            override fun close() = session.close()
        }
    }

    override fun abandon(id: Int) = installer.abandonSession(id)
}

/** A PackageInstaller session: the APK is copied to the system, which asks the user and installs it. */
class PackageInstallerApkInstaller(
    private val context: Context,
    private val sessions: InstallSessions = AndroidInstallSessions(context),
    private val io: CoroutineDispatcher = Dispatchers.IO,
) : ApkInstaller {
    override fun canInstall(): Boolean = context.packageManager.canRequestPackageInstalls()

    override suspend fun install(
        apk: File,
        profile: File?,
        onSession: (Int) -> Unit,
    ) {
        var created: Int? = null
        try {
            val id =
                withContext(io) {
                    // Sessions an earlier try left behind.
                    sessions.mine().forEach(::abandon)
                    val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
                    params.setAppPackageName(context.packageName)
                    params.setSize(apk.length() + (profile?.length() ?: 0))
                    sessions.create(params).also { created = it }
                }
            onSession(id)
            withContext(io) {
                sessions.open(id).use { session ->
                    session.write("moreader.apk", apk)
                    // Android finds the two belong together by their name.
                    if (profile != null) session.write("moreader.dm", profile)
                    session.commit(statusIntent(id).intentSender)
                }
            }
        } catch (e: CancellationException) {
            created?.let(::abandon)
            throw e
        } catch (e: IOException) {
            created?.let(::abandon)
            currentCoroutineContext().ensureActive()
            throw UpdateException(UpdateError.Install, e)
        } catch (e: RuntimeException) {
            // Android refuses in several ways (SecurityException, IllegalStateException, too many sessions, ...).
            created?.let(::abandon)
            throw UpdateException(UpdateError.Install, e)
        }
    }

    private fun InstallSession.write(
        name: String,
        file: File,
    ) = openWrite(name, file.length()).use { output ->
        file.inputStream().use { it.copyTo(output) }
        fsync(output)
    }

    override fun abandon(sessionId: Int) {
        try {
            sessions.abandon(sessionId)
        } catch (_: RuntimeException) {
            // Gone already.
        }
    }

    // Mutable: the system adds the status to it. Explicit, and to a receiver nobody else can reach.
    private fun statusIntent(sessionId: Int): PendingIntent =
        PendingIntent.getBroadcast(
            context,
            sessionId,
            Intent(context, UpdateInstallReceiver::class.java).setAction(UpdateInstallReceiver.ACTION),
            PendingIntent.FLAG_UPDATE_CURRENT or
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0,
        )
}

/** What the system says about an installation session (not exported: only our own PendingIntent reaches it). */
class UpdateInstallReceiver : BroadcastReceiver() {
    override fun onReceive(
        context: Context,
        intent: Intent,
    ) {
        if (intent.action != ACTION) return
        val app = context.applicationContext as? MoreaderApplication ?: return
        app.container.updates.onInstallStatus(
            sessionId = intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1),
            status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE),
            message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE),
            confirm = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java),
        )
    }

    companion object {
        const val ACTION = "app.moreader.update.INSTALL_STATUS"
    }
}
