package app.moreader.translate

import android.content.Context
import android.util.Log
import app.moreader.data.lang.Translation
import app.moreader.data.lang.Translator
import app.moreader.data.lang.primaryLanguage
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.gms.tasks.Task
import com.google.mlkit.common.model.DownloadConditions
import com.google.mlkit.common.model.RemoteModelManager
import com.google.mlkit.nl.translate.TranslateLanguage
import com.google.mlkit.nl.translate.TranslateRemoteModel
import com.google.mlkit.nl.translate.TranslatorOptions
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import com.google.mlkit.common.MlKit as MlKitEngine
import com.google.mlkit.nl.translate.Translation as MlKit
import com.google.mlkit.nl.translate.Translator as MlKitClient

/** English is part of the engine: it needs no downloaded model. */
private const val BUILT_IN = "en"

private const val TAG = "MlKitTranslator"

/**
 * [Translator] over ML Kit's on-device translation (ADR 0007). The text never leaves the phone; the models are
 * fetched from Google when the user asks for them on the Languages screen, never by a translation. ML Kit needs
 * Google Play services: without them [available] is false and nothing of ML Kit is touched.
 */
class MlKitTranslator(
    context: Context,
) : Translator {
    private val app = context.applicationContext

    // Everything of ML Kit is behind this, so it is also where ML Kit starts: its own provider, which would do that
    // whenever the app starts, is taken out of the manifest.
    override val available: Boolean
        get() = started || start()

    @Volatile
    private var started = false

    /** Asked again as long as the answer is no: Play services can be in the middle of an update when it is first asked. */
    @Synchronized
    private fun start(): Boolean {
        if (started) return true
        started =
            try {
                val served = GoogleApiAvailability.getInstance().isGooglePlayServicesAvailable(app) == ConnectionResult.SUCCESS
                if (served) initializeOnce()
                served
            } catch (e: Exception) {
                Log.w(TAG, "ML Kit cannot start", e)
                false
            }
        return started
    }

    /** ML Kit throws when it is started a second time in one process: then it runs, which is all that is asked. */
    private fun initializeOnce() {
        try {
            MlKitEngine.initialize(app)
        } catch (e: IllegalStateException) {
            Log.i(TAG, "ML Kit runs already", e)
        }
    }

    private var client: Pair<Pair<String, String>, MlKitClient>? = null

    override fun supported(): List<String> = if (available) TranslateLanguage.getAllLanguages() else emptyList()

    override fun supports(language: String): Boolean = available && code(language) != null

    override suspend fun downloaded(): Set<String> {
        if (!available) return emptySet()
        return try {
            RemoteModelManager
                .getInstance()
                .getDownloadedModels(TranslateRemoteModel::class.java)
                .await()
                .map { it.language }
                .toSet() + BUILT_IN
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            setOf(BUILT_IN)
        }
    }

    override suspend fun download(
        language: String,
        wifiOnly: Boolean,
    ): Boolean {
        if (!available) return false
        val code = code(language) ?: return false
        // Whether the network is all right is the caller's decision (the app's Wi-Fi rule also knows VPNs, which
        // ML Kit's own "require Wi-Fi" does not).
        // Failures are thrown, not swallowed: the Languages screen shows ML Kit's reason (a blocked host, Play
        // services missing or updating), which a bare "it failed" cannot tell the user.
        RemoteModelManager.getInstance().download(model(code), DownloadConditions.Builder().build()).await()
        return true
    }

    override suspend fun delete(language: String) {
        val code = code(language) ?: return
        if (!available || code == BUILT_IN) return
        close()
        attempt { RemoteModelManager.getInstance().deleteDownloadedModel(model(code)).await() }
    }

    override suspend fun translate(
        text: String,
        source: String,
        target: String,
    ): Translation {
        if (!available) return Translation.Unavailable
        val from = code(source) ?: return Translation.Unsupported(source)
        val to = code(target) ?: return Translation.Unsupported(target)
        if (from == to) return Translation.Done(text)
        val missing = listOf(from, to) - downloaded()
        if (missing.isNotEmpty()) return Translation.ModelMissing(missing)
        return try {
            Translation.Done(client(from, to).translate(text).await())
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            Translation.Failed
        }
    }

    override fun release() = close()

    private fun code(language: String): String? = primaryLanguage(language)?.let { TranslateLanguage.fromLanguageTag(it) }

    private fun model(code: String) = TranslateRemoteModel.Builder(code).build()

    private fun client(
        source: String,
        target: String,
    ): MlKitClient {
        client?.takeIf { it.first == source to target }?.let { return it.second }
        close()
        val options =
            TranslatorOptions
                .Builder()
                .setSourceLanguage(source)
                .setTargetLanguage(target)
                .build()
        return MlKit.getClient(options).also { client = (source to target) to it }
    }

    private fun close() {
        client?.second?.close()
        client = null
    }

    private suspend fun attempt(block: suspend () -> Unit): Boolean =
        try {
            block()
            true
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            false
        }

    private suspend fun <T> Task<T>.await(): T =
        suspendCancellableCoroutine { continuation ->
            addOnCompleteListener { task ->
                val error = task.exception
                when {
                    task.isCanceled -> continuation.cancel()
                    error != null -> continuation.resumeWithException(error)
                    else -> continuation.resume(task.result)
                }
            }
        }
}
