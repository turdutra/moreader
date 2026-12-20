package app.moreader.feature.reader

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ProgressSaverTest {
    private fun TestScope.saver(
        sent: MutableList<Int>,
        result: () -> Boolean = { true },
        sendTime: Long = 0,
    ) = ProgressSaver<Int>(this, delayMs = 5_000, maxWaitMs = 30_000, now = { currentTime }) {
        if (sendTime > 0) delay(sendTime)
        sent += it
        result()
    }

    @Test fun `sends the last position five seconds after the reader stopped`() =
        runTest {
            val sent = mutableListOf<Int>()
            val saver = saver(sent)
            saver.report(1)
            advanceTimeBy(3_000)
            saver.report(2)
            advanceTimeBy(4_999)
            runCurrent()
            assertEquals(emptyList<Int>(), sent)
            advanceTimeBy(2)
            runCurrent()
            assertEquals(listOf(2), sent)
        }

    @Test fun `a long read is still saved at the latest after the maximum wait`() =
        runTest {
            val sent = mutableListOf<Int>()
            val saver = saver(sent)
            // a page turn every 3 seconds: never quiet for 5 seconds
            repeat(12) {
                saver.report(it)
                advanceTimeBy(3_000)
                runCurrent()
            }
            assertEquals(true, sent.isNotEmpty())
            assertEquals(true, currentTime >= 30_000)
        }

    @Test fun `flush sends now, and the same position is not sent twice`() =
        runTest {
            val sent = mutableListOf<Int>()
            val saver = saver(sent)
            saver.report(7)
            saver.flush()
            runCurrent()
            assertEquals(listOf(7), sent)
            saver.report(7)
            saver.flush()
            advanceUntilIdle()
            assertEquals(listOf(7), sent)
            saver.report(8)
            saver.flush()
            runCurrent()
            assertEquals(listOf(7, 8), sent)
        }

    @Test fun `a failed save keeps the position for the next try`() =
        runTest {
            val sent = mutableListOf<Int>()
            var ok = false
            val saver = saver(sent, result = { ok })
            saver.report(1)
            saver.flush()
            runCurrent()
            assertEquals(listOf(1), sent)
            ok = true
            saver.flush() // nothing newer, but the failed one is still waiting
            runCurrent()
            assertEquals(listOf(1, 1), sent)
            saver.flush()
            runCurrent()
            assertEquals(listOf(1, 1), sent)
        }

    @Test fun `a newer position waits for the save that is running`() =
        runTest {
            val sent = mutableListOf<Int>()
            val saver = saver(sent, sendTime = 1_000)
            saver.report(1)
            saver.flush()
            runCurrent()
            saver.report(2)
            saver.flush() // while 1 is still being sent
            runCurrent()
            assertEquals(emptyList<Int>(), sent)
            advanceUntilIdle()
            assertEquals(listOf(1, 2), sent)
        }

    @Test fun `cancel forgets the waiting position`() =
        runTest {
            val sent = mutableListOf<Int>()
            val saver = saver(sent)
            saver.report(3)
            saver.cancel()
            saver.flush()
            advanceUntilIdle()
            assertEquals(emptyList<Int>(), sent)
        }
}
