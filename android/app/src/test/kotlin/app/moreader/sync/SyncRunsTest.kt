package app.moreader.sync

import app.moreader.data.sync.SyncResult
import app.moreader.data.sync.SyncRuns
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class SyncRunsTest {
    private var rounds = 0
    private var answer: (Int) -> SyncResult? = { SyncResult.Done(it, resynced = false, outboxWaiting = 0) }

    private fun TestScope.runs() =
        SyncRuns(backgroundScope, clock = { currentTime }) {
            val round = ++rounds
            delay(1_000)
            answer(round)
        }

    @Test fun `all who ask during a round share the next one`() =
        runTest {
            val runs = runs()
            val first = async { runs.now() }
            runCurrent()
            val others = (1..5).map { async { runs.now() } }
            assertEquals(1, (first.await() as SyncResult.Done).rows)
            assertEquals(List(5) { 2 }, others.awaitAll().map { (it as SyncResult.Done).rows })
            assertEquals(2, rounds)
        }

    @Test fun `a hint is content with a round that just ended, a request is not`() =
        runTest {
            val runs = runs()
            runs.now()
            assertEquals(1, (runs.unlessJustDone() as SyncResult.Done).rows)
            assertEquals(1, rounds)

            // Asked for together with somebody who needs it.
            val hint = async { runs.unlessJustDone() }
            val asked = async { runs.now() }
            assertEquals(listOf(2, 2), listOf(hint, asked).awaitAll().map { (it as SyncResult.Done).rows })

            advanceTimeBy(10_000)
            runs.unlessJustDone()
            assertEquals(3, rounds)
        }

    @Test fun `a round that found no server is not one that just ended`() =
        runTest {
            val runs = runs()
            answer = { SyncResult.Offline }
            runs.now()
            runs.unlessJustDone()
            assertEquals(2, rounds)
        }

    @Test fun `a screen that is gone does not stop the round for the others`() =
        runTest {
            val runs = runs()
            val screen = launch { runs.now() }
            runCurrent()
            val other = async { runs.unlessJustDone() }
            screen.cancel()
            advanceUntilIdle()
            assertEquals(1, (other.await() as SyncResult.Done).rows)
        }
}
