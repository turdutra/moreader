package app.moreader.ui.journal

import app.moreader.data.journal.Journal
import app.moreader.data.journal.JournalEntry
import app.moreader.data.journal.months
import java.time.YearMonth

/** The timeline view as the list draws it, top to bottom (ADR 0023). */
sealed interface JournalRow {
    val key: String

    data object Stats : JournalRow {
        override val key = "stats"
    }

    data object ReadingNowHeader : JournalRow {
        override val key = "reading-now"
    }

    /** A month, or "Earlier" when [month] is null. */
    data class MonthHeader(
        val month: YearMonth?,
    ) : JournalRow {
        override val key = "month-${month ?: "earlier"}"
    }

    data class Entry(
        val entry: JournalEntry,
        val readingNow: Boolean = false,
    ) : JournalRow {
        override val key get() = entry.key
    }

    data object Nothing : JournalRow {
        override val key = "nothing"
    }
}

fun journalRows(journal: Journal): List<JournalRow> =
    buildList {
        add(JournalRow.Stats)
        if (journal.readingNow.isNotEmpty()) {
            add(JournalRow.ReadingNowHeader)
            journal.readingNow.forEach { add(JournalRow.Entry(it, readingNow = true)) }
        }
        journal.months().forEach { group ->
            add(JournalRow.MonthHeader(group.month))
            group.entries.forEach { add(JournalRow.Entry(it)) }
        }
        if (journal.isEmpty) add(JournalRow.Nothing)
    }

/** Where a link's entry is in the list: what the screen scrolls to; -1 when it is not there. */
fun rowIndexOf(
    rows: List<JournalRow>,
    key: String,
): Int = rows.indexOfFirst { it is JournalRow.Entry && it.key == key }
