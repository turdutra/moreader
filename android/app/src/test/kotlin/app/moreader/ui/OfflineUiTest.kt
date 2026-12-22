package app.moreader.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import app.moreader.R
import app.moreader.data.db.DownloadEntity
import app.moreader.data.download.DownloadPlan
import app.moreader.data.download.DownloadSettings
import app.moreader.data.download.DownloadState
import app.moreader.data.download.EnqueueResult
import app.moreader.data.download.PlannedItem
import app.moreader.data.model.ItemKind
import app.moreader.data.model.ReadStatus
import app.moreader.data.model.WorkItem
import app.moreader.data.sync.Folder
import app.moreader.data.sync.FolderException
import app.moreader.data.sync.MyReview
import app.moreader.support.detail
import app.moreader.support.string
import app.moreader.support.summary
import app.moreader.ui.detail.DetailTags
import app.moreader.ui.detail.PersonalTags
import app.moreader.ui.detail.WorkDetailScreen
import app.moreader.ui.detail.WorkDetailState
import app.moreader.ui.detail.WorkPersonal
import app.moreader.ui.detail.WorkPersonalActions
import app.moreader.ui.downloads.DownloadPrompt
import app.moreader.ui.downloads.DownloadPromptDialog
import app.moreader.ui.downloads.DownloadSettingsActions
import app.moreader.ui.downloads.DownloadTags
import app.moreader.ui.downloads.DownloadsActions
import app.moreader.ui.downloads.DownloadsScreen
import app.moreader.ui.downloads.DownloadsState
import app.moreader.ui.downloads.DownloadsTags
import app.moreader.ui.downloads.DownloadsTopActions
import app.moreader.ui.downloads.StorageScreen
import app.moreader.ui.folders.FolderScreen
import app.moreader.ui.folders.FolderState
import app.moreader.ui.folders.FolderTags
import app.moreader.ui.folders.FoldersActions
import app.moreader.ui.folders.FoldersScreen
import app.moreader.ui.folders.FoldersState
import app.moreader.ui.folders.movableTargets
import app.moreader.ui.folders.treeOf
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

private val noSettings = DownloadSettingsActions({}, {}, {}, {}, {})

private fun folder(
    id: Long,
    name: String,
    parent: Long? = null,
    ordered: Boolean = false,
    smart: Boolean = false,
    count: Int = 0,
) = Folder(id, parent, name, null, ordered, smart, count, pending = id < 0)

private fun download(
    item: Long,
    state: String,
    bytes: Long = 0,
    total: Long = 0,
    title: String = "Book $item",
    error: String? = null,
) = DownloadEntity(1, 7, item, item, "epub", title, null, null, state, bytes, total, 0, error, item, 0)

/** The screens of phase 7: Downloads, Folders and the personal section of a work (all state in, callbacks out). */
@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class OfflineUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    // ---- Downloads ----

    private class Recorder {
        val calls = mutableListOf<String>()
        val actions =
            DownloadsActions(
                onDelete = { calls += "delete=$it" },
                onRetry = { calls += "retry=$it" },
                onOpen = { calls += "open=${it.itemId}" },
                onSort = { calls += "sort=${it.key}" },
            )
    }

    @Test fun `the downloads screen shows sizes and progress, and deletes one or all after a confirmation`() {
        val rec = Recorder()
        val items =
            listOf(
                download(1, DownloadState.COMPLETE, bytes = 12_400_000),
                download(2, DownloadState.RUNNING, bytes = 5_000_000, total = 10_000_000),
                download(3, DownloadState.FAILED, error = "no room"),
            )
        val state = DownloadsState(items, DownloadSettings(), 17_400_000)
        rule.setContent {
            MoreaderTheme {
                Column {
                    Row {
                        DownloadsTopActions(state, {}, {}, onRemoveAll = { rec.calls += "deleteAll" })
                    }
                    StorageScreen(state, { null }, rec.actions, noSettings, onOpenBooks = {}, modifier = Modifier.weight(1f))
                    DownloadsScreen(state, { null }, rec.actions, Modifier.weight(1f))
                }
            }
        }
        rule.onNodeWithText(string(R.string.downloads_storage_unlimited, "17.4 MB", "0 B")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.download_done, "12.4 MB")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.download_progress, "5.0 MB", "10.0 MB")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.download_failed, "no room")).assertIsDisplayed()

        rule.onNodeWithTag(DownloadsTags.delete(1)).performClick()
        assertEquals(listOf("delete=1"), rec.calls)

        rule.onNodeWithTag(DownloadsTags.MORE).performClick()
        rule.onNodeWithTag(DownloadsTags.DELETE_ALL).performClick()
        assertEquals("nothing is deleted before the user confirms", listOf("delete=1"), rec.calls)
        rule.onNodeWithTag(DownloadsTags.DELETE_ALL_CONFIRM).performClick()
        assertEquals(listOf("delete=1", "deleteAll"), rec.calls)
    }

    @Test fun `an empty list says how to download`() {
        rule.setContent { MoreaderTheme { DownloadsScreen(DownloadsState(), { null }, Recorder().actions) } }
        rule.onNodeWithText(string(R.string.downloads_empty)).assertIsDisplayed()
    }

    // ---- the download dialogs ----

    @Test fun `a series download asks with the number of items and the total size before anything is queued`() {
        val plan =
            DownloadPlan(
                List(3) { PlannedItem(it + 1L, it + 1L, ItemKind.Comic, "Vol $it", null, null, 100_000_000) },
                alreadyThere = 1,
            )
        var confirmed = 0
        rule.setContent { MoreaderTheme { DownloadPromptDialog(DownloadPrompt.Confirm(plan), { confirmed++ }, {}) } }
        rule
            .onNodeWithText(
                string(R.string.download_confirm_body, "300 MB") + "\n" + string(R.string.download_confirm_skipped, 1),
            ).assertIsDisplayed()
        rule.onNodeWithTag(DownloadTags.CONFIRM).performClick()
        assertEquals(1, confirmed)
    }

    @Test fun `the dialog words the storage limit and the missing space`() {
        rule.setContent {
            MoreaderTheme {
                DownloadPromptDialog(
                    DownloadPrompt.Done(EnqueueResult.OverLimit(5_000_000, 1_000_000_000, 998_000_000), 0),
                    {},
                    {},
                )
            }
        }
        rule.onNodeWithText(string(R.string.download_over_limit, "5.0 MB", "1.0 GB", "998 MB")).assertIsDisplayed()
    }

    // ---- Folders ----

    @Test fun `the tree puts children under their parents and a folder cannot move into itself`() {
        val folders =
            listOf(
                folder(1, "Fantasy"),
                folder(2, "Epic", parent = 1),
                folder(3, "Sci-fi"),
                folder(4, "Space opera", parent = 3),
                folder(9, "Smart", smart = true),
            )
        val rows = treeOf(folders)
        assertEquals(listOf("Fantasy", "Epic", "Sci-fi", "Space opera", "Smart"), rows.map { it.folder.name })
        assertEquals(listOf(0, 1, 0, 1, 0), rows.map { it.depth })
        assertEquals(listOf("Sci-fi", "Space opera"), movableTargets(rows, 1).map { it.folder.name })
        assertEquals(
            "a folder whose parent is gone is shown at the top",
            0,
            treeOf(listOf(folder(5, "Orphan", parent = 77))).single().depth,
        )
    }

    @Test fun `deleting a folder asks first, and a refusal is shown`() {
        val deleted = mutableListOf<Long>()
        rule.setContent {
            MoreaderTheme {
                FoldersScreen(
                    FoldersState(
                        treeOf(listOf(folder(1, "Fantasy"))),
                        message = FolderException("A folder cannot move into itself.", R.string.folder_refused_into_itself),
                    ),
                    FoldersActions({}, { _, _, _ -> }, { _, _ -> }, { _, _ -> }, { deleted += it }, {}),
                )
            }
        }
        rule.onNodeWithText(string(R.string.folder_refused_into_itself)).assertIsDisplayed()
        rule.onNodeWithTag(FolderTags.menu(1)).performClick()
        rule.onNodeWithText(string(R.string.folder_delete)).performClick()
        assertTrue("not before the user confirms", deleted.isEmpty())
        rule.onNodeWithText(string(R.string.folder_delete_title, "Fantasy")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.folder_delete)).performClick()
        assertEquals(listOf(1L), deleted)
    }

    @Test fun `a reading list has arrows to move works, a plain folder does not`() {
        val moved = mutableListOf<Pair<Long, Int>>()
        val works = listOf(summary(1, "First"), summary(2, "Second"))
        rule.setContent {
            MoreaderTheme {
                FolderScreen(FolderState(folder(1, "Order", ordered = true), works), {}, {}, {}, { id, d -> moved += id to d }, null)
            }
        }
        rule.onNodeWithTag(FolderTags.down(1)).performClick()
        rule.onNodeWithTag(FolderTags.up(2)).performClick()
        assertEquals(listOf(1L to 1, 2L to -1), moved)
    }

    @Test fun `a plain folder lists its works with remove and a download-all button`() {
        val removed = mutableListOf<Long>()
        var downloadAll = 0
        rule.setContent {
            MoreaderTheme {
                FolderScreen(
                    FolderState(folder(1, "Plain"), listOf(summary(1, "First")), unknownWorks = 2),
                    {},
                    {},
                    { removed += it },
                    { _, _ -> },
                    { downloadAll++ },
                )
            }
        }
        rule.onNodeWithTag(FolderTags.up(1)).assertDoesNotExist()
        rule.onNodeWithTag(FolderTags.DOWNLOAD_ALL).performClick()
        assertEquals(1, downloadAll)
        rule.onNodeWithTag(FolderTags.remove(1)).performClick()
        assertEquals(listOf(1L), removed)
        rule.onNodeWithText("2 works are not loaded on this device yet.").assertIsDisplayed()
    }

    // ---- the personal part of the work page ----

    private class Calls {
        val log = mutableListOf<String>()
        val actions =
            WorkPersonalActions(
                onHide = { log += "hide" },
                onUnhide = { log += "unhide" },
                onStatus = { log += "status=${it.wire}" },
                onRating = { log += "rating=$it" },
                onSaveReview = { r, b -> log += "review=$r/$b" },
                onDownload = { log += "download=${it.id}" },
                onRemoveDownload = { log += "remove=$it" },
                onRetryDownload = { log += "retry=$it" },
                onToggleFolder = { f, add -> log += "folder=$f/$add" },
                onConfirmDownload = { log += "confirm" },
                onDismissDownload = { log += "dismiss" },
            )
    }

    private val epub = WorkItem(10, 1, ItemKind.Epub, 1, false, 0, null, 300)

    private fun showDetail(
        personal: WorkPersonal,
        calls: Calls,
    ) = rule.setContent {
        MoreaderTheme {
            WorkDetailScreen(
                WorkDetailState(detail(summary(5, "Dune"), items = listOf(epub)), false, personal = personal),
                {},
                onBack = {},
                personalActions = calls.actions,
            )
        }
    }

    @Test fun `status, hide and download of a work go to the screen callbacks`() {
        val calls = Calls()
        showDetail(WorkPersonal(status = ReadStatus.Reading, review = MyReview(null, "Good")), calls)

        rule.onNodeWithTag(PersonalTags.STATUS).performScrollTo().performClick()
        rule.onNodeWithTag(PersonalTags.status(ReadStatus.Finished)).performClick()
        rule.onNodeWithTag(DetailTags.GEAR).performClick()
        rule.onNodeWithTag(PersonalTags.HIDE).performClick()
        rule.onNodeWithTag(DetailTags.DOWNLOAD).performScrollTo().performClick()
        assertEquals(listOf("status=finished", "hide", "download=10"), calls.log)
    }

    @Test fun `a hidden work says so and offers to unhide it, and an existing review offers to be edited`() {
        val calls = Calls()
        showDetail(WorkPersonal(hidden = true, review = MyReview(8, "Good")), calls)
        rule.onNodeWithTag(PersonalTags.HIDDEN_BADGE).performScrollTo().assertIsDisplayed()
        rule.onNodeWithTag(DetailTags.GEAR).performClick()
        rule.onNodeWithText(string(R.string.gear_edit_review)).assertIsDisplayed()
        rule.onNodeWithTag(PersonalTags.UNHIDE).performClick()
        assertEquals(listOf("unhide"), calls.log)
    }

    @Test fun `a work is put in and taken out of folders from the dialog`() {
        val calls = Calls()
        showDetail(WorkPersonal(folders = listOf(folder(1, "Fantasy"), folder(2, "Later")), inFolders = setOf(1)), calls)
        rule.onNodeWithTag(DetailTags.GEAR).performClick()
        rule.onNodeWithTag(PersonalTags.FOLDERS).performClick()
        rule.onNodeWithTag(PersonalTags.folder(2)).performClick()
        rule.onNodeWithTag(PersonalTags.folder(1)).performClick()
        assertEquals(listOf("folder=2/true", "folder=1/false"), calls.log)
    }

    @Test fun `a running download shows its progress on the work page`() {
        val calls = Calls()
        showDetail(WorkPersonal(downloads = mapOf(10L to download(10, DownloadState.RUNNING, 2_000_000, 8_000_000))), calls)
        rule.onNodeWithText(string(R.string.download_progress, "2.0 MB", "8.0 MB")).performScrollTo().assertIsDisplayed()
    }

    @Test fun `a finished download can be removed from the work page`() {
        val calls = Calls()
        showDetail(WorkPersonal(downloads = mapOf(10L to download(10, DownloadState.COMPLETE, 3_000_000, 3_000_000))), calls)
        rule.onNodeWithText(string(R.string.download_done, "3.0 MB")).performScrollTo().assertIsDisplayed()
        rule.onNodeWithTag(DownloadTags.REMOVE).performClick()
        assertEquals(listOf("remove=10"), calls.log)
    }
}
