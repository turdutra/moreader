package app.moreader.outbox

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.outbox.Outbox
import app.moreader.data.outbox.OutboxHandler
import app.moreader.data.outbox.OutboxOutcome
import app.moreader.data.outbox.OutboxRunner
import app.moreader.data.outbox.OutboxTarget
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicBoolean

@RunWith(RobolectricTestRunner::class)
class OutboxRunnerTest {
    private lateinit var db: MoreaderDatabase
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val seen = CopyOnWriteArrayList<String>()
    private val online = AtomicBoolean(false)
    private val signedIn = AtomicBoolean(true)

    private val handler = OutboxHandler { payload ->
        seen += payload
        if (online.get()) OutboxOutcome.Sent else OutboxOutcome.Retry
    }

    @Before fun setUp() {
        db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
    }

    @After fun tearDown() {
        scope.cancel()
        db.close()
    }

    private fun runner(outbox: Outbox) = OutboxRunner(outbox, scope, {
        if (signedIn.get()) OutboxTarget(1, 7, mapOf("k" to handler)) else null
    })

    private suspend fun until(condition: suspend () -> Boolean) = withTimeout(10_000) { while (!condition()) delay(20) }

    @Test fun `nobody signed in, nothing is sent and the rows stay`() =
        runBlocking {
            val outbox = Outbox(db.outbox())
            outbox.enqueue(1, 7, "k", "a")
            signedIn.set(false)
            assertNull(runner(outbox).drainNow())
            assertEquals(emptyList<String>(), seen)
            assertEquals(1, db.outbox().countAll())
        }

    @Test fun `a row that fails waits for the network, and the network coming back sends it at once`() =
        runBlocking {
            val outbox = Outbox(db.outbox())
            val runner = runner(outbox)
            runner.start()
            outbox.enqueue(1, 7, "k", "a")
            runner.kick()
            until { seen.size == 1 } // offline: tried, kept with a 15 s backoff
            assertEquals(1, db.outbox().countAll())

            online.set(true)
            runner.kick(ignoreBackoff = true) // what the connectivity callback does
            until { db.outbox().countAll() == 0 }
            assertEquals(listOf("a", "a"), seen.toList())
        }

    @Test fun `a later look at the queue is put off by asking again`() =
        runBlocking {
            val outbox = Outbox(db.outbox())
            val runner = runner(outbox)
            online.set(true)
            runner.start()
            delay(100) // the loop looked at an empty queue and sleeps
            outbox.enqueue(1, 7, "k", "a")
            runner.kickIn(300)
            runner.kickIn(60_000)
            delay(600) // longer than the first wait, however slow the machine is
            assertEquals("the first wait was dropped", emptyList<String>(), seen.toList())
            runner.kickIn(1)
            until { seen.toList() == listOf("a") }
        }

    @Test fun `sign-out can drain what is left right now`() =
        runBlocking {
            val outbox = Outbox(db.outbox())
            online.set(true)
            outbox.enqueue(1, 7, "k", "last")
            val result = runner(outbox).drainNow()!!
            assertEquals(1, result.sent)
            assertEquals(0, db.outbox().countAll())
        }
}
