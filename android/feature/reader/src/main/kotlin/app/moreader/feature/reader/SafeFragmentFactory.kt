package app.moreader.feature.reader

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
 */
class SafeFragmentFactory : FragmentFactory() {
    override fun instantiate(
        classLoader: ClassLoader,
        className: String,
    ): Fragment =
        try {
            super.instantiate(classLoader, className)
        } catch (_: Fragment.InstantiationException) {
            Fragment()
        }
}
