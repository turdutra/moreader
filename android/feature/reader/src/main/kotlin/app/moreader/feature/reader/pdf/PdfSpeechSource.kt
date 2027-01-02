package app.moreader.feature.reader.pdf

import app.moreader.feature.reader.speech.SentenceSource
import app.moreader.feature.reader.speech.SpokenSentence
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import java.util.Locale

/** A sentence to speak and where it is: a sentence that goes over the page border has two places. */
internal data class PdfSentence(
    val spoken: String,
    val spans: List<Span>,
)

/** A sentence goes over at most this many pages; more is a page without full stops, which is then read page by page. */
private const val MAX_SPAN = 3

/**
 * The sentences of one page (0 for the first) to read aloud. The one that goes on over the page border is read whole
 * here, so the page after it leaves out its beginning, unless [fromHere] (reading starts on this page: everything that
 * is on it is read).
 */
internal suspend fun blockOf(
    pages: PdfPages,
    page: Int,
    locale: Locale,
    fromHere: Boolean = false,
): List<PdfSentence> {
    var sentences = sentencesOf(pages.text(page), locale)
    if (!fromHere && page > 0 && sentencesOf(pages.text(page - 1), locale).lastOrNull()?.finished == false) {
        sentences = sentences.drop(1)
    }
    return sentences.map { sentence ->
        var spoken = sentence.spoken
        val spans = mutableListOf(Span(page, sentence.start, sentence.end))
        var open = !sentence.finished
        var next = page + 1
        while (open && next < pages.pageCount && next <= page + MAX_SPAN) {
            val rest = sentencesOf(pages.text(next), locale).firstOrNull() ?: break
            // A word broken over the border is one word.
            spoken =
                if (spoken.endsWith('-') &&
                    rest.spoken.first().isLowerCase()
                ) {
                    spoken.dropLast(1) + rest.spoken
                } else {
                    "$spoken ${rest.spoken}"
                }
            spans += Span(next, rest.start, rest.end)
            open = !rest.finished
            next++
        }
        PdfSentence(spoken, spans)
    }
}

/**
 * Where [app.moreader.feature.reader.speech.SentenceSpeech] gets the text of a PDF: a page at a time, from [startPage].
 * [deliver] takes the answer to the ask with that number, [at] the place of the sentence that is being spoken.
 */
internal class PdfSpeechSource(
    private val pages: PdfPages,
    private val startPage: Int,
    private val locale: Locale,
    private val scope: CoroutineScope,
    private val deliver: (request: Int, block: List<SpokenSentence>) -> Unit,
    private val at: (JsonObject?) -> Unit,
) : SentenceSource {
    private var page = startPage
    private var block: List<PdfSentence> = emptyList()
    private var job: Job? = null

    override fun start(request: Int) = load(request, from = startPage, step = 1, fromHere = true)

    override fun next(request: Int) = load(request, from = page + 1, step = 1)

    override fun previous(request: Int) = load(request, from = page - 1, step = -1)

    /** The next page with something to say, in the direction of [step]; an empty block ends the reading. */
    private fun load(
        request: Int,
        from: Int,
        step: Int,
        fromHere: Boolean = false,
    ) {
        job?.cancel()
        job =
            scope.launch {
                var candidate = from
                var found: List<PdfSentence> = emptyList()
                try {
                    while (found.isEmpty() && candidate in 0 until pages.pageCount) {
                        found = blockOf(pages, candidate, locale, fromHere)
                        if (found.isEmpty()) candidate += step
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    // The document cannot be read any more: the reading ends.
                    found = emptyList()
                }
                if (found.isNotEmpty()) page = candidate
                block = found
                deliver(request, found.mapIndexed { index, sentence -> SpokenSentence(index.toString(), sentence.spoken) })
            }
    }

    override fun mark(id: String) {
        val sentence = id.toIntOrNull()?.let(block::getOrNull) ?: return
        at(sentenceJson(sentence.spans))
    }

    override fun stop() {
        job?.cancel()
        at(null)
    }
}
