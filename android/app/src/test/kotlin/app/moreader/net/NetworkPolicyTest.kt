package app.moreader.net

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.PowerManager
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.net.AndroidNetworks
import app.moreader.data.net.NetworkFacts
import app.moreader.data.net.NetworkPolicy
import app.moreader.data.net.savesDataOrPower
import app.moreader.support.FakeNetworks
import app.moreader.support.FakeNetworks.Companion.BARE_VPN
import app.moreader.support.FakeNetworks.Companion.CELLULAR
import app.moreader.support.FakeNetworks.Companion.ETHERNET
import app.moreader.support.FakeNetworks.Companion.METERED_WIFI
import app.moreader.support.FakeNetworks.Companion.VPN_OVER_CELLULAR
import app.moreader.support.FakeNetworks.Companion.VPN_OVER_WIFI
import app.moreader.support.FakeNetworks.Companion.WIFI
import app.moreader.support.PlainTestApplication
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowNetworkCapabilities

/** "Wi-Fi only" on real-world networks, the VPN ones (Tailscale) first of all. */
@RunWith(RobolectricTestRunner::class)
@Config(application = PlainTestApplication::class) // no AppContainer: its background work would outlive the test
class NetworkPolicyTest {
    private fun allows(
        active: NetworkFacts?,
        vararg all: NetworkFacts,
    ) = NetworkPolicy(FakeNetworks(active, all.toList())).allows(wifiOnly = true)

    @Test fun `without a VPN Wi-Fi, Ethernet and unmetered networks are allowed, mobile data is not`() {
        assertTrue("Wi-Fi", allows(WIFI))
        assertTrue("Wi-Fi that reports itself metered is still Wi-Fi", allows(METERED_WIFI))
        assertTrue("Ethernet", allows(ETHERNET))
        assertFalse("mobile data", allows(CELLULAR))
        assertTrue("unmetered mobile data", allows(CELLULAR.copy(notMetered = true)))
        assertFalse("no network", allows(null))
    }

    @Test fun `a VPN is judged by what is under it`() {
        assertTrue("Tailscale over Wi-Fi, reported metered", allows(VPN_OVER_WIFI))
        assertFalse("Tailscale over mobile data", allows(VPN_OVER_CELLULAR))
        assertFalse("mobile data under the VPN, whatever else exists", allows(VPN_OVER_CELLULAR, WIFI))
        assertTrue("over unmetered mobile data", allows(VPN_OVER_CELLULAR.copy(notMetered = true)))
    }

    @Test fun `a VPN that names no transport falls back to the device's validated networks`() {
        assertTrue("Wi-Fi underneath", allows(BARE_VPN, BARE_VPN, WIFI))
        assertTrue("Ethernet underneath", allows(BARE_VPN, ETHERNET))
        assertFalse("only mobile data", allows(BARE_VPN, BARE_VPN, CELLULAR))
        assertFalse("a Wi-Fi that reaches nothing does not count", allows(BARE_VPN, WIFI.copy(validated = false), CELLULAR))
        assertFalse("nor one without internet", allows(BARE_VPN, WIFI.copy(internet = false), CELLULAR))
        assertFalse("nothing to go by and metered", allows(BARE_VPN))
        assertTrue("nothing to go by and unmetered", allows(BARE_VPN.copy(notMetered = true)))
    }

    @Test fun `what nobody asked for goes only over a network that costs nothing`() {
        fun free(
            active: NetworkFacts?,
            vararg all: NetworkFacts,
        ) = NetworkPolicy(FakeNetworks(active, all.toList())).unmetered()
        assertTrue("Wi-Fi", free(WIFI, WIFI))
        assertFalse("another phone's hotspot", free(METERED_WIFI, METERED_WIFI))
        assertFalse("mobile data", free(CELLULAR, CELLULAR))
        assertFalse("no network", free(null))
        assertTrue("Tailscale that says what is under it", free(VPN_OVER_WIFI.copy(notMetered = true)))
        assertTrue("and one that does not", free(VPN_OVER_WIFI, VPN_OVER_WIFI, WIFI))
        assertTrue("mobile data is up beside it, and not used", free(VPN_OVER_WIFI, WIFI, CELLULAR))
        assertFalse("over a hotspot", free(VPN_OVER_WIFI, METERED_WIFI))
        assertFalse("over mobile data", free(VPN_OVER_CELLULAR, CELLULAR, WIFI))
        assertTrue("a VPN that says nothing", free(BARE_VPN, WIFI))
        assertFalse("nor which of two it is", free(BARE_VPN, WIFI, CELLULAR))
        assertFalse("nothing to go by", free(BARE_VPN))
    }

    @Test fun `data saver and battery saver are heard of`() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val network = shadowOf(context.getSystemService(ConnectivityManager::class.java))
        network.setRestrictBackgroundStatus(ConnectivityManager.RESTRICT_BACKGROUND_STATUS_DISABLED)
        assertFalse(context.savesDataOrPower())
        network.setRestrictBackgroundStatus(ConnectivityManager.RESTRICT_BACKGROUND_STATUS_WHITELISTED)
        assertTrue("also when this app may", context.savesDataOrPower())
        network.setRestrictBackgroundStatus(ConnectivityManager.RESTRICT_BACKGROUND_STATUS_DISABLED)
        shadowOf(context.getSystemService(PowerManager::class.java)).setIsPowerSaveMode(true)
        assertTrue(context.savesDataOrPower())
    }

    @Test fun `with Wi-Fi only off any network will do`() {
        assertTrue(NetworkPolicy(FakeNetworks(CELLULAR)).allows(wifiOnly = false))
    }

    @Test fun `the system's capabilities are read into facts`() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val caps = ShadowNetworkCapabilities.newInstance()
        shadowOf(caps).addTransportType(NetworkCapabilities.TRANSPORT_VPN)
        shadowOf(caps).addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
        shadowOf(caps).addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
        shadowOf(manager).setNetworkCapabilities(manager.activeNetwork, caps)

        val facts = AndroidNetworks(context).active()!!

        assertEquals(setOf(NetworkCapabilities.TRANSPORT_VPN, NetworkCapabilities.TRANSPORT_WIFI), facts.transports)
        assertTrue(facts.internet)
        assertFalse(facts.notMetered)
        assertFalse(facts.validated)
        assertTrue(NetworkPolicy(AndroidNetworks(context)).allows(wifiOnly = true))
    }
}
