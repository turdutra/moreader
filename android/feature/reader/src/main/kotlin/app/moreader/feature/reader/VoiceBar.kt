package app.moreader.feature.reader

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

object VoiceTags {
    const val BAR = "reader-voice-bar"
    const val LISTEN = "reader-listen"
    const val TOGGLE = "reader-voice-toggle"
    const val STOP = "reader-voice-stop"
    const val SPEED = "reader-voice-speed"
    const val BACK = "reader-voice-back"
}

/** The controls while the page goes with the audiobook: play or pause, speed, back to the voice, stop. */
@Composable
internal fun VoiceBar(
    state: VoiceState,
    onToggle: () -> Unit,
    onSpeed: (Float) -> Unit,
    onBack: () -> Unit,
    onStop: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var speeds by remember { mutableStateOf(false) }
    Surface(modifier.fillMaxWidth().testTag(VoiceTags.BAR), color = MaterialTheme.colorScheme.surface, shadowElevation = 6.dp) {
        Column(Modifier.padding(horizontal = 8.dp)) {
            if (state.failed) {
                Text(stringResource(R.string.reader_voice_failed), Modifier.padding(8.dp), style = MaterialTheme.typography.bodySmall)
            }
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly, Alignment.CenterVertically) {
                IconButton(onClick = onToggle, modifier = Modifier.testTag(VoiceTags.TOGGLE)) {
                    Icon(
                        if (state.playing) ReaderIcons.Pause else Icons.Filled.PlayArrow,
                        contentDescription =
                            stringResource(if (state.playing) R.string.reader_voice_pause else R.string.reader_voice_play),
                    )
                }
                Box {
                    TextButton(onClick = { speeds = true }, modifier = Modifier.testTag(VoiceTags.SPEED)) {
                        Text(stringResource(R.string.reader_speak_speed, speedText(state.speed)))
                    }
                    DropdownMenu(speeds, onDismissRequest = { speeds = false }) {
                        for (speed in state.speeds) {
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.reader_speak_speed, speedText(speed))) },
                                onClick = {
                                    speeds = false
                                    onSpeed(speed)
                                },
                            )
                        }
                    }
                }
                if (!state.following) BackToVoice(onBack)
                IconButton(onClick = onStop, modifier = Modifier.testTag(VoiceTags.STOP)) {
                    Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.reader_voice_stop))
                }
            }
        }
    }
}

@Composable
internal fun BackToVoice(
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
) {
    TextButton(onClick = onBack, modifier = modifier.testTag(VoiceTags.BACK)) {
        Text(stringResource(R.string.reader_voice_back))
    }
}
