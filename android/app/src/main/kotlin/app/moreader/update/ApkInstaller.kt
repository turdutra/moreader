package app.moreader.update

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.IntentCompat
import app.moreader.MoreaderApplication
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

interface ApkInstaller {
    /** Whether the user allows this app to install apps ("install unknown apps"). */
    fun canInstall(): Boolean

    /**
     * Hands [apk] to Android. What becomes of it arrives at [UpdateInstallReceiver], with the session id that
     * [onSession] is told before anything can arrive.
     */
    suspend fun install(
        apk: File,
        onSession: (Int) -> Unit,
    )

    fun abandon(sessionId: Int)
}

/** The system page where "install unknown apps" is allowed for this app. */
fun unknownSourcesSettings(context: Context): Intent =
    Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))

/** A PackageInstaller session: the APK is copied to the system, which asks the user and installs it. */
class PackageInstallerApkInstaller(
    private val context: Context,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) : ApkInstaller {
    private val installer get() = context.packageManager.packageInstaller

    override fun canInstall(): Boolean = context.packageManager.canRequestPackageInstalls()

    override suspend fun install(
        apk: File,
        onSession: (Int) -> Unit,
    ) {
        val id =
            withContext(io) {
                // Sessions an earlier try left behind.
                installer.mySessions.forEach { abandon(it.sessionId) }
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
                params.setAppPackageName(context.packageName)
                params.setSize(apk.length())
                installer.createSession(params)
            }
        onSession(id)
        try {
            withContext(io) {
                installer.openSession(id).use { session ->
                    session.openWrite("moreader.apk", 0, apk.length()).use { output ->
                        apk.inputStream().use { it.copyTo(output) }
                        session.fsync(output)
                    }
                    session.commit(statusIntent(id).intentSender)
                }
            }
        } catch (e: IOException) {
            abandon(id)
            throw UpdateException(UpdateError.Install, e)
        } catch (e: SecurityException) {
            abandon(id)
            throw UpdateException(UpdateError.Install, e)
        }
    }

    override fun abandon(sessionId: Int) {
        try {
            installer.abandonSession(sessionId)
        } catch (_: SecurityException) {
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
