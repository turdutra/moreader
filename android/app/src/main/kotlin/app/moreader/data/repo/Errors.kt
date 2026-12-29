package app.moreader.data.repo

import app.moreader.data.api.ApiException
import app.moreader.data.api.BadResponseException
import app.moreader.data.download.isNoSpace
import app.moreader.data.net.CleartextNotAllowedException
import java.io.IOException

/** What went wrong, in terms the UI can word. */
sealed interface LoadError {
    /** No connection to the server (or no answer in time). */
    data object Offline : LoadError

    /** The phone is full: what the server sent could not be stored. */
    data object NoSpace : LoadError

    /** Plain http:// to a host the user has not confirmed. */
    data class CleartextBlocked(
        val hostKey: String,
    ) : LoadError

    data object SessionExpired : LoadError

    /** Every file of the book is gone from the disk. */
    data object NoFiles : LoadError

    data class Server(
        val status: Int,
        val code: String?,
        val message: String,
        val retryAfterSeconds: Long?,
    ) : LoadError

    data object Unexpected : LoadError
}

fun Throwable.toLoadError(): LoadError =
    when (this) {
        is CleartextNotAllowedException -> {
            LoadError.CleartextBlocked(hostKey)
        }

        is ApiException -> {
            if (isUnauthorized && code != "invalid_credentials") {
                LoadError.SessionExpired
            } else {
                LoadError.Server(status, code, message.orEmpty(), retryAfterSeconds)
            }
        }

        is IOException -> {
            if (isNoSpace()) LoadError.NoSpace else LoadError.Offline
        }

        is app.moreader.audio.NoAudioFilesException -> {
            LoadError.NoFiles
        }

        is BadResponseException -> {
            LoadError.Unexpected
        }

        else -> {
            LoadError.Unexpected
        }
    }
