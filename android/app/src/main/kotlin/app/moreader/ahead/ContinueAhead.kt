package app.moreader.ahead

import android.content.Context
import android.util.Log
import app.moreader.comic.ApiPageSource
import app.moreader.comic.ComicSettingsStore
import app.moreader.comic.KnownComic
import app.moreader.comic.KnownComics
import app.moreader.data.api.ApiException
import app.moreader.data.api.MoreaderApi
import app.moreader.data.model.ContinueItem
import app.moreader.data.model.ItemKind
import app.moreader.data.phone.PhoneIds
import app.moreader.data.repo.RecentFiles
import app.moreader.data.sync.ProgressStore
import app.moreader.feature.comic.ComicWindow
import app.moreader.feature.comic.firstImages
import app.moreader.imagesFrom
import app.moreader.marks.mark
import app.moreader.ui.comic.ComicViewModel
import coil3.ImageLoader
import coil3.annotation.ExperimentalCoilApi
import coil3.decode.BlackholeDecoder
import coil3.network.HttpException
import coil3.request.ErrorResult
import coil3.request.ImageRequest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onStart
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.io.IOException

/** When something may be fetched that nobody asked for. */
class AheadConditions(
    /** The server is there, the network costs nothing, and neither data nor battery is being saved. */
    val allowed: () -> Boolean,
    /** Something may have changed about [allowed]. */
    val changes: Flow<Unit>,
    /** The app is asking the server for something, or getting it. */
    val busy: () -> Boolean,
    /** What the server knew when the app was started has been taken over: the places are those of every device. */
    val synced: suspend () -> Boolean,
)

/**
 * Makes the books that are read at the moment ready while the Library is looked at, so that going on with them does not wait
 * for the server (ADR 0035): of a comic the page the user is at and the [PAGES_EACH] - 1 after it, in the reader's own page
 * cache; of an EPUB the list of its files.
 *
 * It is not reading: nothing is saved, sent or marked. It is cheap and leaves nothing behind: only the first [ROW] books of the
 * Continue row, read within the last [DAYS] days; see [AheadLine] for the limits of one start of the app; one page after the
 * other, when nothing else is on the line; and what was made ready for a book goes when it is not one of those any more and was not
 * opened. A page is asked for once per start.
 */
class ContinueAhead(
    private val context: Context,
    private val api: MoreaderApi,
    private val progress: ProgressStore,
    private val settings: ComicSettingsStore,
    private val recentFiles: RecentFiles,
    private val prepared: PreparedPages,
    private val line: AheadLine,
    /** The comic reader's: what is made ready goes into its disk cache. */
    private val readersLoader: () -> ImageLoader,
    /** The item is on this phone, whole. */
    private val onPhone: suspend (Long, ItemKind) -> Boolean,
    private val conditions: AheadConditions,
    private val clock: () -> Long = System::currentTimeMillis,
    private val lookEveryMs: Long = 250,
) {
    @OptIn(ExperimentalCoilApi::class)
    private val loader by lazy {
        readersLoader()
            .newBuilder()
            .components {
                add(imagesFrom { line })
                add(BlackholeDecoder.Factory())
            }.memoryCache(null)
            .build()
    }

    /** What was asked for, whatever came of it. */
    private val asked = mutableSetOf<String>()

    /** Items of which the server refused a page. */
    private val refused = mutableSetOf<Long>()

    private val lock = Any()
    private var closed = false

    /** More than one while a window that was turned makes room for the next. */
    private val running = mutableSetOf<Job>()

    /**
     * Makes ready what [row] holds, for as long as it runs: while the Library is on screen. Cancelling it ends what is on its
     * way.
     */
    suspend fun run(
        row: Flow<List<ContinueItem>>,
        window: ComicWindow,
        known: KnownComics,
    ) = withContext(Dispatchers.Default) {
        val job = currentCoroutineContext().job
        val goes = synchronized(lock) { (!closed).also { if (it) running += job } }
        if (!goes) return@withContext
        job.invokeOnCompletion { synchronized(lock) { running -= job } }
        val allowed = conditions.changes.onStart { emit(Unit) }.map { conditions.allowed() }
        combine(row.map(::recent), allowed, ::Pair).distinctUntilChanged().collectLatest { (books, may) ->
            try {
                prepare(books, may, window, known)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                // The server, or a phone so full that nothing can be written down (which Room says with an exception of its
                // own): a book that is not ready is opened as ever, and nobody asked for this.
                Log.i("ContinueAhead", "not made ready: ${e.javaClass.simpleName}")
            }
        }
    }

    /** Signing out: nothing comes any more once this has returned. */
    suspend fun close() {
        val jobs = synchronized(lock) {
            closed = true
            running.toList()
        }
        jobs.forEach { it.cancelAndJoin() }
    }

    /** From now on these are the reader's own pages. */
    suspend fun opened(itemIds: Set<Long>) = prepared.forget(itemIds)

    private fun recent(row: List<ContinueItem>): List<ContinueItem> =
        row.take(ROW).filter {
            (it.kind == ItemKind.Comic || it.kind == ItemKind.Epub) &&
                !PhoneIds.isPhone(it.itemId) &&
                clock() / 1000 - it.updatedAt <= DAYS * 24 * 60 * 60
        }

    private suspend fun prepare(
        books: List<ContinueItem>,
        may: Boolean,
        window: ComicWindow,
        known: KnownComics,
    ) {
        if (!free(SETTLED_LOOKS) || !conditions.synced()) return
        for ((item, pages) in prepared.all()) {
            if (books.none { it.itemId == item }) drop(item, pages)
        }
        if (!may) return
        // The page each of them opens at first, then what follows.
        val rest = mutableListOf<Pair<Long, List<String>>>()
        for (book in books) {
            try {
                if (onPhone(book.itemId, book.kind)) continue
                if (book.kind == ItemKind.Epub) {
                    listFiles(book.itemId)
                    continue
                }
                val pages = pagesOf(book, window, known)
                if (pages.isEmpty() || fetch(book.itemId, pages.first())) rest += book.itemId to pages.drop(1)
            } catch (_: ApiException) {
                // Not for this user any more, or not now: the next one.
            }
        }
        for (n in 0 until PAGES_EACH) {
            for ((item, pages) in rest.toList()) {
                val page = pages.getOrNull(n) ?: continue
                if (!fetch(item, page)) rest.removeAll { it.first == item }
            }
        }
        mark { "ahead.done" }
    }

    /** Waits until nothing was on the line for so many looks at it. False: it is never free, or not soon. */
    private suspend fun free(looks: Int): Boolean =
        withTimeoutOrNull(PATIENCE_MS) {
            var quiet = 0
            while (quiet < looks) {
                delay(lookEveryMs)
                quiet = if (conditions.busy()) 0 else quiet + 1
            }
        } != null

    private suspend fun listFiles(itemId: Long) {
        if (recentFiles.get(itemId) != null || !asked.add("files $itemId")) return
        recentFiles.put(itemId, api.itemFiles(itemId))
    }

    /** What the reader will ask for first, as [ComicViewModel] opens the comic; empty when it cannot be told. */
    private suspend fun pagesOf(
        book: ContinueItem,
        window: ComicWindow,
        known: KnownComics,
    ): List<String> {
        val comic = known.find(book.itemId) ?: learn(book, known) ?: return emptyList()
        val count = comic.pages ?: return emptyList()
        val page = ComicViewModel.startPage(progress.local(book.itemId) ?: return emptyList(), book.since)
        if (page > count) return emptyList()
        val look = settings.load(ComicSettingsStore.key(comic.seriesId, comic.workId)) ?: settings.start(comic.readingDirection)
        val pages = firstImages(ApiPageSource(api, book.itemId), look, count, page, window, PAGES_EACH).map(Any::toString)
        // Read on somewhere else: the pages it was at are of no use any more.
        (prepared.of(book.itemId) - pages.toSet()).takeIf { it.isNotEmpty() }?.let { drop(book.itemId, it) }
        return pages
    }

    /** A book that was never looked at here, read on another device: without this it could not open from what is stored. */
    private suspend fun learn(
        book: ContinueItem,
        known: KnownComics,
    ): KnownComic? {
        if (!asked.add("work ${book.workId}")) return null
        known.keep(api.work(book.workId))
        return known.find(book.itemId)
    }

    /** False: the server has no such page for this user. Anything else that goes wrong ends the whole round. */
    private suspend fun fetch(
        itemId: Long,
        page: String,
    ): Boolean {
        if (itemId in refused) return false
        if (page in asked || cached(page)) return true
        if (!free(1) || !conditions.allowed() || line.spent) throw AheadLine.SpentException()
        prepared.add(itemId, page)
        val result = stoppable { loader.execute(ImageRequest.Builder(context).data(page).build()) }
        asked += page
        mark { "ahead.page item=$itemId ok=${result !is ErrorResult}" }
        val why = (result as? ErrorResult)?.throwable ?: return true
        if (why is HttpException) {
            refused += itemId
            return false
        }
        throw why as? IOException ?: IOException(why)
    }

    private suspend fun <T> stoppable(block: suspend () -> T): T =
        coroutineScope {
            val watcher =
                launch(Dispatchers.Unconfined, start = CoroutineStart.UNDISPATCHED) {
                    try {
                        awaitCancellation()
                    } finally {
                        line.stop()
                    }
                }
            try {
                block()
            } finally {
                watcher.cancel()
            }
        }

    private suspend fun cached(page: String): Boolean =
        withContext(Dispatchers.IO) { loader.diskCache?.openSnapshot(page)?.also { it.close() } != null }

    private suspend fun drop(
        itemId: Long,
        pages: Set<String>,
    ) {
        // Both or neither: left in between, the note would speak of pages that are gone.
        withContext(NonCancellable + Dispatchers.IO) {
            pages.forEach { loader.diskCache?.remove(it) }
            prepared.remove(itemId, pages)
        }
    }

    private companion object {
        /** How far into the Continue row it looks. */
        const val ROW = 3
        const val DAYS = 14L
        const val PAGES_EACH = 3

        /** The Library has settled when nothing was on the line for a second (every look at it in a row). */
        const val SETTLED_LOOKS = 4
        const val PATIENCE_MS = 30_000L
    }
}
