package app.moreader.repo

import android.system.ErrnoException
import android.system.OsConstants
import app.moreader.data.repo.LoadError
import app.moreader.data.repo.toLoadError
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.IOException

@RunWith(RobolectricTestRunner::class)
class LoadErrorTest {
    @Test fun `a full phone is not a server that cannot be reached`() {
        val full = IOException("write failed", ErrnoException("write", OsConstants.ENOSPC))
        assertEquals(LoadError.NoSpace, full.toLoadError())
        assertEquals("also behind what the caller says", LoadError.NoSpace, IOException("The book cannot be stored", full).toLoadError())
        assertEquals(LoadError.Offline, IOException("reset", ErrnoException("read", OsConstants.ECONNRESET)).toLoadError())
    }
}
