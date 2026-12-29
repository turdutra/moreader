package app.moreader.support

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking

/**
 * Ends what [models] still do. Before the test takes its main dispatcher away: they would go on on the next one's.
 *
 * That dispatcher is `Dispatchers.Unconfined`, not `UnconfinedTestDispatcher()`: the test clock of the latter is moved by
 * nobody outside `runTest`, so that no pause and no time limit in a view model ever ends, and a wait goes unnoticed.
 */
fun stop(models: Collection<ViewModel>) =
    runBlocking {
        models.forEach {
            it.viewModelScope.coroutineContext.job
                .cancelAndJoin()
        }
    }
