package app.moreader.feature.reader

import android.app.Application
import android.content.ComponentName
import android.os.Bundle
import android.view.LayoutInflater
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.fragment.app.Fragment
import androidx.fragment.app.FragmentActivity
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf

class NeedsArguments(
    @Suppress("unused") val value: Int,
) : Fragment()

/** Like Readium's: no empty constructor, and a pager in its view that holds the chapters. */
class NavigatorWithView(
    @Suppress("unused") val value: Int,
) : Fragment() {
    override fun onCreateView(
        inflater: LayoutInflater,
        container: ViewGroup?,
        savedInstanceState: Bundle?,
    ) = FrameLayout(inflater.context).apply { addView(FrameLayout(context).apply { id = PAGER }) }

    companion object {
        const val PAGER = 4711
    }
}

class SafeActivity : FragmentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        supportFragmentManager.fragmentFactory = SafeFragmentFactory()
        super.onCreate(savedInstanceState)
    }
}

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
        assertEquals(Placeholder::class.java, restored.javaClass)
    }

    @Test fun `a chapter is not made again without its navigator`() {
        val chapter = "org.readium.r2.navigator.pager.R2EpubPageFragment"
        assertTrue(Fragment::class.java.isAssignableFrom(loader.loadClass(chapter)))
        assertEquals(Placeholder::class.java, SafeFragmentFactory().instantiate(loader, chapter).javaClass)
    }

    @Test fun `a navigator with chapters inside it survives the activity being made anew`() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        shadowOf(app.packageManager).addActivityIfNotPresent(ComponentName(app, SafeActivity::class.java))
        ActivityScenario.launch(SafeActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                val navigator = NavigatorWithView(1)
                activity.supportFragmentManager
                    .beginTransaction()
                    .add(android.R.id.content, navigator, "navigator")
                    .commitNow()
                navigator.childFragmentManager
                    .beginTransaction()
                    .add(NavigatorWithView.PAGER, NeedsArguments(2))
                    .commitNow()
            }

            scenario.recreate() // threw: "Fragment ... does not have a view"

            scenario.onActivity { activity ->
                val restored = activity.supportFragmentManager.findFragmentByTag("navigator")
                assertEquals(Placeholder::class.java, restored?.javaClass)
            }
        }
    }
}
