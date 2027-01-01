package app.moreader.audio

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ControllerPolicyTest {
    private val own = "app.moreader"

    @Test fun `the app itself, the platform and the system media packages may connect`() {
        assertTrue(ControllerPolicy.mayConnect(own, own, trusted = false, verified = true))
        assertTrue(ControllerPolicy.mayConnect("com.example.whatever", own, trusted = true, verified = true)) // vouched for by the platform
        for (system in listOf("com.android.systemui", "com.android.bluetooth", "android")) {
            assertTrue(system, ControllerPolicy.mayConnect(system, own, trusted = false, verified = true))
        }
    }

    @Test fun `any other installed app is turned away`() {
        assertFalse(ControllerPolicy.mayConnect("com.evil.player", own, trusted = false, verified = true))
        // a look-alike package name is not the app
        assertFalse(ControllerPolicy.mayConnect("app.moreader.evil", own, trusted = false, verified = true))
        assertFalse(ControllerPolicy.mayConnect("com.android.systemui.evil", own, trusted = false, verified = true))
    }

    @Test fun `a name that Android does not vouch for counts for nothing`() {
        for (claimed in listOf(own, ControllerPolicy.ANDROID_AUTO, "com.android.systemui", "android")) {
            assertFalse(claimed, ControllerPolicy.mayConnect(claimed, own, trusted = false, verified = false))
            assertFalse(claimed, ControllerPolicy.mayChangeMedia(claimed, own, verified = false))
        }
        // The platform vouches for the app itself: it may use the buttons, and still not choose under a name.
        assertTrue(ControllerPolicy.mayConnect("com.example.whatever", own, trusted = true, verified = false))
    }

    @Test fun `only the app itself and the car may choose what plays`() {
        assertTrue(ControllerPolicy.mayChangeMedia(own, own, verified = true))
        assertTrue(ControllerPolicy.mayChangeMedia("com.google.android.projection.gearhead", own, verified = true))
        assertFalse(ControllerPolicy.mayChangeMedia("com.android.systemui", own, verified = true))
        assertFalse(ControllerPolicy.mayChangeMedia("com.android.bluetooth", own, verified = true))
        assertFalse(ControllerPolicy.mayChangeMedia("com.evil.player", own, verified = true))
    }
}
