package app.moreader.data.phone

import app.moreader.data.download.DownloadSettings
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

sealed interface ImportState {
    /** Null until the first bytes: the other app is still being asked what the files are. */
    data class Running(
        val progress: ImportProgress?,
    ) : ImportState

    data class Done(
        val summary: ImportSummary,
        /** Of the books added, those the server turned out to have (by their old, phone, item id). */
        val linked: Map<Long, LinkResult.Linked> = emptyMap(),
    ) : ImportState
}

/**
 * The imports of the app, in the app's scope so that they go on when the screen that started them goes: one at a time,
 * with progress and cancel. Afterwards, when signed in and new books are to be checked, they are looked up on the server.
 */
class PhoneImporter(
    scope: CoroutineScope,
    private val books: PhoneBooks,
    private val settings: suspend () -> DownloadSettings,
    /** Bytes of the downloads: the storage limit is one for both. */
    private val otherBytes: suspend () -> Long,
    /** The signed-in account's linker, or null. */
    private val link: () -> PhoneLinker?,
    /** Who is signed in now, or null: the new books are theirs to be checked. */
    private val owner: () -> PhoneOwner?,
) {
    private val jobs = CoroutineScope(scope.coroutineContext + SupervisorJob(scope.coroutineContext.job))
    private val one = Mutex()

    private val _state = MutableStateFlow<ImportState?>(null)
    val state: StateFlow<ImportState?> = _state.asStateFlow()

    /** [sources] is called off the main thread (it asks other apps about their files). */
    fun start(sources: () -> List<ImportSource>): Job =
        jobs.launch(kotlinx.coroutines.Dispatchers.IO) {
            one.withLock {
                try {
                    _state.value = ImportState.Running(null)
                    val found = sources()
                    if (found.isEmpty()) {
                        _state.value = null
                        return@withLock
                    }
                    val current = settings()
                    // The books belong to who was signed in when they were added, however long the copy takes.
                    val adding = owner()
                    val summary =
                        books.import(found, current.limitBytes, otherBytes(), current.checkPhoneBooks, adding) {
                            _state.value = ImportState.Running(it)
                        }
                    _state.value = ImportState.Done(summary)
                    lookUp(summary)
                } catch (e: CancellationException) {
                    _state.value = null
                    throw e
                } catch (e: Exception) {
                    android.util.Log.w("PhoneImporter", "import failed", e)
                    _state.value = ImportState.Done(ImportSummary(failures = listOf(ImportFailure("", ImportProblem.Unreadable))))
                }
            }
        }

    private suspend fun lookUp(summary: ImportSummary) {
        for (row in summary.added) {
            val id = PhoneIds.itemId(row.id)
            // Read again each time: turned off while the files were copied (or checked), nothing more is sent.
            if (!settings().checkPhoneBooks) {
                books.setCheckServer(id, false)
                continue
            }
            val linker = link() ?: continue
            when (val result = linker.checkNew(id)) {
                is LinkResult.Linked -> {
                    _state.update { state -> (state as? ImportState.Done)?.let { it.copy(linked = it.linked + (id to result)) } ?: state }
                }

                LinkResult.Offline -> {
                    return
                }

                else -> {
                    Unit
                }
            }
        }
    }

    /** Stops the copy that runs and those waiting; books already added stay. */
    fun cancel() {
        jobs.coroutineContext.cancelChildren()
    }

    fun dismiss() {
        _state.update { if (it is ImportState.Done) null else it }
    }
}
