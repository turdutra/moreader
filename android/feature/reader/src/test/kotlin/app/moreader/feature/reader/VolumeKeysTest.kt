package app.moreader.feature.reader

import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class VolumeKeysTest {
    @Test fun `volume keys turn pages only when switched on and nothing plays`() {
        assertEquals(PageTurn.Forward, volumeTurn(KeyEvent.KEYCODE_VOLUME_DOWN, enabled = true, playing = false))
        assertEquals(PageTurn.Back, volumeTurn(KeyEvent.KEYCODE_VOLUME_UP, enabled = true, playing = false))
        assertNull(volumeTurn(KeyEvent.KEYCODE_VOLUME_DOWN, enabled = false, playing = false))
        assertNull(volumeTurn(KeyEvent.KEYCODE_VOLUME_DOWN, enabled = true, playing = true))
        assertNull(volumeTurn(KeyEvent.KEYCODE_BACK, enabled = true, playing = false))
    }
}
