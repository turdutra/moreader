package app.moreader.data.lang

import android.util.Log
import app.moreader.data.api.ApiException
import app.moreader.data.api.MoreaderApi
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** What is being downloaded or has failed: a dictionary or a translation model of a language. */
data class LanguagePack(
    val kind: Kind,
    val language: String,
) {
    enum class Kind { Dictionary, Model }
}

data class PackDownload(
    /** 0 to 1, or null while the size is not known (ML Kit never says). */
    val fraction: Float? = null,
    val failed: Boolean = false,
    /** "Wi-Fi only" is on and there is no Wi-Fi. */
    val waitingForWifi: Boolean = false,
    /** Why it failed, as the engine said it (shown to the user: "it failed" alone cannot be acted on). */
    val error: String? = null,
)

/**
 * Downloads dictionaries and translation models. They go on when the Languages screen is left, and are stopped by
 * sign-out ([cancelAll]).
 */
class LanguageDownloads(
    private val scope: CoroutineScope,
    private val dictionaries: LocalDictionaries,
    private val translator: Translator,
    /** Whether the current network may be used for a large download. */
    private val networkAllowed: suspend () -> Boolean,
) {
    private val _state = MutableStateFlow<Map<LanguagePack, PackDownload>>(emptyMap())
    val state: StateFlow<Map<LanguagePack, PackDownload>> = _state.asStateFlow()
    private val jobs = HashMap<LanguagePack, Job>()

    fun dictionary(
        api: MoreaderApi,
        language: String,
        onUnauthorized: () -> Unit,
    ) = start(LanguagePack(LanguagePack.Kind.Dictionary, language)) { pack ->
        try {
            var percent = -1
            dictionaries.download(api, language) { bytes, total ->
                // In whole percents: the screen need not hear of every buffer.
                val next = if (total > 0) (bytes * 100 / total).toInt().coerceIn(0, 100) else -1
                if (next != percent) {
                    percent = next
                    _state.update { it + (pack to PackDownload(next / 100f)) }
                }
            }
        } catch (e: ApiException) {
            if (e.isUnauthorized) onUnauthorized()
            false
        }
    }

    fun model(language: String) =
        start(LanguagePack(LanguagePack.Kind.Model, language)) { translator.download(language, wifiOnly = false) }

    private fun start(
        pack: LanguagePack,
        download: suspend (LanguagePack) -> Boolean,
    ) {
        synchronized(jobs) {
            if (jobs[pack]?.isActive == true) return
            _state.update { it + (pack to PackDownload()) }
            jobs[pack] =
                scope.launch {
                    if (!networkAllowed()) {
                        _state.update { it + (pack to PackDownload(waitingForWifi = true)) }
                        return@launch
                    }
                    var error: String? = null
                    val done =
                        try {
                            download(pack)
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            Log.w(TAG, "Download of $pack failed", e)
                            error = e.message?.takeIf { it.isNotBlank() } ?: e.javaClass.simpleName
                            false
                        }
                    _state.update { if (done) it - pack else it + (pack to PackDownload(failed = true, error = error)) }
                }
        }
    }

    /** Stops everything and waits until nothing writes any more (sign-out deletes the files next). */
    suspend fun cancelAll() {
        val running = synchronized(jobs) { jobs.values.toList().also { jobs.clear() } }
        running.forEach { it.cancelAndJoin() }
        _state.value = emptyMap()
    }
}

private const val TAG = "LanguageDownloads"
