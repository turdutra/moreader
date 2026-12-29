package app.moreader.data.download

import java.io.IOException

/**
 * Why a download failed, as kept in `downloads.error`: one of these codes (worded by the screens in the app's
 * language), a server error code, or a message of the system as it came.
 */
object DownloadError {
    const val FILES_MISMATCH = "files_mismatch"
    const val SIGNED_OUT = "signed_out"
    const val NETWORK = "network"
    const val RESUME_REFUSED = "resume_refused"
    const val STOPPED_EARLY = "stopped_early"
    const val SIZE_MISMATCH = "size_mismatch"
    const val NO_SPACE = "no_space"
    const val UNREADABLE_ANSWER = "unreadable_answer"
}

/** A failure of the transfer itself that has a code of [DownloadError]; [message] is for the log. */
class DownloadException(
    val code: String,
    message: String,
) : IOException(message)
