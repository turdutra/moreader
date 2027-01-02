@file:OptIn(ExperimentalReadiumApi::class)

package app.moreader.feature.reader.speech

import android.content.Context
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.readium.ReadiumBook
import app.moreader.feature.reader.readium.toReadiumLocator
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.readium.r2.shared.ExperimentalReadiumApi
import org.readium.r2.shared.publication.services.content.Content
import org.readium.r2.shared.publication.services.content.TextContentTokenizer
import org.readium.r2.shared.publication.services.content.content
import org.readium.r2.shared.util.Try
import org.readium.r2.shared.util.tokenizer.TextUnit
import java.io.File

/** The blocks of sentences of a book, read one at a time in either direction. */
internal interface SentenceBlocks {
    suspend fun next(): List<SpokenSentence>?

    suspend fun previous(): List<SpokenSentence>?
}

/**
 * [SentenceSource] over blocks read from the book itself (EPUB with server voices, ADR 0039: Readium's TTS navigator
 * never tells an engine what comes next). One block past the current one is read, so that it can be fetched ahead.
 */
internal class BlockSource(
    private val blocks: SentenceBlocks,
    private val scope: CoroutineScope,
    private val deliver: (request: Int, block: List<SpokenSentence>, ahead: List<String>) -> Unit,
    private val closed: () -> Unit = {},
) : SentenceSource {
    private val read = ArrayList<List<SpokenSentence>>()
    private var at = -1
    private var job: Job? = null

    private suspend fun readTo(index: Int): Boolean {
        while (read.size <= index) {
            val block = blocks.next() ?: return false
            if (block.isNotEmpty()) read += block
        }
        return true
    }

    private fun answer(
        request: Int,
        move: suspend () -> Unit,
    ) {
        val before = job
        job =
            scope.launch {
                before?.join()
                val block =
                    try {
                        move()
                        if (readTo(at)) read[at] else emptyList()
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Exception) {
                        emptyList()
                    }
                val ahead =
                    if (block.isNotEmpty() && runCatching { readTo(at + 1) }.getOrDefault(false)) {
                        read[at + 1].take(2).map { it.text }
                    } else {
                        emptyList()
                    }
                deliver(request, block, ahead)
            }
    }

    override fun start(request: Int) = answer(request) { at = 0 }

    override fun next(request: Int) = answer(request) { at++ }

    override fun previous(request: Int) =
        answer(request) {
            if (at > 0) {
                at--
            } else {
                var block = blocks.previous()
                while (block != null && block.isEmpty()) block = blocks.previous()
                // At the start of the book the first block is said again.
                if (block != null) read.add(0, block)
                at = 0
            }
        }

    override fun mark(id: String) = Unit

    override fun stop() {
        scope.cancel()
        closed()
    }
}

private class ContentBlocks(
    private val forward: Content.Iterator,
    private val backward: Content.Iterator,
    private val tokenizer: TextContentTokenizer,
) : SentenceBlocks {
    private var count = 0

    override suspend fun next(): List<SpokenSentence>? = forward.nextOrNull()?.let(::sentences)

    override suspend fun previous(): List<SpokenSentence>? = backward.previousOrNull()?.let(::sentences)

    private fun sentences(element: Content.Element): List<SpokenSentence> =
        tokenizer.tokenize(element).flatMap { piece ->
            when (piece) {
                is Content.TextElement -> piece.segments.map { it.text to it.locator }
                is Content.TextualElement -> listOf(piece.text.orEmpty() to piece.locator)
                else -> emptyList()
            }.filter { (text, _) -> text.any(Char::isLetterOrDigit) }
                .map { (text, locator) ->
                    SpokenSentence(
                        id = (count++).toString(),
                        text = text,
                        locator = Json.parseToJsonElement(locator.toJSON().toString()) as JsonObject,
                    )
                }
        }
}

/**
 * Reads an EPUB aloud sentence by sentence from [start]. It opens the book again for itself, so it goes on when the
 * reading screen is recreated or the app is in the background. Null when the book has no text to speak.
 */
suspend fun epubSentenceSpeech(
    context: Context,
    file: File,
    start: BookPosition?,
    title: String,
    voicebox: (Voicebox.Listener) -> Voicebox,
): SpeechEngine? {
    val book =
        when (val opened = ReadiumBook.open(context, file, BookFormat.Epub)) {
            is Try.Success -> opened.value
            is Try.Failure -> return null
        }
    var done = false
    try {
        val locator = start?.toReadiumLocator(book.publication, BookFormat.Epub)
        val content = book.publication.content(locator) ?: return null
        val blocks =
            ContentBlocks(
                content.iterator(),
                content.iterator(),
                TextContentTokenizer(book.publication.metadata.language, TextUnit.Sentence),
            )
        var speech: SentenceSpeech? = null
        val source =
            BlockSource(
                blocks,
                CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate),
                deliver = { request, block, ahead -> speech?.deliver(request, block, ahead) },
                closed = book::close,
            )
        return SentenceSpeech(source, title, speed = 1f, voicebox = voicebox).also {
            speech = it
            done = true
        }
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        return null
    } finally {
        if (!done) book.close()
    }
}
