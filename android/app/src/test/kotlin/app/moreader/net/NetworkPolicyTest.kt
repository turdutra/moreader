package app.moreader.net

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.net.AndroidNetworks
import app.moreader.data.net.NetworkFacts
import app.moreader.data.net.NetworkPolicy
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
