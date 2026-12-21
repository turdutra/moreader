package app.moreader.support

import android.app.Application
import android.os.Looper
import app.moreader.MoreaderApplication
import org.robolectric.Shadows.shadowOf

/*
 * Every Robolectric test of the app must run one of these as its Application (TestApplicationsTest checks it).
 *
 * Compose keeps one consumer of state changes per process, on a dispatcher that posts to the main looper
 * (GlobalSnapshotManager on AndroidUiDispatcher). The first UI test starts it. A later test that writes Compose state
 * without running the looper (a view model with `mutableStateOf` in a plain test) leaves a message queued, Robolectric
 * drops it between tests, and the dispatcher waits for it for ever: every UI test after that sees no state change
 * ("is not displayed", "condition not met"). Which tests fail depends only on the order of the classes.
 *
 * Robolectric calls onTerminate after each test and before it clears the looper: what is queued runs here.
 */
private fun runQueuedMainWork() = shadowOf(Looper.getMainLooper()).idle()

/** The app itself: what `robolectric.properties` starts when a test says nothing. */
class TestMoreaderApplication : MoreaderApplication() {
    override fun onTerminate() {
        runQueuedMainWork()
        super.onTerminate()
    }
}

/** For tests without the AppContainer, whose background work would outlive them. */
class PlainTestApplication : Application() {
    override fun onTerminate() {
        runQueuedMainWork()
        super.onTerminate()
    }
}
