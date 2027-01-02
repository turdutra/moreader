package app.moreader.journal

import app.moreader.data.journal.busiestMonth
import app.moreader.data.journal.calendarLevel
import app.moreader.data.journal.calendarMonths
import app.moreader.data.journal.hasYearCard
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate

/** The same cases as `web/src/lib/journal/calendar.test.ts`. */
class CalendarTest {
    @Test
    fun `the days of a year by month and weekday`() {
        val year = calendarMonths(2024)
        assertEquals(12, year.size)
        // 1 January 2024 was a Monday.
        assertEquals(1, year[0].blank)
        assertEquals(LocalDate.of(2024, 2, 29), year[1].days.last())
    }

    @Test
    fun `one quiet scale, and the year from December on`() {
        assertEquals(listOf(0, 1, 2, 3, 4), listOf(0L, 60, 900, 3600, 7200).map(::calendarLevel))
        val november = LocalDate.of(2026, 11, 30)
        assertTrue(hasYearCard(2025, november))
        assertFalse(hasYearCard(2026, november))
        assertTrue(hasYearCard(2026, LocalDate.of(2026, 12, 1)))
        assertFalse(hasYearCard(2027, november))
        assertEquals(2, busiestMonth(listOf(0, 2, 1, 2)))
        assertNull(busiestMonth(listOf(0, 0)))
    }
}
