package app.moreader.feature.comic

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PageReporterTest {
    private val sent = mutableListOf<Pair<Int, Int>>()

    private fun reporterIn(scope: kotlinx.coroutines.CoroutineScope) =
        PageReporter(scope, delayMs = 1_000) { page, pages -> sent.add(page to pages) }

    @Test
    fun sendsTheLastPositionOnceAfterTheDelay() =
        runTest {
            val reporter = reporterIn(backgroundScope)
            reporter.report(2, 100)
            advanceTimeBy(400)
            reporter.report(3, 100)
            advanceTimeBy(400)
            reporter.report(4, 100)
            advanceTimeBy(999)
            runCurrent()
            assertEquals(emptyList<Pair<Int, Int>>(), sent)
            advanceTimeBy(2)
            runCurrent()
            assertEquals(listOf(4 to 100), sent)
        }

    @Test
    fun aSecondBurstIsSentSeparately() =
        runTest {
            val reporter = reporterIn(backgroundScope)
            reporter.report(2, 100)
            advanceTimeBy(1_001)
            runCurrent()
            reporter.report(7, 100)
            advanceTimeBy(1_001)
            runCurrent()
            assertEquals(listOf(2 to 100, 7 to 100), sent)
        }

    @Test
    fun flushSendsAtOnceAndOnlyOnce() =
        runTest {
            val reporter = reporterIn(backgroundScope)
            reporter.report(9, 100)
            reporter.flush()
            assertEquals(listOf(9 to 100), sent)
            reporter.flush()
            advanceTimeBy(5_000)
            runCurrent()
            assertEquals(listOf(9 to 100), sent)
        }

    @Test
    fun flushWithNothingPendingSendsNothing() =
        runTest {
            val reporter = reporterIn(backgroundScope)
            reporter.flush()
            assertEquals(emptyList<Pair<Int, Int>>(), sent)
        }

    @Test
    fun goingBackToTheLastSentPageSendsNothing() =
        runTest {
            val reporter = reporterIn(backgroundScope)
            reporter.report(5, 100)
            reporter.flush()
            reporter.report(6, 100)
            reporter.report(5, 100)
            advanceTimeBy(5_000)
            runCurrent()
            reporter.flush()
            assertEquals(listOf(5 to 100), sent)
        }

    @Test
    fun cancelDropsThePendingPosition() =
        runTest {
            val reporter = reporterIn(backgroundScope)
            reporter.report(5, 100)
            reporter.cancel()
            advanceTimeBy(5_000)
            runCurrent()
            reporter.flush()
            assertEquals(emptyList<Pair<Int, Int>>(), sent)
        }
}
