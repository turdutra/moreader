package app.moreader.detail

import app.moreader.data.model.ItemKind
import app.moreader.data.model.ItemProgress
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.WorkItem
import app.moreader.data.sync.ReadDraft
import app.moreader.ui.detail.FormatProgress
import app.moreader.ui.detail.GearEntry
import app.moreader.ui.detail.PrimaryLabel
import app.moreader.ui.detail.ReadProblem
import app.moreader.ui.detail.StarPick
import app.moreader.ui.detail.formatProgress
import app.moreader.ui.detail.formatsOf
import app.moreader.ui.detail.gearSections
import app.moreader.ui.detail.isLongReview
import app.moreader.ui.detail.mainFormats
import app.moreader.ui.detail.primaryFormat
import app.moreader.ui.detail.primaryLabel
import app.moreader.ui.detail.readProblem
import app.moreader.ui.detail.starPick
import app.moreader.ui.detail.tidied
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The rules behind the buttons of the book page (the same as the web client's). */
class BookPageTest {
    private fun item(
        id: Long,
        kind: ItemKind,
        missing: Boolean = false,
    ) = WorkItem(id, 1, kind, 1, missing, 0, null, null)

    private fun at(
        percent: Double,
        updated: Long,
        seconds: Double? = null,
    ) = ItemProgress(percent, seconds, null, updated)

    private val items = listOf(item(3, ItemKind.Audio), item(2, ItemKind.Pdf), item(1, ItemKind.Epub))

    @Test fun `formats come in the order of preference, numbered when there are two of a kind`() {
        val formats = formatsOf(items + item(4, ItemKind.Epub) + item(5, ItemKind.Unknown), emptyMap())
        assertEquals(listOf(1L, 4L, 2L, 3L), formats.map { it.item.id })
        assertEquals(listOf(1, 2, null, null), formats.map { it.number })
    }

    @Test fun `the button opens the format used last, else the first by preference, never a missing one`() {
        assertEquals(1L, primaryFormat(formatsOf(items, emptyMap()))!!.item.id)
        val used = mapOf(1L to at(10.0, 100), 3L to at(20.0, 200, 60.0))
        assertEquals(3L, primaryFormat(formatsOf(items, used))!!.item.id)
        val gone = listOf(item(1, ItemKind.Epub), item(3, ItemKind.Audio, missing = true))
        assertEquals(1L, primaryFormat(formatsOf(gone, used))!!.item.id)
        assertNull(primaryFormat(formatsOf(listOf(item(3, ItemKind.Audio, missing = true)), used)))
    }

    @Test fun `there is one button to read and one to listen, each when the book has that`() {
        fun buttons(
            formats: List<WorkItem>,
            used: Map<Long, ItemProgress> = emptyMap(),
            canRead: Boolean = true,
        ) = mainFormats(formatsOf(formats, used), canRead).map { it.item.id }
        assertEquals(listOf(1L, 3L), buttons(items))
        // The one to read is the format read last; that the audiobook was used after it changes nothing.
        assertEquals(listOf(2L, 3L), buttons(items, mapOf(2L to at(10.0, 100), 3L to at(20.0, 200))))
        assertEquals(listOf(1L), buttons(listOf(item(1, ItemKind.Epub), item(3, ItemKind.Audio, missing = true))))
        assertEquals(listOf(3L), buttons(listOf(item(3, ItemKind.Audio))))
        assertEquals("without a reader only the audiobook", listOf(3L), buttons(items, canRead = false))
        assertEquals(emptyList<Long>(), buttons(emptyList()))
    }

    @Test fun `the label says where you left off, finished books start again`() {
        fun label(
            kind: ItemKind,
            progress: ItemProgress?,
        ) = primaryLabel(formatsOf(listOf(item(1, kind)), progress?.let { mapOf(1L to it) }.orEmpty()).single())
        assertEquals(PrimaryLabel.Read, label(ItemKind.Epub, null))
        assertEquals(PrimaryLabel.Listen, label(ItemKind.Audio, at(0.0, 1)))
        assertEquals(PrimaryLabel.ContinuePercent(43), label(ItemKind.Epub, at(42.6, 1)))
        assertEquals(PrimaryLabel.ContinueAt(3725.0), label(ItemKind.Audio, at(50.0, 1, 3725.0)))
        assertEquals(PrimaryLabel.Read, label(ItemKind.Epub, at(99.4, 1)))
        assertEquals(PrimaryLabel.Listen, label(ItemKind.Audio, at(100.0, 1, 7000.0)))
    }

    @Test fun `each format says how far it is`() {
        val progress = mapOf(1L to at(99.0, 1), 3L to at(50.0, 2, 90.0))
        val formats = formatsOf(items + item(4, ItemKind.Comic, missing = true), progress)
        assertEquals(
            listOf(
                FormatProgress.Finished,
                FormatProgress.NotStarted,
                FormatProgress.Missing,
                FormatProgress.Time(90.0, 50),
            ),
            formats.map(::formatProgress),
        )
    }

    @Test fun `the gear holds everyone's entries, and the admin section only for admins`() {
        val user = gearSections(admin = false, personal = true, hidden = false, hasReview = false)
        assertEquals(
            listOf(GearEntry.Folders, GearEntry.Hide, GearEntry.WriteReview, GearEntry.Notes, GearEntry.FileDetails),
            user.mine,
        )
        assertTrue(user.admin.isEmpty())
        val admin = gearSections(admin = true, personal = true, hidden = true, hasReview = true)
        assertTrue(GearEntry.Unhide in admin.mine && GearEntry.EditReview in admin.mine)
        assertFalse(GearEntry.Hide in admin.mine)
        assertEquals(listOf(GearEntry.OpenInBrowser), admin.admin)
        assertEquals(listOf(GearEntry.FileDetails), gearSections(false, personal = false, hidden = false, hasReview = false).mine)
    }

    @Test fun `identify is in everyone's part of the gear, for who may`() {
        val user = gearSections(admin = false, personal = true, hidden = false, hasReview = false, identify = true)
        assertEquals(GearEntry.Identify, user.mine.last())
        assertTrue(user.admin.isEmpty())
        val admin = gearSections(admin = true, personal = true, hidden = false, hasReview = false, identify = true)
        assertTrue(GearEntry.Identify in admin.mine)
        assertEquals(listOf(GearEntry.OpenInBrowser), admin.admin)
    }

    @Test fun `tapping the current rating asks to clear it, any other sets it`() {
        assertEquals(StarPick.Set, starPick(null, 7))
        assertEquals(StarPick.Set, starPick(7, 8))
        assertEquals(StarPick.ConfirmClear, starPick(7, 7))
    }

    @Test fun `long reviews are folded`() {
        assertFalse(isLongReview("Good."))
        assertTrue(isLongReview("x".repeat(221)))
        assertTrue(isLongReview("a\nb\nc\nd"))
    }

    @Test fun `a typed read is checked, and dates a status does not have are dropped`() {
        fun problem(draft: ReadDraft) = readProblem(draft)
        assertNull(problem(ReadDraft(ReadStatus.Want, "nonsense", "nonsense")))
        assertEquals(ReadProblem.BadStart, problem(ReadDraft(ReadStatus.Reading, "2026-13-01")))
        assertEquals(ReadProblem.FinishMissing, problem(ReadDraft(ReadStatus.Finished)))
        assertNull(problem(ReadDraft(ReadStatus.Abandoned)))
        assertEquals(ReadProblem.BadFinish, problem(ReadDraft(ReadStatus.Finished, null, "yesterday")))
        assertEquals(ReadProblem.FinishBeforeStart, problem(ReadDraft(ReadStatus.Finished, "2026-02-02", "2026-02-01")))
        assertEquals(ReadDraft(ReadStatus.Want), ReadDraft(ReadStatus.Want, "2026-01-01", "2026-01-02").tidied())
        assertEquals(ReadDraft(ReadStatus.Reading, "2026-01-01"), ReadDraft(ReadStatus.Reading, " 2026-01-01 ", "2026-01-02").tidied())
    }
}
