package app.moreader.support

import android.content.Context
import androidx.annotation.StringRes
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.test.core.app.ApplicationProvider

fun string(
    @StringRes id: Int,
    vararg args: Any,
): String = ApplicationProvider.getApplicationContext<Context>().getString(id, *args)

/** Waits (the network runs on real threads) until some node shows [text]. */
fun ComposeContentTestRule.waitForText(
    text: String,
    substring: Boolean = false,
    timeoutMillis: Long = 10_000,
) {
    await(timeoutMillis) { onAllNodesWithText(text, substring = substring).fetchSemanticsNodes().isNotEmpty() }
}

/**
 * Like waitUntil, but sleeps between checks: the answers come from real threads (OkHttp, Room), so
 * spinning the main looper without pause can starve them.
 */
fun ComposeContentTestRule.await(
    timeoutMillis: Long = 10_000,
    condition: () -> Boolean,
) {
    val end = System.currentTimeMillis() + timeoutMillis
    while (!condition()) {
        if (System.currentTimeMillis() > end) throw AssertionError("condition not met after $timeoutMillis ms")
        waitForIdle()
        Thread.sleep(25)
    }
}

/** A plural with its number as the only argument. */
fun plural(
    @androidx.annotation.PluralsRes id: Int,
    count: Int,
): String = ApplicationProvider.getApplicationContext<Context>().resources.getQuantityString(id, count, count)
