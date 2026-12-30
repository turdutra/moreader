package app.moreader.feature.reader

import android.os.Bundle
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.fragment.app.Fragment
import androidx.fragment.app.FragmentFactory

/**
 * Install this on the activity's fragment manager before `super.onCreate`:
 * `supportFragmentManager.fragmentFactory = SafeFragmentFactory()`.
 *
 * Readium's navigator fragments cannot be created from a class name (no empty constructor): the
 * reader builds them with Readium's own factory. But Android saves the fragment manager's state,
 * and after a rotation or when the process was killed it would try to recreate the navigator by
 * name and crash. This factory answers such a request with an empty fragment instead; the reader
 * screen then adds a fresh navigator at the saved position.
 *
 * The navigator's chapters are fragments inside it and are restored as well: they look for their place in its view, so the
 * empty fragment has one. Without it the app crashed on every rotation with an EPUB open. A chapter can be created by name,
 * but expects the navigator around it: nothing of Readium's is made here.
 */
class SafeFragmentFactory : FragmentFactory() {
    override fun instantiate(
        classLoader: ClassLoader,
        className: String,
    ): Fragment =
        if (className.startsWith(READIUM)) {
            Placeholder()
        } else {
            try {
                super.instantiate(classLoader, className)
            } catch (_: Fragment.InstantiationException) {
                Placeholder()
            }
        }

    private companion object {
        const val READIUM = "org.readium."
    }
}

/** Stands where a navigator was, until the reader screen removes it. */
internal class Placeholder : Fragment() {
    override fun onCreateView(
        inflater: LayoutInflater,
        container: ViewGroup?,
        savedInstanceState: Bundle?,
    ): View = FrameLayout(inflater.context)
}
