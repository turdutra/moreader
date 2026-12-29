package app.moreader.data.download

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update

/**
 * The items a reader or the player has open now. A download is not removed under one (ADR 0015, amendment 2), and
 * opening one is what "last opened" means on the Downloads screen. One for the whole app: readers hold their item while
 * their screen is in the back stack, the player its loaded book.
 */
class OpenBooks {
    private val holds = mutableMapOf<Long, Int>()
    private var playing: Long? = null

    private val _open = MutableStateFlow<Set<Long>>(emptySet())
    val open: StateFlow<Set<Long>> = _open

    fun isOpen(itemId: Long): Boolean = itemId in _open.value

    /** A reader opened [itemId]; call the returned function when it closes (once). */
    fun hold(itemId: Long): () -> Unit {
        synchronized(holds) {
            holds[itemId] = (holds[itemId] ?: 0) + 1
            publish()
        }
        var released = false
        return {
            synchronized(holds) {
                if (!released) {
                    released = true
                    val left = (holds[itemId] ?: 1) - 1
                    if (left > 0) holds[itemId] = left else holds.remove(itemId)
                    publish()
                }
            }
        }
    }

    /** The book loaded in the player, or null. */
    fun player(itemId: Long?) {
        synchronized(holds) {
            playing = itemId
            publish()
        }
    }

    private fun publish() {
        _open.update { holds.keys + listOfNotNull(playing) }
    }
}

/**
 * Keeps [downloads] in step with what is open, for as long as it is collected: an item that opens is marked as opened,
 * one that closes and was waiting to be removed goes.
 */
suspend fun OpenBooks.follow(
    /** Hears of an exception; what opens or closes next is still dealt with. */
    onProblem: (Throwable) -> Unit = { throw it },
    downloads: suspend () -> DownloadManager?,
) {
    var before = emptySet<Long>()
    open.collect { now ->
        val was = before
        before = now
        try {
            val account = downloads()
            if (account != null) {
                for (id in now - was) account.markOpened(id)
                if ((was - now).isNotEmpty()) account.removePending()
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            onProblem(e)
        }
    }
}
