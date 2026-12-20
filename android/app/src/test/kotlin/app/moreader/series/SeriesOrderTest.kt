package app.moreader.series

import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.SeriesVolume
import app.moreader.data.repo.SeriesOrder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SeriesOrderTest {
    private fun vol(
        id: Long,
        volume: Double? = null,
        chapter: Double? = null,
        percent: Double? = null,
        status: ReadStatus? = null,
        item: Long? = id * 10,
        missing: Boolean = false,
    ) = SeriesVolume(id, item, "Title $id", null, volume, chapter, listOf(ItemKind.Comic), missing, status, percent, null)

    private val series =
        listOf(
            vol(1, volume = 1.0, percent = 100.0, status = ReadStatus.Finished),
            vol(2, volume = 2.0, percent = 100.0),
            vol(3, volume = 3.0, percent = 40.0, status = ReadStatus.Reading),
            vol(4, volume = 4.0),
            vol(5), // a special: last, as the server orders it
        )

    @Test fun `continue is the first volume, in series order, that is not finished`() {
        assertEquals(3L, SeriesOrder.firstUnfinished(series)!!.workId)
    }

    @Test fun `a volume read to the end counts as finished even without a status`() {
        assertTrue(vol(2, percent = 100.0).finished)
        assertTrue(vol(1, status = ReadStatus.Finished).finished)
        assertFalse(vol(3, percent = 40.0, status = ReadStatus.Reading).finished)
        assertFalse(vol(4).finished)
    }

    @Test fun `volumes that are missing or have no item are skipped`() {
        val list =
            listOf(
                vol(1, percent = 100.0),
                vol(2, missing = true),
                vol(3, item = null),
                vol(4),
            )
        assertEquals(4L, SeriesOrder.firstUnfinished(list)!!.workId)
        assertEquals(4L, SeriesOrder.first(list.drop(1))!!.workId)
    }

    @Test fun `with everything finished there is nothing to continue, but the series can start again`() {
        val done = listOf(vol(1, percent = 100.0), vol(2, status = ReadStatus.Finished))
        assertNull(SeriesOrder.firstUnfinished(done))
        assertEquals(1L, SeriesOrder.first(done)!!.workId)
    }

    @Test fun `the next volume is the next one in order that can be opened`() {
        assertEquals(2L, SeriesOrder.nextAfter(series, 1)!!.workId)
        assertEquals(5L, SeriesOrder.nextAfter(series, 4)!!.workId)
        assertNull("nothing after the last", SeriesOrder.nextAfter(series, 5))
        assertNull("not in the series", SeriesOrder.nextAfter(series, 99))
        val gap = listOf(vol(1), vol(2, missing = true), vol(3, item = null), vol(4))
        assertEquals(4L, SeriesOrder.nextAfter(gap, 1)!!.workId)
    }

    @Test fun `a series counts as started once something was opened`() {
        assertFalse(SeriesOrder.started(listOf(vol(1), vol(2))))
        assertTrue(SeriesOrder.started(listOf(vol(1), vol(2, percent = 3.0))))
        assertTrue(SeriesOrder.started(series))
    }
}
