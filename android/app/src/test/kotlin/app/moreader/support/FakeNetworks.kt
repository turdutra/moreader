package app.moreader.support

import android.net.NetworkCapabilities.TRANSPORT_CELLULAR
import android.net.NetworkCapabilities.TRANSPORT_ETHERNET
import android.net.NetworkCapabilities.TRANSPORT_VPN
import android.net.NetworkCapabilities.TRANSPORT_WIFI
import app.moreader.data.net.NetworkFacts
import app.moreader.data.net.Networks
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow

/** Networks a test sets by hand. */
class FakeNetworks(
    @Volatile var current: NetworkFacts? = WIFI,
    @Volatile var every: List<NetworkFacts> = emptyList(),
) : Networks {
    val events = MutableSharedFlow<Unit>(extraBufferCapacity = 8)

    override fun active() = current

    override fun all() = every

    override fun changes(): Flow<Unit> = events

    /** Becomes [facts] and tells the listeners. */
    fun switchTo(facts: NetworkFacts?) {
        current = facts
        events.tryEmit(Unit)
    }

    companion object {
        val WIFI = NetworkFacts(setOf(TRANSPORT_WIFI), notMetered = true)
        val METERED_WIFI = NetworkFacts(setOf(TRANSPORT_WIFI), notMetered = false)
        val ETHERNET = NetworkFacts(setOf(TRANSPORT_ETHERNET), notMetered = true)
        val CELLULAR = NetworkFacts(setOf(TRANSPORT_CELLULAR), notMetered = false)

        /** Tailscale as Android reports it: the transports of what is under it, and metered. */
        val VPN_OVER_WIFI = NetworkFacts(setOf(TRANSPORT_VPN, TRANSPORT_WIFI), notMetered = false)
        val VPN_OVER_CELLULAR = NetworkFacts(setOf(TRANSPORT_VPN, TRANSPORT_CELLULAR), notMetered = false)
        val BARE_VPN = NetworkFacts(setOf(TRANSPORT_VPN), notMetered = false)
    }
}
