package app.moreader.audio

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ControllerPolicyTest {
    private val own = "app.moreader"

    @Test fun `the app itself, the platform and the system media packages may connect`() {
        assertTrue(ControllerPolicy.mayConnect(own, own, trusted = false))
        assertTrue(ControllerPolicy.mayConnect("com.example.whatever", own, trusted = true)) // vouched for by the platform
        for (system in listOf("com.android.systemui", "com.android.bluetooth", "android")) {
            assertTrue(system, ControllerPolicy.mayConnect(system, own, trusted = false))
        }
    }

    @Test fun `any other installed app is turned away`() {
        assertFalse(ControllerPolicy.mayConnect("com.evil.player", own, trusted = false))
        // a look-alike package name is not the app
        assertFalse(ControllerPolicy.mayConnect("app.moreader.evil", own, trusted = false))
        assertFalse(ControllerPolicy.mayConnect("com.android.systemui.evil", own, trusted = false))
    }

    @Test fun `only the app itself and the car may choose what plays`() {
        assertTrue(ControllerPolicy.mayChangeMedia(own, own))
        assertTrue(ControllerPolicy.mayChangeMedia("com.google.android.projection.gearhead", own))
        assertFalse(ControllerPolicy.mayChangeMedia("com.android.systemui", own))
        assertFalse(ControllerPolicy.mayChangeMedia("com.android.bluetooth", own))
        assertFalse(ControllerPolicy.mayChangeMedia("com.evil.player", own))
    }
}
