package app.moreader.feature.reader

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.moreader.feature.reader.speech.ReadAloudState
import app.moreader.feature.reader.speech.SPEECH_SPEEDS
import app.moreader.feature.reader.speech.SpeechVoice

object SpeechTags {
    const val BAR = "reader-speech-bar"
    const val TOGGLE = "reader-speech-toggle"
    const val STOP = "reader-speech-stop"
    const val SPEED = "reader-speech-speed"
    const val VOICE = "reader-speech-voice"
}

/** The controls while the book is read aloud: previous, play or pause, next, speed, voice, stop. */
@Composable
internal fun ReadAloudBar(
    state: ReadAloudState,
    onToggle: () -> Unit,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
    onSpeed: (Float) -> Unit,
    onVoice: (String?) -> Unit,
    onStop: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var speeds by remember { mutableStateOf(false) }
    var voices by remember { mutableStateOf(false) }
    Surface(modifier.fillMaxWidth().testTag(SpeechTags.BAR), color = MaterialTheme.colorScheme.surface, shadowElevation = 6.dp) {
        Column(Modifier.windowInsetsPadding(WindowInsets.navigationBars).padding(horizontal = 8.dp)) {
            val problem =
                when {
                    state.unavailable || state.speech.failed -> stringResource(R.string.reader_speak_unavailable)
                    state.starting -> stringResource(R.string.reader_speak_starting)
                    else -> null
                }
            problem?.let { Text(it, Modifier.padding(8.dp), style = MaterialTheme.typography.bodySmall) }
            if (state.speech.fellBack) {
                Text(
                    stringResource(R.string.reader_speak_voice_fell_back),
                    Modifier.padding(8.dp),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly, Alignment.CenterVertically) {
                IconButton(onClick = onPrevious) {
                    Icon(ReaderIcons.Previous, contentDescription = stringResource(R.string.reader_speak_previous))
                }
                IconButton(onClick = onToggle, modifier = Modifier.testTag(SpeechTags.TOGGLE)) {
                    Icon(
                        if (state.speech.playing) ReaderIcons.Pause else Icons.Filled.PlayArrow,
                        contentDescription =
                            stringResource(
                                if (state.speech.playing) R.string.reader_speak_pause else R.string.reader_speak_play,
                            ),
                    )
                }
                IconButton(onClick = onNext) {
                    Icon(ReaderIcons.Next, contentDescription = stringResource(R.string.reader_speak_next))
                }
                Box {
                    TextButton(onClick = { speeds = true }, modifier = Modifier.testTag(SpeechTags.SPEED)) {
                        Text(stringResource(R.string.reader_speak_speed, speedText(state.speech.speed)))
                    }
                    DropdownMenu(speeds, onDismissRequest = { speeds = false }) {
                        for (speed in SPEECH_SPEEDS) {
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
                Box {
                    TextButton(onClick = { voices = true }, modifier = Modifier.testTag(SpeechTags.VOICE)) {
                        Text(stringResource(R.string.reader_speak_voice))
                    }
                    DropdownMenu(voices, onDismissRequest = { voices = false }, modifier = Modifier.heightIn(max = 320.dp)) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.reader_speak_voice_default)) },
                            onClick = {
                                voices = false
                                onVoice(null)
                            },
                        )
                        val (server, phone) = state.speech.voices.partition { it.server }
                        val groups =
                            listOf(
                                R.string.reader_speak_server_voices to server,
                                R.string.reader_speak_phone_voices to phone,
                            )
                        for ((heading, group) in groups) {
                            // The phone's voices have a heading only below the server's.
                            if (server.isNotEmpty() && group.isNotEmpty()) {
                                Text(
                                    stringResource(heading),
                                    Modifier.padding(horizontal = 12.dp, vertical = 4.dp),
                                    style = MaterialTheme.typography.labelMedium,
                                    color = MaterialTheme.colorScheme.primary,
                                )
                            }
                            for (voice in group) {
                                VoiceItem(voice, voice.id == state.speech.voiceId) {
                                    voices = false
                                    onVoice(voice.id)
                                }
                            }
                        }
                    }
                }
                IconButton(onClick = onStop, modifier = Modifier.testTag(SpeechTags.STOP)) {
                    Icon(Icons.Filled.Close, contentDescription = stringResource(R.string.reader_speak_stop))
                }
            }
        }
    }
}

@Composable
private fun VoiceItem(
    voice: SpeechVoice,
    chosen: Boolean,
    onClick: () -> Unit,
) {
    DropdownMenuItem(
        text = {
            Text(
                if (voice.needsNetwork) stringResource(R.string.reader_speak_voice_network, voice.label) else voice.label,
                fontWeight = if (chosen) FontWeight.Bold else null,
            )
        },
        onClick = onClick,
    )
}

private fun speedText(speed: Float): String = if (speed % 1f == 0f) speed.toInt().toString() else speed.toString()
