package app.moreader.update

import java.io.IOException

/** Why a check, a download or an installation did not happen. The words are in the UI. */
enum class UpdateError {
    Offline,
    RateLimited,
    Server,
    NoRelease,
    NoApkForDevice,
    NoDigest,
    DigestMismatch,
    Storage,
    NotAPackage,
    WrongPackage,
    WrongSignature,
    NotNewer,
    Install,
}

class UpdateException(
    val error: UpdateError,
    cause: Throwable? = null,
) : IOException(error.name, cause)
