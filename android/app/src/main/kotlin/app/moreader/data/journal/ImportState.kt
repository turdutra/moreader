package app.moreader.data.journal

import app.moreader.data.api.ImportInfoDto
import app.moreader.data.api.ImportPreviewDto
import app.moreader.data.api.ImportResultDto
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError

/** The server takes at most this much. */
const val MAX_IMPORT_BYTES = 10 * 1024 * 1024

/** What of the file to take over, besides dates and status. */
data class ImportOptions(
    val reviews: Boolean = true,
    val shelves: Boolean = true,
    val toRead: Boolean = true,
) {
    fun query(): Map<String, String> = mapOf("reviews" to "$reviews", "shelves" to "$shelves", "to_read" to "$toRead")
}

enum class ImportBusy { Reading, Importing, Undoing }

sealed interface ImportError {
    data object TooBig : ImportError

    /** The phone could not open the file. */
    data object CannotRead : ImportError

    /** The server is too old to import. */
    data object NotSupported : ImportError

    /** No connection: the server does the work. */
    data object Offline : ImportError

    data class Server(
        val error: LoadError,
    ) : ImportError
}

fun Throwable.toImportError(): ImportError =
    when (val error = toLoadError()) {
        LoadError.Offline -> ImportError.Offline
        else -> ImportError.Server(error)
    }

data class ImportUi(
    val options: ImportOptions = ImportOptions(),
    val preview: ImportPreviewDto? = null,
    val result: ImportResultDto? = null,
    val undone: Boolean = false,
    val earlier: List<ImportInfoDto> = emptyList(),
    val busy: ImportBusy? = null,
    val error: ImportError? = null,
)
