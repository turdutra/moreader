package app.moreader.feature.reader.pdf

import android.content.Context
import android.net.Uri
import androidx.pdf.PdfDocument
import androidx.pdf.SandboxedPdfLoader
import app.moreader.feature.reader.speech.AndroidVoicebox
import app.moreader.feature.reader.speech.SentenceSpeech
import app.moreader.feature.reader.speech.SpeechEngine
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.withTimeout
import java.io.File
import java.util.Locale

/** Pages looked at for words before saying that there is nothing to read (a scanned book). */
private const val LOOK_AHEAD = 20

private const val OPEN_TIMEOUT_MS = 30_000L

/** The engine and what has to be closed with it. */
private class PdfSpeech(
    private val inner: SentenceSpeech,
    private val document: PdfDocument,
    private val scope: CoroutineScope,
) : SpeechEngine by inner {
    override fun close() {
        inner.close()
        scope.cancel()
        runCatching { document.close() }
    }
}

/**
 * Reads a PDF aloud from page [page] (0 for the first). It opens the file a second time, for its text, so that the voice
 * goes on when the screen is built again. Null when there is nothing to read.
 */
internal suspend fun createPdfSpeech(
    context: Context,
    file: File,
    page: Int,
    title: String,
    language: String?,
): SpeechEngine? {
    var document: PdfDocument? = null
    var engine: SpeechEngine? = null
    try {
        val opened = withTimeout(OPEN_TIMEOUT_MS) { SandboxedPdfLoader(context).openDocument(Uri.fromFile(file)) }
        document = opened
        val pages = SandboxedPages(opened)
        val start = page.coerceIn(0, maxOf(0, opened.pageCount - 1))
        val readable = (start until minOf(opened.pageCount, start + LOOK_AHEAD)).any { pages.text(it).isNotBlank() }
        if (readable) {
            val locale = language?.let(Locale::forLanguageTag) ?: Locale.getDefault()
            val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
            var speech: SentenceSpeech? = null
            val source =
                PdfSpeechSource(
                    pages,
                    start,
                    locale,
                    scope,
                    deliver = { request, block -> speech?.deliver(request, block) },
                    at = { speech?.at(it) },
                )
            speech = SentenceSpeech(source, title, 1f, { AndroidVoicebox(context, language, it) })
            engine = PdfSpeech(speech, opened, scope)
        }
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        // No document, no reading aloud.
    } finally {
        if (engine == null) document?.let { runCatching { it.close() } }
    }
    return engine
}
