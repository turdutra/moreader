package app.moreader.ui.player

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.moreader.R
import app.moreader.audio.PlayerStatus
import app.moreader.audio.PlayerUiState
import app.moreader.ui.common.CoverAspect
import app.moreader.ui.common.CoverImage
import app.moreader.ui.common.formatClock
import app.moreader.ui.common.message

object PlayerTags {
    const val MINI = "mini-player"
    const val MINI_TOGGLE = "mini-toggle"
    const val MINI_CLOSE = "mini-close"
    const val FULL = "full-player"
    const val SCRUBBER = "player-scrubber"
    const val TOGGLE = "player-toggle"
    const val SPEED = "player-speed"
    const val SLEEP = "player-sleep"
    const val CHAPTERS = "player-chapters"
    const val STALE = "player-stale"
    const val IN_STEP = "player-in-step"
    const val RETURN = "player-return"
    const val MOMENT = "player-moment"
    const val MOMENT_LENGTH = "player-moment-length"
    const val UNDO = "player-undo"
    const val HISTORY = "player-history"
    const val SKIP_SILENCE = "player-skip-silence"
    const val LOUDER = "player-louder"
    const val REWIND = "player-rewind"
    const val CHAPTER_BUTTONS = "player-chapter-buttons"
}

/** The player's bar above the navigation: cover, title, where you are, play/pause, close. Tap to open the player. */
@Composable
fun MiniPlayer(
    state: PlayerUiState,
    onToggle: () -> Unit,
    onOpen: () -> Unit,
    onClose: () -> Unit,
    onRetry: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        modifier = modifier.fillMaxWidth().testTag(PlayerTags.MINI),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        tonalElevation = 3.dp,
    ) {
        Column {
            val fraction = if (state.totalS > 0) (state.positionS / state.totalS).toFloat().coerceIn(0f, 1f) else 0f
            LinearProgressIndicator(progress = { fraction }, modifier = Modifier.fillMaxWidth().height(2.dp))
            Row(
                Modifier.fillMaxWidth().clickable(onClick = onOpen).padding(horizontal = 12.dp, vertical = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                CoverImage(state.coverUrl, state.title.ifEmpty { "?" }, Modifier.height(48.dp).aspectRatio(CoverAspect))
                Column(Modifier.weight(1f)) {
                    Text(state.title, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    val second =
                        when (state.status) {
                            PlayerStatus.Loading -> {
                                stringResource(R.string.player_loading)
                            }

                            PlayerStatus.Error -> {
                                state.error?.message() ?: stringResource(R.string.error_unexpected)
                            }

                            else -> {
                                listOfNotNull(
                                    state.chapterTitle,
                                    stringResource(R.string.player_position_of, formatClock(state.positionS), formatClock(state.totalS)),
                                ).joinToString(" · ")
                            }
                        }
                    Text(
                        second,
                        style = MaterialTheme.typography.labelSmall,
                        color = if (state.status ==
                            PlayerStatus.Error
                        ) {
                            MaterialTheme.colorScheme.error
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                when (state.status) {
                    PlayerStatus.Loading -> {
                        CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
                    }

                    PlayerStatus.Error -> {
                        IconButton(onClick = onRetry, modifier = Modifier.testTag(PlayerTags.MINI_TOGGLE)) {
                            Icon(Icons.Filled.Refresh, contentDescription = stringResource(R.string.retry))
                        }
                    }

                    else -> {
                        IconButton(onClick = onToggle, modifier = Modifier.testTag(PlayerTags.MINI_TOGGLE)) {
                            Icon(
                                if (state.playing) PlayerIcons.Pause else Icons.Filled.PlayArrow,
                                contentDescription = stringResource(if (state.playing) R.string.player_pause else R.string.player_play),
                            )
                        }
                    }
                }
                IconButton(onClick = onClose, modifier = Modifier.testTag(PlayerTags.MINI_CLOSE)) {
                    Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.player_close))
                }
            }
        }
    }
}
