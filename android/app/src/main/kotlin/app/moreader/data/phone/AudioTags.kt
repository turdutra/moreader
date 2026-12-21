package app.moreader.data.phone

import android.content.Context
import android.net.Uri
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.util.UnstableApi
import androidx.media3.inspector.MetadataRetriever
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.util.concurrent.TimeUnit

/** The tags of one audio file. */
data class AudioTags(
    val title: String? = null,
    val album: String? = null,
    val artist: String? = null,
    val albumArtist: String? = null,
    val track: Int? = null,
    val cover: ByteArray? = null,
    val durationS: Double? = null,
)

fun interface AudioTagReader {
    /** Never throws for a file it cannot read: then there are no tags. */
    suspend fun read(file: File): AudioTags
}

/** Tags through Media3's [MetadataRetriever] (the same extractors the player uses: ID3, MP4, Vorbis comments). */
@OptIn(UnstableApi::class)
class Media3AudioTags(
    private val context: Context,
) : AudioTagReader {
    override suspend fun read(file: File): AudioTags =
        withContext(Dispatchers.IO) {
            try {
                MetadataRetriever.Builder(context, MediaItem.fromUri(Uri.fromFile(file))).build().use { retriever ->
                    val groups = retriever.retrieveTrackGroups().get(TIMEOUT_S, TimeUnit.SECONDS)
                    val builder = MediaMetadata.Builder()
                    for (group in 0 until groups.length) {
                        for (track in 0 until groups.get(group).length) {
                            groups
                                .get(group)
                                .getFormat(track)
                                .metadata
                                ?.let(builder::populateFromMetadata)
                        }
                    }
                    val tags = builder.build()
                    val duration = retriever.retrieveDurationUs().get(TIMEOUT_S, TimeUnit.SECONDS)
                    AudioTags(
                        title = tags.title
                            ?.toString()
                            ?.trim()
                            ?.takeIf { it.isNotEmpty() },
                        album = tags.albumTitle
                            ?.toString()
                            ?.trim()
                            ?.takeIf { it.isNotEmpty() },
                        artist = tags.artist
                            ?.toString()
                            ?.trim()
                            ?.takeIf { it.isNotEmpty() },
                        albumArtist = tags.albumArtist
                            ?.toString()
                            ?.trim()
                            ?.takeIf { it.isNotEmpty() },
                        track = tags.trackNumber,
                        cover = tags.artworkData,
                        durationS = duration.takeIf { it != C.TIME_UNSET && it > 0 }?.let { it / 1_000_000.0 },
                    )
                }
            } catch (e: InterruptedException) {
                throw e
            } catch (e: Exception) {
                Log.w("Media3AudioTags", "no tags", e)
                AudioTags()
            }
        }

    private companion object {
        const val TIMEOUT_S = 20L
    }
}
