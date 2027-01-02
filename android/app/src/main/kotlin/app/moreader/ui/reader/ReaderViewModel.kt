package app.moreader.ui.reader

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.moreader.audio.PlaybackPort
import app.moreader.data.api.ApiException
import app.moreader.data.api.ProgressInfoDto
import app.moreader.data.instep.InStepPlace
import app.moreader.data.instep.InStepPort
import app.moreader.data.instep.VoiceSource
import app.moreader.data.model.ItemKind
import app.moreader.data.reading.ReadingTimer
import app.moreader.data.reading.TrackedPage
import app.moreader.data.repo.ArrivingBook
import app.moreader.data.repo.BookChangedException
import app.moreader.data.repo.BookRepository
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.LocalBook
import app.moreader.data.repo.NoReadableFileException
import app.moreader.data.repo.NotArrivingException
import app.moreader.data.repo.SaveOutcome
import app.moreader.data.repo.toBookFormat
import app.moreader.data.repo.toLoadError
import app.moreader.feature.reader.BookFormat
import app.moreader.feature.reader.InStepQuestion
import app.moreader.feature.reader.NewerPosition
import app.moreader.feature.reader.ProgressSaver
import app.moreader.feature.reader.ReaderPage
import app.moreader.feature.reader.VoiceFollow
import app.moreader.feature.reader.locator.BookPosition
import app.moreader.feature.reader.locator.isFor
import app.moreader.feature.reader.prefs.ReaderPrefs
import app.moreader.feature.reader.prefs.ReaderPrefsStore
import app.moreader.feature.reader.prefs.ScopedPrefs
import app.moreader.feature.reader.readium.EpubAhead
import app.moreader.feature.reader.speech.ReadAloudState
import app.moreader.marks.mark
import app.moreader.marks.timed
import app.moreader.ui.common.TimeLeft
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.io.IOException

/** In a reader's [SavedStateHandle]: "Keep this place" was chosen, so it is a normal reading. */
internal const val PLACE_KEPT = "place-kept"

/** In a reader's [SavedStateHandle]: the visit to a clipping is over, so the book opens where it was read to. */
internal const val VISIT_OVER = "visit-over"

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
    /** Times what is read (ADR 0039); null where nothing is counted. */
    private val reading: ReadingTimer? = null,
    /** Read aloud counts as reading while it speaks. */
    aloud: Flow<ReadAloudState>? = null,
    /** The audiobook's place (ADR 0040); null where there is none to ask. */
    private val inStep: InStepPort? = null,
    /**
     * "Just look" (ADR 0039): the book opens at the saved place or the beginning and nothing of it is kept, until
     * [keepPlace] makes it a normal reading.
     */
    look: Boolean = false,
    /** A place up to this second is of an earlier reading (the "Next" of Continue): the book opens at its beginning. */
    private val since: Long = 0,
    /** "Listen" (ADR 0040, level 2): the sentences, and the audiobook's player. Null where there is neither. */
    voiceSource: VoiceSource? = null,
    player: PlaybackPort? = null,
    /** What outlives the process: how the book was opened ([look], [visit]) is asked again when Android made the screen anew. */
    private val handle: SavedStateHandle? = null,
) : ViewModel() {
    private val _looking = MutableStateFlow(look && handle?.get<Boolean>(PLACE_KEPT) != true)
    val looking: StateFlow<Boolean> = _looking.asStateFlow()

    /** "Only for this book" (ADR 0039): which settings are this book's is kept on the phone under this name. */
    private val book = repository.bookKey(itemId)

    private val _inStepQuestion = MutableStateFlow<InStepQuestion?>(null)

    /** The audiobook was used later and is somewhere else: the reader asks whether to go there. */
    val inStepQuestion: StateFlow<InStepQuestion?> = _inStepQuestion.asStateFlow()

    private var inStepSeconds = 0.0

    private val page = MutableStateFlow<ReaderPage?>(null)
    private var speaking = false
    private var listening = false

    private var visiting = false
    private var visited = handle?.get<Boolean>(VISIT_OVER) == true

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

    private val scoped =
        prefsStore.scoped.stateIn(viewModelScope, SharingStarted.Eagerly, ScopedPrefs())

    val prefs: StateFlow<ReaderPrefs> =
        scoped.map { it.of(book) }.stateIn(viewModelScope, SharingStarted.Eagerly, ReaderPrefs())

    val onlyThisBook: StateFlow<Boolean> =
        scoped.map { it.hasOwn(book) }.stateIn(viewModelScope, SharingStarted.Eagerly, false)

    fun setOnlyThisBook(own: Boolean) {
        viewModelScope.launch { prefsStore.setOwn(book, own) }
    }

    /** What the user's own position is, kept for "stay here" after a newer one was offered. */
    private var mine: BookPosition? = null

    /** The user read somewhere in this sitting: only that may be sent over another device's place. */
    private var read = false
    private var offered: ProgressInfoDto? = null

    private var dismissed = false
    private var format: BookFormat? = null

    private var follower: VoiceFollower? = null

    /** "Listen" for this book: only an EPUB has it. */
    val voice: VoiceFollow?
        get() = follower

    private val saver =
        ProgressSaver<BookPosition>(saves, delayMs = saveDelayMs) { position -> taken(position, repository.keep(itemId, position)) }

    /** What is left to read, once the pace of enough pages is known and unless switched off. */
    val timeLeft: StateFlow<TimeLeft?> =
        combine(page, reading?.perPage ?: flowOf(null), prefs) { shown, perPage, prefs ->
            if (shown == null || perPage == null || !prefs.showTimeLeft) {
                null
            } else {
                TimeLeft(shown.chapterLeft?.times(perPage), shown.bookLeft?.times(perPage))
            }
        }.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    init {
        if (voiceSource != null && player != null && kind == ItemKind.Epub) {
            follower = VoiceFollower(itemId, viewModelScope, voiceSource, player, ::followed, ::afterThePage)
            follower?.let(::watchVoice)
        }
        open()
        if (reading != null && aloud != null) {
            viewModelScope.launch {
                combine(load, aloud) { loaded, state ->
                    loaded is ReaderLoad.Ready && state.bookKey == loaded.book.file.path && state.speech.playing
                }.distinctUntilChanged().collect {
                    speaking = it
                    if (!_looking.value) reading.speaking(viewModelScope, it)
                }
            }
        }
    }

    /** Listening from the page: one question less, and listening time is not also reading time. */
    private fun watchVoice(voice: VoiceFollower) {
        viewModelScope.launch {
            voice.state
                .map { it.on }
                .distinctUntilChanged()
                .collect { if (it) _inStepQuestion.value = null }
        }
        viewModelScope.launch {
            voice.state.map { it.on && it.playing }.distinctUntilChanged().collect {
                listening = it
                if (it) reading?.leave()
            }
        }
    }

    /** "Listen" is there for a book that is really being read: not while just looking or on a visit. */
    private fun allowVoice() {
        follower?.allow(load.value is ReaderLoad.Ready && !_looking.value && !visiting)
    }

    /** The voice reached a sentence: the page is there, and so is the reading. */
    private fun followed(position: BookPosition) {
        if (_looking.value || visiting) return
        shown = position
        mine = position
        moved = true
        read = true
        saver.report(position)
    }

    /** A screen of the book is shown: it is timed, unless it is a visit to a clipping. */
    fun onPage(shown: ReaderPage) {
        page.value = shown
        val timer = reading ?: return
        if (_looking.value || listening) return
        if (visiting && clock() >= turningUntil) {
            timer.leave()
        } else {
            timer.page(viewModelScope, TrackedPage(shown.key, shown.words, window = shown.window), shown.turned || speaking)
        }
    }

    fun readingHidden() {
        reading?.hide()
    }

    fun readingShown() {
        if (!_looking.value) reading?.show(viewModelScope)
    }

    fun retry() {
        _load.value = ReaderLoad.Loading()
        open()
    }

    /** The book on its way, while it is read. */
    private var arriving: ArrivingBook? = null

    /** Reading it in parts did not work out: the next try fetches it as a whole. */
    private var asWhole = false

    private fun leaveArriving() {
        arriving?.let { repository.leave(itemId, it) }
        arriving = null
    }

    private fun open() {
        leaveArriving()
        val format = kind.toBookFormat()
        if (format == null) {
            _load.value = ReaderLoad.Failed(LoadError.Unexpected)
            return
        }
        mark { "book.load item=$itemId kind=${kind.wire}" }
        viewModelScope.launch {
            try {
                // A book on the device opens at once, at the place stored here: nothing waits for the network.
                val here = timed({ "book.here" }) { repository.onDevice(itemId, kind) }
                // The book may be opened again while it is read (see [watchArrival]): a visit that is over stays over.
                val spot = if (visited) null else visit?.invoke()
                visiting = spot != null
                val (book, asked) = if (here != null) here to null else fetch(format, spot)
                val row = if (_looking.value) null else timed({ "book.begin" }) { repository.startReading(itemId) }
                val saved =
                    if (here != null || asked == null) repository.localPosition(itemId, book.format, since) else asked
                opened = saved
                if (visiting) _returnTo.value = saved
                mark { "book.ready item=$itemId local=${here != null} bytes=${book.file.length()}" }
                _load.value = ReaderLoad.Ready(book, spot ?: saved)
                allowVoice()
                book.arriving?.let(::watchArrival)
                if (_looking.value) {
                    this@ReaderViewModel.format = book.format
                } else {
                    watchServer(book, row, saved)
                    if (spot == null && book.format == BookFormat.Epub) offerInStep(saved)
                }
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

    /** The book from the server, and the place it keeps, which is asked for while the book is on its way. */
    private suspend fun fetch(
        format: BookFormat,
        spot: BookPosition?,
    ): Pair<LocalBook, BookPosition?> =
        coroutineScope {
            val place =
                async {
                    // A position that cannot be read is no reason not to open the book.
                    try {
                        timed({ "book.position" }) { repository.position(itemId, format, since) }
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Exception) {
                        null
                    }
                }
            val book =
                timed({ "book.fetch" }) {
                    inParts { spot ?: place.await() } ?: repository.prepare(itemId, kind) { bytes, total ->
                        _load.value = ReaderLoad.Loading(if (total > 0) (bytes.toFloat() / total).coerceIn(0f, 1f) else null)
                    }
                }
            book to place.await()
        }

    /** The book, to be read while it is on its way: with what its first page needs asked for. Null: only as a whole. */
    private suspend fun inParts(opensAt: suspend () -> BookPosition?): LocalBook? {
        if (asWhole) return null
        val book =
            try {
                repository.arrive(itemId, kind, viewModelScope)
            } catch (_: ApiException) {
                null // what is wrong is said by the request for all of it
            }
        val parts = book?.arriving ?: return null
        arriving = parts
        try {
            EpubAhead.prepare(parts) { opensAt()?.href }
            return book
        } catch (e: NotArrivingException) {
            leaveArriving()
            val why = parts.failure.value
            // Another file by now, or a server that sends no parts.
            if (why is ApiException || why is BookChangedException) return null
            throw why as? IOException ?: e
        }
    }

    /** The rest of the book does not come. Pages that are here are no use when the next one is not. */
    private fun watchArrival(parts: ArrivingBook) {
        viewModelScope.launch {
            val why = parts.failure.first { it != null }!!
            if (arriving !== parts) return@launch
            if (why is BookChangedException) {
                // Opened again where it is, from a whole copy of what the server has now.
                asWhole = true
                retry()
                return@launch
            }
            leaveArriving()
            if (why is ApiException) repository.refused(itemId, why)
            _load.value = ReaderLoad.Failed(why.toLoadError())
        }
    }

    /**
     * What the page on screen does not need waits for it: the map of a whole book is some hundred KB, and the book's first
     * chapter comes over the same line (ADR 0035). Not for ever: the page may be slow.
     */
    private suspend fun afterThePage() {
        withTimeoutOrNull(PAGE_FIRST_MS) { page.first { it != null } }
    }

    /** "You listened on, to about here", asked of the audiobook's place. */
    private fun offerInStep(saved: BookPosition?) {
        val port = inStep ?: return
        viewModelScope.launch {
            // Chosen on the book's page: the reader goes there, and the sooner the better.
            if (!port.isAsked(itemId)) afterThePage()
            val here = saved?.let { place -> place.progression?.let { InStepPlace(place.href, it) } }
            val offer = timed({ "instep.offer item=$itemId" }) { port.forReading(itemId, here) } ?: return@launch
            val place = offer.place ?: return@launch
            // A page turned while this was on its way: the reader is reading.
            if (moved || visiting || follower?.state?.value?.on == true) return@launch
            inStepSeconds = offer.seconds
            _inStepQuestion.value =
                InStepQuestion(
                    BookPosition(place.href, type = BookPosition.EPUB_TYPE, progression = place.progression),
                    offer.title,
                    asked = offer.asked,
                )
        }
    }

    /** Going there is reading on; "no" is remembered until the audiobook moves. */
    fun answerInStep(accept: Boolean) {
        if (_inStepQuestion.value == null) return
        _inStepQuestion.value = null
        if (accept) {
            moved = true
        } else {
            saves.launch { inStep?.decline(itemId, inStepSeconds) }
        }
    }

    fun dismissInStep() {
        _inStepQuestion.value = null
    }

    /** When another device turns out to be further, the reader is asked. */
    private fun watchServer(
        book: LocalBook,
        row: ProgressInfoDto?,
        start: BookPosition?,
    ) {
        format = book.format
        viewModelScope.launch {
            val theirs = repository.movedElsewhere(itemId, row)?.takeIf { it.updatedAt > since } ?: return@launch
            val position = usable(theirs) ?: return@launch
            val current = shown ?: start
            if (current != null && sameSpot(position, current)) return@launch
            // Visiting a clipping: the place to go back to is theirs, unless reading here still waits to be sent.
            if (visiting && !repository.unsent(itemId)) {
                repository.answer(theirs, jump = true)
                _returnTo.value = position
            } else {
                offer(theirs, position)
            }
        }
    }

    private fun usable(row: ProgressInfoDto): BookPosition? = BookPosition.fromJson(row.locator)?.takeIf { it.isFor(format!!) }

    private suspend fun offer(
        theirs: ProgressInfoDto,
        position: BookPosition,
    ) {
        offered = theirs
        if (dismissed) return
        val name = repository.deviceName(theirs.deviceId)
        // Answered or waved away while the name was on its way.
        if (dismissed || offered !== theirs) return
        _newer.value = NewerPosition(position, name)
    }

    /** The reader moved: remember it and save it a few seconds after it stops moving. */
    fun onPosition(position: BookPosition) {
        shown = position
        if (_looking.value) return
        // While the page goes with the voice, the place is the sentence's ([followed]), not the top of the page.
        if (follower?.state?.value?.let { it.on && it.following } == true) return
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
        read = true
        saver.report(position)
    }

    /** The user is turning pages or moving about: what comes next is where they are. */
    fun userTurned() {
        moved = true
        if (visiting) turningUntil = clock() + TURN_MS
    }

    /** Read aloud was started: deliberate reading, from what is on screen. */
    fun readHere() {
        if (!visiting || _looking.value) return
        endVisit()
        shown?.let {
            mine = it
            read = true
            saver.report(it)
        }
    }

    /** "Back to where I was": the visit is over, and the reader goes to the returned place. */
    fun endVisit() {
        if (visiting) {
            opened = _returnTo.value
            moved = false
            visited = true
            handle?.set(VISIT_OVER, true)
        }
        visiting = false
        _returnTo.value = null
        allowVoice()
    }

    /** Where a rebuilt reader opens: where it was, else where the book was opened. */
    fun resumeAt(start: BookPosition?): BookPosition? = shown ?: start

    /** "Keep this place": from here on it is a normal reading, starting where the book is now. */
    fun keepPlace() {
        if (!_looking.value) return
        _looking.value = false
        handle?.set(PLACE_KEPT, true)
        allowVoice()
        val ready = load.value as? ReaderLoad.Ready ?: return
        viewModelScope.launch {
            val row = repository.startReading(itemId)
            shown?.let {
                mine = it
                moved = true
                read = true
                saver.report(it)
            }
            watchServer(ready.book, row, ready.start)
        }
    }

    /** The screen paused or closed: save now, and tell the server what it was not told yet. */
    fun flush() {
        val saving = saver.flush()
        saves.launch {
            saving?.join()
            mine?.let { taken(it, repository.settle(itemId)) }
        }
    }

    override fun onCleared() {
        reading?.leave()
        leaveArriving()
        (load.value as? ReaderLoad.Ready)?.let { onLeave(it.book.file.path) }
    }

    fun updatePrefs(transform: (ReaderPrefs) -> ReaderPrefs) {
        viewModelScope.launch { prefsStore.update(transform) }
    }

    /** The answer to "jump to the newer position?". */
    fun answerNewer(accept: Boolean) {
        val theirs = offered ?: return
        offered = null
        _newer.value = null
        if (accept) {
            follower?.letGo()
            // They went to another place: what was compared with the old one is moot.
            _inStepQuestion.value = null
            // The reader jumps to it; its own position reports then save as usual.
            saver.cancel()
            val position = format?.let { usable(theirs) }
            mine = position
            opened = position
            moved = false
            read = false
            saves.launch { repository.answer(theirs, jump = true) }
        } else {
            val position = mine.takeIf { read }
            saves.launch {
                repository.answer(theirs, jump = false)
                // Keep reading here, dated after theirs. Without a turn of the user's there is nothing to say.
                if (position != null) repository.save(itemId, position, notBefore = theirs.updatedAt)
            }
        }
    }

    /**
     * The question was waved away: not an answer. Nothing is sent for this item (positions stay on the phone) and the
     * next opening asks again.
     */
    fun dismissNewer() {
        dismissed = true
        _newer.value = null
    }

    /** What saving [position] came to; false: try again. */
    private suspend fun taken(
        position: BookPosition,
        outcome: SaveOutcome,
    ): Boolean =
        when (outcome) {
            SaveOutcome.Saved -> {
                true
            }

            is SaveOutcome.Failed -> {
                false
            }

            is SaveOutcome.Newer -> {
                val current = outcome.current
                val theirs = BookPosition.fromJson(current.locator)
                if (theirs != null && sameSpot(theirs, position)) {
                    // Nothing to choose: the same place. Ours goes after it.
                    repository.save(itemId, position, notBefore = current.updatedAt) is SaveOutcome.Saved
                } else {
                    // The position is on the phone; the send waits for the answer.
                    if (theirs != null) offer(current, theirs)
                    true
                }
            }
        }

    private companion object {
        /** How long after a gesture the position it leads to may arrive. */
        const val TURN_MS = 3_000L

        /** How long what can wait does wait for the first page, as in a comic. */
        const val PAGE_FIRST_MS = 3_000L
    }

    private fun sameSpot(
        a: BookPosition,
        b: BookPosition,
    ): Boolean = kotlin.math.abs((a.totalProgression ?: 0.0) - (b.totalProgression ?: 0.0)) < 0.005 &&
        (a.href == b.href || a.totalProgression == b.totalProgression)
}
