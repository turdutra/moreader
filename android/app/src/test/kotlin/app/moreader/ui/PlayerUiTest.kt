package app.moreader.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasScrollToNodeAction
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import app.moreader.R
import app.moreader.audio.Chapter
import app.moreader.audio.PlayMark
import app.moreader.audio.PlayerStatus
import app.moreader.audio.PlayerUiState
import app.moreader.audio.SleepSpec
import app.moreader.audio.SleepTimer
import app.moreader.data.repo.LoadError
import app.moreader.support.FakePlayback
import app.moreader.support.string
import app.moreader.ui.player.AudioBookmark
import app.moreader.ui.player.AudioBookmarks
import app.moreader.ui.player.BookmarkTags
import app.moreader.ui.player.MiniPlayer
import app.moreader.ui.player.PlayerActions
import app.moreader.ui.player.PlayerScreen
import app.moreader.ui.player.PlayerTags
import app.moreader.ui.theme.MoreaderTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@Config(qualifiers = "w411dp-h891dp")
@RunWith(RobolectricTestRunner::class)
class PlayerUiTest {
    @Suppress("DEPRECATION")
    @get:Rule
    val rule = createComposeRule()

    private val playing =
        PlayerUiState(
            itemId = 9,
            workId = 3,
            title = "Dune",
            authors = "Frank Herbert",
            status = PlayerStatus.Ready,
            playing = true,
            positionS = 3_725.0, // 1:02:05
            totalS = 7_200.0,
            speed = 1.25f,
            chapters = listOf(Chapter("Book One", 0.0), Chapter("Book Two", 3_600.0), Chapter("Book Three", 6_000.0)),
            chapterIndex = 1,
        )

    private fun actions(port: FakePlayback) =
        PlayerActions(
            onClose = { port.calls += "minimise" },
            onToggle = port::toggle,
            onSeek = port::seekTo,
            onSkipBack = port::skipBack,
            onSkipForward = port::skipForward,
            onPreviousChapter = port::previousChapter,
            onNextChapter = port::nextChapter,
            onGoToChapter = port::goToChapter,
            onSpeed = port::setSpeed,
            onSleep = { if (it == null) port.cancelSleep() else port.startSleep(it) },
            onSkipSeconds = port::setSkipSeconds,
            onAcceptServerPosition = port::acceptServerPosition,
            onDismissServerPosition = port::dismissServerPosition,
            onRetry = { port.calls += "retry" },
        )

    @Test fun `the mini player shows the book, the chapter and where you are, and pauses`() {
        val port = FakePlayback(playing)
        var opened = 0
        rule.setContent {
            MoreaderTheme { MiniPlayer(playing, onToggle = port::toggle, onOpen = { opened++ }, onClose = port::close, onRetry = {}) }
        }
        rule.onNodeWithTag(PlayerTags.MINI).assertIsDisplayed()
        rule.onNodeWithText("Dune").assertIsDisplayed()
        rule.onNodeWithText("Book Two · 1:02:05 of 2:00:00").assertIsDisplayed()
        rule.onNodeWithContentDescription(string(R.string.player_pause)).performClick()
        rule.onNodeWithTag(PlayerTags.MINI_CLOSE).performClick()
        rule.onNodeWithText("Dune").performClick()
        assertEquals(listOf("toggle", "close"), port.calls)
        assertEquals(1, opened)
    }

    @Test fun `a paused mini player offers play`() {
        rule.setContent {
            MoreaderTheme { MiniPlayer(playing.copy(playing = false), {}, {}, {}, {}) }
        }
        rule.onNodeWithContentDescription(string(R.string.player_play)).assertIsDisplayed()
    }

    @Test fun `while loading the mini player says so, and after a failure it offers a retry`() {
        var retries = 0
        var state by mutableStateOf(PlayerUiState(itemId = 9, title = "", status = PlayerStatus.Loading))
        rule.setContent { MoreaderTheme { MiniPlayer(state, {}, {}, {}, onRetry = { retries++ }) } }
        rule.onNodeWithText(string(R.string.player_loading)).assertIsDisplayed()
        state = PlayerUiState(itemId = 9, title = "Dune", status = PlayerStatus.Error, error = LoadError.Offline)
        rule.onNodeWithText(string(R.string.error_offline)).assertIsDisplayed()
        rule.onNodeWithContentDescription(string(R.string.retry)).performClick()
        assertEquals(1, retries)
    }

    @Test fun `the full player shows title, chapter, times and the transport buttons`() {
        val port = FakePlayback(playing)
        rule.setContent { MoreaderTheme { PlayerScreen(playing, actions(port)) } }
        rule.onNodeWithText("Dune").assertIsDisplayed()
        rule.onNodeWithText("Frank Herbert").assertIsDisplayed()
        rule.onNodeWithText("1:02:05").assertIsDisplayed()
        rule.onNodeWithText("-57:55").assertIsDisplayed()
        rule.onNodeWithText(string(R.string.player_speed_value, "1.25")).assertIsDisplayed()

        rule.onNodeWithContentDescription(string(R.string.player_skip_back, 15)).performClick()
        rule.onNodeWithContentDescription(string(R.string.player_skip_forward, 30)).performClick()
        rule.onNodeWithContentDescription(string(R.string.player_next_chapter)).performClick()
        rule.onNodeWithContentDescription(string(R.string.player_previous_chapter)).performClick()
        rule.onNodeWithTag(PlayerTags.TOGGLE).performClick()
        assertEquals(listOf("skipBack", "skipForward", "nextChapter", "previousChapter", "toggle"), port.calls)
    }

    @Test fun `tapping a chapter jumps to it`() {
        val port = FakePlayback(playing)
        rule.setContent { MoreaderTheme { PlayerScreen(playing, actions(port)) } }
        // the chapter list is a lazy list: scroll until the row exists
        rule.onNode(hasScrollAction()).performScrollToNode(hasTestTag("${PlayerTags.CHAPTERS}-2"))
        rule.onNodeWithTag("${PlayerTags.CHAPTERS}-2").performClick()
        assertEquals(listOf("chapter 2"), port.calls)
    }

    @Test fun `the speed and the sleep timer are chosen from lists`() {
        val port = FakePlayback(playing)
        rule.setContent { MoreaderTheme { PlayerScreen(playing, actions(port)) } }
        rule.onNodeWithTag(PlayerTags.SPEED).performClick()
        rule.onNodeWithText(string(R.string.player_speed_value, "2.5")).performClick()
        rule.onNodeWithTag(PlayerTags.SLEEP).performClick()
        rule.onNodeWithText(string(R.string.duration_minutes, 45)).assertIsDisplayed() // 15, 30, 45 and 60
        rule.onNodeWithText(string(R.string.duration_minutes, 15)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.duration_minutes, 60)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.player_sleep_chapter)).performClick()
        rule.onNodeWithTag(PlayerTags.SLEEP).performClick()
        rule.onNodeWithText(string(R.string.player_sleep_off)).performClick()
        assertEquals(listOf("speed 2.5", "sleep ${SleepSpec.EndOfChapter}", "sleepOff"), port.calls)
    }

    @Test fun `a running sleep timer shows the time left`() {
        val state = playing.copy(sleep = SleepTimer.At(1), sleepRemainingMs = 754_000)
        rule.setContent { MoreaderTheme { PlayerScreen(state, actions(FakePlayback(state))) } }
        rule.onNodeWithText("12:34").assertIsDisplayed()
    }

    @Test fun `when another device is further along the player offers to jump there`() {
        val port = FakePlayback(playing)
        val state = playing.copy(serverPositionS = 5_000.0)
        rule.setContent { MoreaderTheme { PlayerScreen(state, actions(port)) } }
        rule.onNodeWithTag(PlayerTags.STALE).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.player_server_ahead, "1:23:20")).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.player_jump)).performClick()
        assertEquals(listOf("acceptServer"), port.calls)
    }

    @Test fun `the skip buttons are configurable and shown with their seconds`() {
        val port = FakePlayback(playing)
        var state by mutableStateOf(playing)
        rule.setContent { MoreaderTheme { PlayerScreen(state, actions(port)) } }
        rule.onNodeWithText(string(R.string.player_skip_settings)).performClick()
        rule.onNodeWithText("10 s").performClick()
        rule.onNodeWithText("45 s").performClick()
        rule.onNodeWithText(string(R.string.player_save)).performClick()
        assertEquals(listOf("skip 10 45"), port.calls)
        state = playing.copy(skipBackS = 10, skipForwardS = 45)
        rule.onNodeWithContentDescription(string(R.string.player_skip_forward, 45)).assertIsDisplayed()
    }

    @Test fun `skip silence and louder are in the speed sheet, and the two switches with the skip buttons`() {
        val calls = mutableListOf<String>()
        val all =
            actions(FakePlayback(playing)).copy(
                onSkipSilence = { calls += "silence $it" },
                onLouder = { calls += "louder $it" },
                onRewindAfterPause = { calls += "rewind $it" },
                onChapterButtons = { calls += "chapters $it" },
            )
        rule.setContent { MoreaderTheme { PlayerScreen(playing.copy(rewindAfterPause = true), all) } }
        rule.onNodeWithTag(PlayerTags.SPEED).performClick()
        rule.onNodeWithTag(PlayerTags.SKIP_SILENCE).performScrollTo().performClick()
        rule.onNodeWithTag(PlayerTags.LOUDER).performScrollTo().performClick()
        rule.onNodeWithText(string(R.string.player_close_dialog)).performClick()
        rule.onNodeWithText(string(R.string.player_skip_settings)).performClick()
        rule.onNodeWithTag(PlayerTags.REWIND).performScrollTo().performClick()
        rule.onNodeWithTag(PlayerTags.CHAPTER_BUTTONS).performScrollTo().performClick()
        assertEquals(listOf("silence true", "louder true", "rewind false", "chapters true"), calls)
    }

    @Test fun `after a jump the player offers the way back, and lists where I was`() {
        val port = FakePlayback(playing)
        var undone = 0
        val state = playing.copy(undoS = 5_025.0, marks = listOf(PlayMark(600.0, jump = true, at = System.currentTimeMillis())))
        rule.setContent { MoreaderTheme { PlayerScreen(state, actions(port).copy(onUndoJump = { undone++ })) } }
        rule.onNodeWithText(string(R.string.player_undo, "1:23:45")).performClick()
        assertEquals(1, undone)
        rule.onNode(hasScrollAction()).performScrollToNode(hasTestTag(PlayerTags.HISTORY))
        rule.onNodeWithTag(PlayerTags.HISTORY).performClick()
        rule.onNode(hasScrollAction()).performScrollToNode(hasTestTag("${PlayerTags.HISTORY}-0"))
        rule.onNodeWithTag("${PlayerTags.HISTORY}-0").performClick()
        assertEquals(listOf("seek 600.0"), port.calls)
    }

    @Test fun `a book that cannot be played says why and offers a retry`() {
        val port = FakePlayback()
        val state = PlayerUiState(itemId = 9, status = PlayerStatus.Error, error = LoadError.NoFiles)
        rule.setContent { MoreaderTheme { PlayerScreen(state, actions(port)) } }
        rule.onNodeWithText(string(R.string.error_no_files)).assertIsDisplayed()
        rule.onNodeWithText(string(R.string.retry)).performClick()
        assertEquals(listOf("retry"), port.calls)
    }

    // Typing in the note dialog is not driven here: under Robolectric a text field in a dialog never lets this
    // module's Compose tests go idle. What a bookmark stores is checked in AnnotationRepositoryTest.
    @Test fun `bookmarks are listed to open, delete and export, under a button that adds one`() {
        val calls = mutableListOf<String>()
        val state = PlayerUiState(itemId = 9, title = "Dune audio", status = PlayerStatus.Ready, positionS = 75.0, totalS = 600.0)
        val bookmarks =
            AudioBookmarks(
                items = listOf(AudioBookmark("b1", 42.0, "the spice")),
                onAdd = { at, note -> calls += "add $at $note" },
                onOpen = { calls += "open $it" },
                onEdit = { id, note -> calls += "edit $id $note" },
                onDelete = { calls += "delete $it" },
                onExport = { calls += "export" },
            )
        rule.setContent { MoreaderTheme { PlayerScreen(state, actions(FakePlayback(state)), bookmarks = bookmarks) } }

        fun scrollTo(tag: String) = rule.onNode(hasScrollToNodeAction()).performScrollToNode(hasTestTag(tag))
        scrollTo(BookmarkTags.ADD)
        rule.onNodeWithTag(BookmarkTags.ADD).assertIsDisplayed()
        scrollTo(BookmarkTags.row("b1"))
        rule.onNodeWithText("the spice").performClick()
        rule.onNodeWithTag(BookmarkTags.delete("b1")).performClick()
        scrollTo(BookmarkTags.EXPORT)
        rule.onNodeWithTag(BookmarkTags.EXPORT).performClick()
        assertEquals(listOf("open 42.0", "delete b1", "export"), calls)
    }
}
