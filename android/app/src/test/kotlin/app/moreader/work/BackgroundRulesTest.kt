package app.moreader.work

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** When a job may ask for a foreground service. */
class BackgroundRulesTest {
    private fun rules(
        sdk: Int,
        visible: Boolean = false,
        exempt: Boolean = false,
    ) = ForegroundRules(appVisible = { visible }, batteryExempt = { exempt }, sdk = sdk)

    @Test fun `always before Android 12, later only on screen or exempt from battery optimisation`() {
        assertTrue(rules(sdk = 30).mayStart())
        assertFalse(rules(sdk = 31).mayStart())
        assertFalse(rules(sdk = 35).mayStart())
        assertTrue(rules(sdk = 35, visible = true).mayStart())
        assertTrue(rules(sdk = 35, exempt = true).mayStart())
    }
}
