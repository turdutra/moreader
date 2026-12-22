package app.moreader.ui.common

import app.moreader.data.net.Reachability
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * Loads a screen again after its request failed while nothing will announce the server's return (only that request
 * failed, see [Reachability.awaitRetry]): after a growing pause. While the server is known to be away this does
 * nothing, and the screen loads when [Reachability.recoveries] grows.
 */
class RetryAfterFailure(
    private val server: Reachability?,
    private val scope: CoroutineScope,
) {
    private var job: Job? = null
    private var attempt = 0

    /** Read before the request. */
    val seen: Int get() = server?.recoveries?.value ?: 0

    fun cancel() {
        job?.cancel()
    }

    fun succeeded() {
        attempt = 0
    }

    fun later(
        seen: Int,
        load: () -> Unit,
    ) {
        val reachability = server ?: return
        job?.cancel()
        job =
            scope.launch {
                if (reachability.awaitRetry(seen, attempt)) attempt = 0 else attempt++
                if (reachability.online.value && reachability.recoveries.value == seen) load()
            }
    }
}
