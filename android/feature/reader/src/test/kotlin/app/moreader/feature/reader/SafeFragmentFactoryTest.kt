package app.moreader.feature.reader

import androidx.fragment.app.Fragment
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

class NeedsArguments(
    @Suppress("unused") val value: Int,
) : Fragment()

@RunWith(RobolectricTestRunner::class)
class SafeFragmentFactoryTest {
    private val loader = SafeFragmentFactoryTest::class.java.classLoader!!

    @Test fun `a fragment with an empty constructor is created as usual`() {
        val f = SafeFragmentFactory().instantiate(loader, Fragment::class.java.name)
        assertEquals(Fragment::class.java, f.javaClass)
    }

    @Test fun `a navigator that cannot be re-created by name becomes an empty fragment`() {
        // after a rotation or process death, the fragment manager asks for Readium's navigator by class name
        val restored = SafeFragmentFactory().instantiate(loader, NeedsArguments::class.java.name)
        assertNotNull(restored)
        assertEquals(Fragment::class.java, restored.javaClass)
    }
}
