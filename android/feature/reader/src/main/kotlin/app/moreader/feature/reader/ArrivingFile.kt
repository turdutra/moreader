package app.moreader.feature.reader

import kotlinx.coroutines.flow.StateFlow
import java.io.File
import java.io.IOException

/** The bytes [from] until [until] of a file. */
data class Span(
    val from: Long,
    val until: Long,
) {
    val length: Long get() = until - from
}

/**
 * A book that is opened while it is still on its way (ADR 0035): its file has the full length from the start, but where
 * nothing has arrived yet there are only zeros. Nobody may read a part of it without having waited for it ([await]).
 */
interface ArrivingFile {
    val size: Long

    /** How many readers wait for a part. */
    val waiting: StateFlow<Int>

    /** The server does not answer: what is missing is asked for again and again. */
    val trouble: StateFlow<Boolean>

    /** Runs [block] with the file, which stays where it is meanwhile (it moves once all of it is there). */
    suspend fun <T> withFile(block: suspend (File) -> T): T

    /** Has [spans] fetched before everything else, all at once, without waiting for them. */
    fun request(spans: List<Span>)

    /** Returns when [span] is in the file. @throws IOException when it will not come */
    suspend fun await(span: Span)

    /** Returns when the whole book is here and where it stays: not to be called in [withFile]. @throws IOException when it will not be */
    suspend fun awaitAll()

    /** A page is on screen: the rest may come. */
    fun shown()
}
