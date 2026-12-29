package app.moreader.data.net

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.conflate

/** What the policy needs to know about one network. [transports] are `NetworkCapabilities.TRANSPORT_*` values. */
data class NetworkFacts(
    val transports: Set<Int>,
    val notMetered: Boolean,
    val internet: Boolean = true,
    val validated: Boolean = true,
)

/** The device's networks (`ConnectivityManager` in the app, a fake in tests). */
interface Networks {
    /** The network the app's traffic goes over (the VPN when one is up), or null when there is none. */
    fun active(): NetworkFacts?

    /** Every network of the device. */
    fun all(): List<NetworkFacts>

    /** Something about the networks changed (also sent once per network right after collecting starts). */
    fun changes(): Flow<Unit>
}

/**
 * Whether a download may use the network right now (ADR 0015, amendment). "Wi-Fi only" cannot be WorkManager's
 * `UNMETERED` constraint: the server is reached over Tailscale (ADR 0005), a VPN, which Android counts as metered unless
 * the VPN app says otherwise, and some Wi-Fi networks do not report `NOT_METERED` either. So the job asks only for a
 * connected network and this class decides at run time:
 *
 * - no VPN: Wi-Fi, Ethernet or `NOT_METERED`;
 * - VPN: its capabilities carry the transports of the networks under it, so the same question is asked of those (a
 *   VPN over mobile data is allowed only when `NOT_METERED`);
 * - VPN that names no transport under it: a validated Wi-Fi or Ethernet network of the device counts, otherwise all
 *   validated networks must be `NOT_METERED`. (`getUnderlyingNetworks` is not part of the public SDK.)
 */
class NetworkPolicy(
    private val networks: Networks,
) {
    /** True when the "Wi-Fi only" choice ([wifiOnly]) allows a download now. */
    fun allows(wifiOnly: Boolean): Boolean {
        if (!wifiOnly) return true // any connected network: the job's constraint sees to that
        val active = networks.active() ?: return false
        if (NetworkCapabilities.TRANSPORT_VPN !in active.transports) return active.isLocal() || active.notMetered
        if (active.isLocal()) return true
        if ((active.transports - NetworkCapabilities.TRANSPORT_VPN).isNotEmpty()) return active.notMetered
        val under =
            networks.all().filter { NetworkCapabilities.TRANSPORT_VPN !in it.transports && it.internet && it.validated }
        return when {
            under.isEmpty() -> active.notMetered
            else -> under.any { it.isLocal() } || under.all { it.notMetered }
        }
    }

    /**
     * Whether what goes over the network costs nothing, for what nobody asked for: stricter than [allows], a Wi-Fi network that
     * says it is metered (another phone's hotspot) is. A VPN that does not say is asked about the networks under it.
     */
    fun unmetered(): Boolean {
        val active = networks.active() ?: return false
        if (active.notMetered) return true
        if (NetworkCapabilities.TRANSPORT_VPN !in active.transports) return false
        val named = active.transports - NetworkCapabilities.TRANSPORT_VPN
        val under =
            networks.all().filter {
                NetworkCapabilities.TRANSPORT_VPN !in it.transports && it.internet && it.validated &&
                    (named.isEmpty() || it.transports.any(named::contains))
            }
        return under.isNotEmpty() && under.all { it.notMetered }
    }

    fun changes(): Flow<Unit> = networks.changes()

    private fun NetworkFacts.isLocal() =
        NetworkCapabilities.TRANSPORT_WIFI in transports || NetworkCapabilities.TRANSPORT_ETHERNET in transports
}

class AndroidNetworks(
    context: Context,
) : Networks {
    private val manager = context.applicationContext.getSystemService(ConnectivityManager::class.java)

    override fun active(): NetworkFacts? = manager?.activeNetwork?.let(::factsOf)

    @Suppress("DEPRECATION") // allNetworks: the only synchronous list, used only for a VPN that names no transport
    override fun all(): List<NetworkFacts> = manager?.allNetworks?.mapNotNull(::factsOf).orEmpty()

    private fun factsOf(network: Network): NetworkFacts? {
        val caps = manager?.getNetworkCapabilities(network) ?: return null
        return NetworkFacts(
            transports = TRANSPORTS.filter(caps::hasTransport).toSet(),
            notMetered = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED),
            internet = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET),
            validated = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED),
        )
    }

    override fun changes(): Flow<Unit> =
        callbackFlow {
            fun callback() =
                object : ConnectivityManager.NetworkCallback() {
                    override fun onAvailable(network: Network) {
                        trySend(Unit)
                    }

                    override fun onLost(network: Network) {
                        trySend(Unit)
                    }

                    override fun onCapabilitiesChanged(
                        network: Network,
                        networkCapabilities: NetworkCapabilities,
                    ) {
                        trySend(Unit)
                    }
                }
            // The default network (the VPN, when up), and the physical ones under it (a default request excludes VPNs).
            val default = callback()
            val physical = callback()
            val registered = mutableListOf<ConnectivityManager.NetworkCallback>()
            try {
                manager?.registerDefaultNetworkCallback(default)?.also { registered += default }
                val request = NetworkRequest.Builder().addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET).build()
                manager?.registerNetworkCallback(request, physical)?.also { registered += physical }
            } catch (_: RuntimeException) {
                // No connectivity service, or too many callbacks: the periodic re-check still runs.
            }
            awaitClose {
                registered.forEach { runCatching { manager?.unregisterNetworkCallback(it) } }
            }
        }.conflate()

    private companion object {
        val TRANSPORTS =
            listOf(
                NetworkCapabilities.TRANSPORT_CELLULAR,
                NetworkCapabilities.TRANSPORT_WIFI,
                NetworkCapabilities.TRANSPORT_BLUETOOTH,
                NetworkCapabilities.TRANSPORT_ETHERNET,
                NetworkCapabilities.TRANSPORT_VPN,
            )
    }
}
