package app.moreader.audio

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.MoreaderDatabase
import app.moreader.data.db.PlayMarkEntity
import app.moreader.data.db.PlayerBookEntity
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class PlayerDaoTest {
    private val db = MoreaderDatabase.inMemory(ApplicationProvider.getApplicationContext<Context>())
    private val dao = db.player()

    @After fun close() = db.close()

    private fun mark(
        atS: Double,
        time: Long,
        server: Long = 1,
    ) = runBlocking { dao.addMark(PlayMarkEntity(0, server, 9, "pause", atS, 0.0, time), keep = 100, sameWithinS = 5.0) }

    @Test fun `a hundred places are kept per book, newest first, and one close by replaces the last`() =
        runBlocking {
            for (i in 1..130) mark(i * 10.0, i.toLong())
            val kept = dao.marks(1, 9)
            assertEquals(100, kept.size)
            assertEquals(1300.0, kept.first().positionS, 0.0)
            assertEquals(310.0, kept.last().positionS, 0.0)
            mark(1302.0, 200)
            assertEquals(100, dao.marks(1, 9).size)
            assertEquals(1302.0, dao.marks(1, 9).first().positionS, 0.0)
        }

    @Test fun `sign-out forgets the account's history and leaves the phone's books`() =
        runBlocking {
            mark(10.0, 1)
            mark(10.0, 1, server = 0)
            dao.putBook(PlayerBookEntity(1, 9, 2f, false, false))
            dao.wipeServer(1)
            assertEquals(0, dao.marks(1, 9).size)
            assertNull(dao.book(1, 9))
            assertEquals(1, dao.marks(0, 9).size)
        }
}
