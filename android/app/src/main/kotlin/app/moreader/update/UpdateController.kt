package app.moreader.update

import android.content.Intent
import android.content.pm.PackageInstaller
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.io.File
import java.io.IOException

/** What the update dialog shows; [Idle] shows nothing. */
sealed interface UpdateState {
    data object Idle : UpdateState

    /** A check the user asked for. */
    data object Checking : UpdateState

    data object UpToDate : UpdateState

    data class Available(
        val update: AvailableUpdate,
    ) : UpdateState

    data class Downloading(
        val update: AvailableUpdate,
        val received: Long,
        val total: Long,
    ) : UpdateState

    data class NeedsPermission(
        val update: AvailableUpdate,
    ) : UpdateState

    data class Installing(
        val update: AvailableUpdate,
    ) : UpdateState

    /** Android wants the user to confirm: [intent] is its own dialog, opened once unless asked for again. */
    data class Confirm(
        val update: AvailableUpdate,
        val intent: Intent,
        val opened: Boolean = false,
    ) : UpdateState

    data class Failed(
        val error: UpdateError,
        /** What Android said about a failed installation. */
        val detail: String? = null,
    ) : UpdateState
}

private const val CHECK_EVERY_MS = 24L * 60 * 60 * 1000

/** For 20 KB after an APK of 30 MB; with no network the APK that is here already is not held up for longer. */
private const val PROFILE_PATIENCE_MS = 10_000L

/**
 * In-app updates of the side-loaded app: check, download, verify, install. All functions are called on the main
 * thread ([scope] runs there).
 */
class UpdateController(
    private val scope: CoroutineScope,
    private val checker: ReleaseChecker,
    private val downloader: ApkDownloader,
    private val packages: PackageInfos,
    private val installer: ApkInstaller,
    private val prefs: UpdatePrefs,
    /** In the app's private cache; holds nothing but downloaded APKs and their profiles. */
    private val directory: File,
    private val currentVersion: String,
    private val now: () -> Long = System::currentTimeMillis,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) {
    private val mutable = MutableStateFlow<UpdateState>(UpdateState.Idle)
    val state: StateFlow<UpdateState> = mutable.asStateFlow()

    private val newer = MutableStateFlow<String?>(null)

    /** The newer version that is known and not installed yet, also after "Later" (the dot on the Menu tab). */
    val waiting: StateFlow<String?> = newer.asStateFlow()

    private var job: Job? = null
    private var sessionId: Int? = null

    /** What was handed to Android, also when its dialog was closed before Android asked to confirm. */
    private var installing: AvailableUpdate? = null

    /** The installation that is going on has a profile: if it fails, it is tried again without. */
    private var withProfile = false

    /** On app start: at most once a day, and silent unless there is a newer version the user has not put off. */
    fun checkAutomatically(): Job? {
        if (job?.isActive == true || state.value != UpdateState.Idle) return null
        job =
            scope.launch {
                withContext(io) { removeOldDownloads() }
                // What the last check found: known without the network.
                val known = prefs.availableVersion()?.let(SemanticVersion::parse)
                newer.value = known?.takeIf { it.isNewerThan(currentVersion) }?.toString()
                val resume = prefs.resumeInstall()
                val since = now() - prefs.lastCheck()
                // A negative age: the clock was set back, do not wait for it to catch up.
                if (!resume && since in 0 until CHECK_EVERY_MS) return@launch
                val result = ask()
                if (resume && result !is CheckResult.Failed) prefs.setResumeInstall(false)
                if (result is CheckResult.Available && (resume || result.update.version.toString() != prefs.skippedVersion())) {
                    mutable.value = UpdateState.Available(result.update)
                }
            }
        return job
    }

    /** "Check for updates" in the menu: always asks GitHub and always answers. */
    fun checkManually(): Job? {
        when (state.value) {
            // Something is on screen already: it stays.
            is UpdateState.Available,
            is UpdateState.Downloading,
            is UpdateState.NeedsPermission,
            is UpdateState.Installing,
            is UpdateState.Confirm,
            UpdateState.Checking,
            -> return null

            UpdateState.Idle, UpdateState.UpToDate, is UpdateState.Failed -> Unit
        }
        job?.cancel()
        mutable.value = UpdateState.Checking
        job =
            scope.launch {
                mutable.value =
                    when (val result = ask()) {
                        CheckResult.UpToDate -> UpdateState.UpToDate
                        is CheckResult.Available -> UpdateState.Available(result.update)
                        is CheckResult.Failed -> UpdateState.Failed(result.error)
                    }
            }
        return job
    }

    private suspend fun ask(): CheckResult {
        val result = checker.check()
        if (result !is CheckResult.Failed || result.counts) prefs.setLastCheck(now())
        if (result !is CheckResult.Failed) {
            val found = (result as? CheckResult.Available)?.update?.version?.toString()
            newer.value = found
            prefs.setAvailableVersion(found)
        }
        return result
    }

    /** The "Update" button. */
    fun update() {
        val update = (state.value as? UpdateState.Available)?.update ?: return
        downloadAndInstall(update)
    }

    /** Fetched after the APK: it says what Android compiles while it installs. Whatever is wrong with it, the APK goes alone. */
    private suspend fun profileOf(update: AvailableUpdate): File? {
        val asset = update.profile ?: return null
        val file = File(directory, "moreader-${update.version}.dm")
        return try {
            withTimeoutOrNull(PROFILE_PATIENCE_MS) { downloader.download(asset, file) { _, _ -> } }
                ?.takeIf { withContext(io) { isInstallProfile(it) } }
        } catch (e: CancellationException) {
            throw e
        } catch (_: UpdateException) {
            null
        } catch (_: IOException) {
            null
        }
    }

    private fun downloadAndInstall(
        update: AvailableUpdate,
        plain: Boolean = false,
    ) {
        val previous = job
        mutable.value = UpdateState.Downloading(update, 0, update.asset.size)
        job =
            scope.launch {
                // A download cancelled a moment ago must have let go of the file.
                previous?.cancelAndJoin()
                try {
                    val apk = File(directory, "moreader-${update.version}.apk")
                    withContext(io) { removeAllBut(apk) }
                    downloader.download(update.asset, apk) { received, total -> progress(update, received, total) }
                    val refusal = withContext(io) { ApkVerifier.check(packages.archive(apk), packages.installed()) }
                    if (refusal != null) {
                        apk.delete()
                        mutable.value = UpdateState.Failed(refusal)
                        return@launch
                    }
                    if (!installer.canInstall()) {
                        prefs.setResumeInstall(true)
                        mutable.value = UpdateState.NeedsPermission(update)
                        return@launch
                    }
                    prefs.setResumeInstall(false)
                    mutable.value = UpdateState.Installing(update)
                    installing = update
                    val profile = if (plain) null else profileOf(update)
                    withProfile = profile != null
                    try {
                        installer.install(apk, profile) { sessionId = it }
                    } catch (e: UpdateException) {
                        if (profile == null) throw e
                        withProfile = false
                        installer.install(apk) { sessionId = it }
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: UpdateException) {
                    currentCoroutineContext().ensureActive()
                    mutable.value = UpdateState.Failed(e.error, e.cause?.message.takeIf { e.error == UpdateError.Install })
                } catch (_: IOException) {
                    currentCoroutineContext().ensureActive()
                    mutable.value = UpdateState.Failed(UpdateError.Storage)
                }
            }
    }

    // Called from the download thread, about every 64 KiB; the dialog only needs a new state per percent.
    private fun progress(
        update: AvailableUpdate,
        received: Long,
        total: Long,
    ) {
        mutable.update { old ->
            val step = if (total > 0) total / 100 else 512 * 1024
            if (old is UpdateState.Downloading && (received - old.received >= step || received == total)) {
                UpdateState.Downloading(update, received, total)
            } else {
                old
            }
        }
    }

    /** The user is back from the "install unknown apps" page. */
    fun permissionReturned() {
        val waiting = state.value as? UpdateState.NeedsPermission
        if (waiting == null) {
            // The process was killed meanwhile and this is a new one.
            checkAutomatically()
        } else if (installer.canInstall()) {
            downloadAndInstall(waiting.update)
        }
    }

    /** "Later": not offered again by itself until there is a newer version than this one. */
    fun later() {
        val update = (state.value as? UpdateState.Available)?.update ?: return
        mutable.value = UpdateState.Idle
        scope.launch { prefs.skip(update.version.toString()) }
    }

    /** Stops the download; what arrived is kept for the next try. */
    fun cancelDownload() {
        val downloading = state.value as? UpdateState.Downloading ?: return
        job?.cancel()
        mutable.value = UpdateState.Available(downloading.update)
    }

    /** Closes the dialog for now. */
    fun dismiss() {
        if (state.value is UpdateState.Downloading) return
        job?.cancel()
        if (state.value is UpdateState.Confirm) {
            installing = null
            sessionId?.let(installer::abandon)
        }
        mutable.value = UpdateState.Idle
        scope.launch { prefs.setResumeInstall(false) }
    }

    /** The system's confirmation was opened. */
    fun confirmationOpened() {
        mutable.update { if (it is UpdateState.Confirm) it.copy(opened = true) else it }
    }

    /** A system page the installation needs could not be opened. */
    fun systemPageMissing() {
        mutable.value = UpdateState.Failed(UpdateError.Install)
    }

    fun onInstallStatus(
        sessionId: Int,
        status: Int,
        message: String?,
        confirm: Intent?,
    ) {
        // An abandoned session of an earlier try is nobody's business.
        if (this.sessionId != null && this.sessionId != sessionId) return
        val update =
            when (val current = state.value) {
                is UpdateState.Installing -> current.update
                is UpdateState.Confirm -> current.update
                else -> null
            }
        when (status) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val asked = installing
                if (asked != null && confirm != null) mutable.value = UpdateState.Confirm(asked, confirm)
            }

            // Often heard by the new version, in a new process.
            PackageInstaller.STATUS_SUCCESS -> {
                removeDownloads()
                mutable.value = UpdateState.Idle
            }

            // The user said no to Android's dialog: the file stays for another try.
            PackageInstaller.STATUS_FAILURE_ABORTED -> {
                if (update != null) mutable.value = UpdateState.Available(update)
            }

            else -> {
                if (withProfile && update != null) {
                    // Android refuses an installation for a profile it cannot read. The APK is here and checked.
                    withProfile = false
                    downloadAndInstall(update, plain = true)
                    return
                }
                removeDownloads()
                mutable.value = UpdateState.Failed(UpdateError.Install, message)
            }
        }
    }

    private fun removeDownloads() {
        directory.listFiles()?.forEach { it.delete() }
    }

    private fun removeAllBut(apk: File) {
        directory.listFiles()?.forEach { if (it.name != apk.name && it.name != "${apk.name}.part") it.delete() }
    }

    /** What is left of versions that are installed by now (or of files with other names). */
    private fun removeOldDownloads() {
        // An unreadable version of our own: nothing can be told to be old.
        if (SemanticVersion.parse(currentVersion.substringBefore('-')) == null) return
        directory.listFiles()?.forEach { file ->
            val version = SemanticVersion.parse(
                file.name
                    .removePrefix("moreader-")
                    .removeSuffix(".part")
                    .removeSuffix(".apk"),
            )
            if (version == null || !version.isNewerThan(currentVersion)) file.delete()
        }
    }
}
