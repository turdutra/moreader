package app.moreader.update

import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Request
import java.io.IOException

/** Where releases are looked for: the one place that names the repository. */
const val UPDATE_REPOSITORY = "turdutra/moreader"

val LATEST_RELEASE_URL = "https://api.github.com/repos/$UPDATE_REPOSITORY/releases/latest".toHttpUrl()

private const val MAX_ANSWER_BYTES = 1L * 1024 * 1024

sealed interface CheckResult {
    data object UpToDate : CheckResult

    data class Available(
        val update: AvailableUpdate,
    ) : CheckResult

    /** [counts]: the check uses up the day's one; false when trying again soon may do better. */
    data class Failed(
        val error: UpdateError,
        val counts: Boolean = true,
    ) : CheckResult
}

/** Asks GitHub for the latest release and compares it with the running version. No account, nothing personal. */
class ReleaseChecker(
    private val http: UpdateHttp,
    private val currentVersion: String,
    /** The device's ABIs, best first (`Build.SUPPORTED_ABIS`). */
    private val abis: List<String>,
    private val url: HttpUrl = LATEST_RELEASE_URL,
) {
    suspend fun check(): CheckResult {
        val request =
            Request
                .Builder()
                .url(url)
                .header("Accept", "application/vnd.github+json")
                .header("X-GitHub-Api-Version", "2022-11-28")
                .build()
        return try {
            http.get(request) { response, _ ->
                when {
                    response.code == 404 -> {
                        CheckResult.Failed(UpdateError.NoRelease)
                    }

                    response.code == 429 || (response.code == 403 && response.header("x-ratelimit-remaining") == "0") -> {
                        CheckResult.Failed(UpdateError.RateLimited)
                    }

                    !response.isSuccessful -> {
                        CheckResult.Failed(UpdateError.Server)
                    }

                    else -> {
                        val source = response.body.source()
                        if (source.request(MAX_ANSWER_BYTES + 1)) {
                            CheckResult.Failed(UpdateError.Server)
                        } else {
                            compare(GitHubRelease.parse(source.readUtf8()))
                        }
                    }
                }
            }
        } catch (_: IllegalArgumentException) {
            // Also a SerializationException: an answer that is not what GitHub sends.
            CheckResult.Failed(UpdateError.Server)
        } catch (e: UpdateException) {
            CheckResult.Failed(e.error)
        } catch (_: IOException) {
            currentCoroutineContext().ensureActive()
            CheckResult.Failed(UpdateError.Offline, counts = false)
        }
    }

    private fun compare(release: GitHubRelease): CheckResult {
        if (release.draft || release.prerelease) return CheckResult.UpToDate
        val latest = SemanticVersion.parse(release.tagName) ?: return CheckResult.UpToDate
        if (!latest.isNewerThan(currentVersion)) return CheckResult.UpToDate
        val asset =
            release.apkFor(latest, abis)
                // Releases are built for this device, so its file is not there yet: ask again at the next start.
                ?: return CheckResult.Failed(UpdateError.NoApkForDevice, counts = releasedAbi(abis) == null)
        return CheckResult.Available(AvailableUpdate(latest, plainNotes(release.body.orEmpty()), asset, release.profileFor(latest, abis)))
    }
}
