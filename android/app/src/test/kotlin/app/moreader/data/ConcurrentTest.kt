package app.moreader.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class ConcurrentTest {
    /** One element when asked how many there are, and none when asked for it: another thread took it out between the two. */
    private val leaving =
        object : AbstractSet<String>() {
            override val size = 1

            override fun iterator(): Iterator<String> = emptyList<String>().iterator()
        }

    @Test fun `the last one may leave while it is looked at`() {
        assertThrows("what this is for", NoSuchElementException::class.java) { leaving.toList() }
        assertEquals(emptyList<String>(), leaving.asItIsNow())
    }
}
