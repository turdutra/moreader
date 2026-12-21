package app.moreader.support

import app.moreader.data.download.DownloadManager
import app.moreader.data.net.NetworkPolicy
import app.moreader.work.DownloadEnvironment
import app.moreader.work.FailureCounter
import app.moreader.work.ForegroundRules

/** What the download jobs need, over an [AccountFixture] and networks set by hand. */
class FakeDownloadEnvironment(
    private val a: () -> AccountFixture,
    val networks: FakeNetworks = FakeNetworks(FakeNetworks.VPN_OVER_WIFI),
) : DownloadEnvironment {
    var armed = 0
    val counts = mutableMapOf<String, Int>()

    override suspend fun downloads(
        serverId: Long,
        userId: Long,
    ): DownloadManager? = a().downloads.takeIf { serverId == 1L && userId == 7L }

    override suspend fun wifiOnly() = a().settings.wifiOnly

    override val network = NetworkPolicy(networks)
    override val foreground = ForegroundRules(appVisible = { false }, batteryExempt = { false }, sdk = 36)
    override val failures =
        object : FailureCounter {
            override fun add(key: String): Int = synchronized(counts) { ((counts[key] ?: 0) + 1).also { counts[key] = it } }

            override fun clear(key: String) {
                synchronized(counts) { counts.remove(key) }
            }
        }

    override fun awaitWifi() {
        armed++
    }
}
