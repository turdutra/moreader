package app.moreader.ui.reader

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.model.ItemKind
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.LocalBook
import app.moreader.data.repo.NoReadableFileException
import app.moreader.data.repo.SaveOutcome
import app.moreader.data.repo.toBookFormat
import app.moreader.data.repo.toLoadError
import app.moreader.feature.reader.NewerPosition
import app.moreader.feature.reader.ProgressSaver
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.locator.isFor
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

sealed interface ReaderLoad {
    /** [fraction] of the download, or null while the size is not known yet. */
    data class Loading(
        val fraction: Float? = null,
    ) : ReaderLoad

    data class Failed(
        val error: LoadError,
        /** The item has no file on disk. */
        val noFile: Boolean = false,
    ) : ReaderLoad

    /** [start] is where the server says the user left off (null: the first page). */
    data class Ready(
        val book: LocalBook,
        val start: BookPosition?,
    ) : ReaderLoad
}

/**
 * Opens one book: downloads it, reads the saved position, then saves the new ones (debounced) and
 * watches for a newer position from another device (the server's `409`).
 *
 * Positions are saved on [saveScope], the app-wide scope that outlives this screen (like the comic reader's):
 * the final save when the reader closes would be cancelled with `viewModelScope` right after the back
 * navigation. The saver runs on the main thread (its state is not thread-safe), so the scope's job is kept
 * and its dispatcher is replaced by `Dispatchers.Main.immediate`.
 */
class ReaderViewModel(
    private val repository: BookRepository,
    private val itemId: Long,
    private val kind: ItemKind,
    val title: String,
    private val prefsStore: ReaderPrefsStore,
    saveScope: CoroutineScope,
    saveDelayMs: Long = ProgressSaver.DEFAULT_DELAY_MS,
    /** The book was left (not merely redrawn): reading it aloud stops. */
    private val onLeave: (bookKey: String) -> Unit = {},
    /**
     * Opened at a clipping: the place to show instead of the saved one. It is a visit: nothing is saved, so the place
     * the user had reached stays, until they turn a page themselves.
     */
    private val visit: (suspend () -> BookPosition?)? = null,
    private val clock: () -> Long = System::currentTimeMillis,
) : ViewModel() {
    private var visiting = false

    /** While visiting: a position reported before this time is the user's own turn. */
    private var turningUntil = 0L

    private val _returnTo = MutableStateFlow<BookPosition?>(null)

    /** While visiting: where the user really is, to go back to. */
    val returnTo: StateFlow<BookPosition?> = _returnTo.asStateFlow()

    /** Where the book is on screen, for a reader that is rebuilt (another screen came and went). */
    private var shown: BookPosition? = null

    /** Where the book opened, and whether the user went anywhere from there. */
    private var opened: BookPosition? = null
    private var moved = false
    private val saves = CoroutineScope(saveScope.coroutineContext + Dispatchers.Main.immediate)

    private val _load = MutableStateFlow<ReaderLoad>(ReaderLoad.Loading())
    val load: StateFlow<ReaderLoad> = _load.asStateFlow()

    private val _newer = MutableStateFlow<NewerPosition?>(null)

    /** A position from another device that is further along: the reader asks whether to jump. */
    val newer: StateFlow<NewerPosition?> = _newer.asStateFlow()

    val prefs: StateFlow<ReaderPrefs> =
        prefsStore.prefs.stateIn(viewModelScope, SharingStarted.Eagerly, ReaderPrefs())

    /** What the user's own position is, kept for "stay here" after a newer one was offered. */
    private var mine: BookPosition? = null
    private var newerUpdatedAt = 0L

    private val saver =
        ProgressSaver<BookPosition>(saves, delayMs = saveDelayMs) { position -> send(position) }

    init {
        open()
    }

    fun retry() {
        _load.value = ReaderLoad.Loading()
        open()
    }

    private fun open() {
        val format = kind.toBookFormat()
        if (format == null) {
            _load.value = ReaderLoad.Failed(LoadError.Unexpected)
            return
        }
        viewModelScope.launch {
            try {
                // A book on the device opens at once, at the place stored here: nothing waits for the network.
                val here = repository.onDevice(itemId, kind)
                val book =
                    here ?: repository.prepare(itemId, kind) { bytes, total ->
                        _load.value = ReaderLoad.Loading(if (total > 0) (bytes.toFloat() / total).coerceIn(0f, 1f) else null)
                    }
                val spot = visit?.invoke()
                visiting = spot != null
                val row: ProgressInfoDto?
                val saved =
                    if (here != null) {
                        row = repository.localRow(itemId)
                        repository.localPosition(itemId, book.format)
                    } else {
                        // It came from the server just now. A position that cannot be read is no reason not to open it.
                        val asked =
                            try {
                                repository.position(itemId, book.format)
                            } catch (e: CancellationException) {
                                throw e
                            } catch (_: Exception) {
                                repository.localPosition(itemId, book.format)
                            }
                        row = repository.localRow(itemId)
                        asked
                    }
                opened = saved
                if (visiting) _returnTo.value = saved
                _load.value = ReaderLoad.Ready(book, spot ?: saved)
                watchServer(book, row?.updatedAt, saved)
                if (here != null) viewModelScope.launch { repository.revalidate(itemId, kind) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: NoReadableFileException) {
                _load.value = ReaderLoad.Failed(LoadError.Unexpected, noFile = true)
            } catch (e: Exception) {
                _load.value = ReaderLoad.Failed(e.toLoadError())
            }
        }
    }

    /** When the server's position arrives and another device saved it later, the reader is asked. */
    private fun watchServer(
        book: LocalBook,
        knownAt: Long?,
        start: BookPosition?,
    ) {
        viewModelScope.launch {
            val theirs = repository.serverRow(itemId) ?: return@launch
            if (knownAt != null && theirs.updatedAt <= knownAt) return@launch
            val position = BookPosition.fromJson(theirs.locator)?.takeIf { it.isFor(book.format) } ?: return@launch
            val current = shown ?: start
            if (current != null && sameSpot(position, current)) return@launch
            // Without a stored place and before any turn, the start of the book is no place to defend.
            if (current == null && sameSpot(position, BookPosition(position.href, totalProgression = 0.0))) return@launch
            newerUpdatedAt = theirs.updatedAt
            val name = repository.deviceName(theirs.deviceId)
            if (visiting) _returnTo.value = position else _newer.update { it ?: NewerPosition(position, name) }
        }
    }

    /** The reader moved: remember it and save it a few seconds after it stops moving. */
    fun onPosition(position: BookPosition) {
        shown = position
        if (visiting) {
            // The jump itself, a rotation, a change of font size: not the user's place.
            if (clock() >= turningUntil) return
            endVisit()
            moved = true
        }
        mine = position
        // Opening a book is not reading it: the place it opened at is never saved back (it could be older than
        // what another device has), only where the user goes from there.
        if (!moved && sameSpot(position, opened ?: BookPosition(position.href, totalProgression = 0.0))) return
        moved = true
        saver.report(position)
    }

    /** The user is turning pages or moving about: what comes next is where they are. */
    fun userTurned() {
        moved = true
        if (visiting) turningUntil = clock() + TURN_MS
    }

    /** Read aloud was started: deliberate reading, from what is on screen. */
    fun readHere() {
        if (!visiting) return
        endVisit()
        shown?.let {
            mine = it
            saver.report(it)
        }
    }

    /** "Back to where I was": the visit is over, and the reader goes to the returned place. */
    fun endVisit() {
        if (visiting) {
            opened = _returnTo.value
            moved = false
        }
        visiting = false
        _returnTo.value = null
    }

    /** Where a rebuilt reader opens: where it was, else where the book was opened. */
    fun resumeAt(start: BookPosition?): BookPosition? = shown ?: start

    /** The screen paused or closed: save now. */
    fun flush() = saver.flush()

    override fun onCleared() {
        (load.value as? ReaderLoad.Ready)?.let { onLeave(it.book.file.path) }
    }

    fun updatePrefs(transform: (ReaderPrefs) -> ReaderPrefs) {
        viewModelScope.launch { prefsStore.update(transform) }
    }

    /** The answer to "jump to the newer position?". */
    fun answerNewer(accept: Boolean) {
        val offer = _newer.value ?: return
        _newer.value = null
        if (accept) {
            // The reader jumps to it; its own position reports then save as usual.
            saver.cancel()
            mine = offer.position
            opened = offer.position
            moved = false
        } else {
            val position = mine ?: return
            // Keep reading here: the next save carries a time that beats the other device's.
            saves.launch { repository.save(itemId, position, notBefore = newerUpdatedAt) }
        }
    }

    private suspend fun send(position: BookPosition): Boolean {
        // Not over the newer position the user has not answered about yet.
        if (_newer.value != null) return true
        return when (val outcome = repository.save(itemId, position)) {
            SaveOutcome.Saved -> {
                true
            }

            is SaveOutcome.Failed -> {
                false
            }

            is SaveOutcome.Newer -> {
                val current = outcome.current
                val theirs = BookPosition.fromJson(current.locator)
                if (theirs == null || sameSpot(theirs, position)) {
                    // Nothing to choose: a locator this book cannot use, or the same place. Overwrite it.
                    repository.save(itemId, position, notBefore = current.updatedAt) is SaveOutcome.Saved
                } else {
                    newerUpdatedAt = current.updatedAt
                    _newer.update { NewerPosition(theirs, repository.deviceName(current.deviceId)) }
                    true
                }
            }
        }
    }

    private companion object {
        /** How long after a gesture the position it leads to may arrive. */
        const val TURN_MS = 3_000L
    }

    private fun sameSpot(
        a: BookPosition,
        b: BookPosition,
    ): Boolean = kotlin.math.abs((a.totalProgression ?: 0.0) - (b.totalProgression ?: 0.0)) < 0.005 &&
        (a.href == b.href || a.totalProgression == b.totalProgression)
}
