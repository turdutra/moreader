package app.moreader.offline

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ApplicationProvider
import app.moreader.R
import app.moreader.ui.common.missingHere
import app.moreader.ui.library.OfflineBanner
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class OfflinePhoneBooksTest {
    @get:Rule val rule = createComposeRule()

    @Test fun `a book from the phone is never marked as missing`() {
        assertFalse(missingHere(emptySet(), -4))
        assertTrue(missingHere(emptySet(), 4))
        assertFalse(missingHere(setOf(4), 4))
        assertFalse(missingHere(null, 4))
    }

    @Test fun `the offline line offers to show only the books on this phone`() {
        var pressed = 0
        rule.setContent { MoreaderTheme { OfflineBanner(onShowOnPhone = { pressed++ }) } }
        val label = ApplicationProvider.getApplicationContext<android.content.Context>().getString(R.string.library_offline_show_on_phone)
        rule.onNodeWithText(label).performClick()
        assertEquals(1, pressed)
    }
}
