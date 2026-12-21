package app.moreader.data.phone

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import java.io.IOException

/**
 * What the file picker or another app handed over, ready to copy. Asks the owning apps for names and sizes, so it is not
 * for the main thread. Everything they say (name, type, size) is only a hint.
 */
fun contentSources(
    resolver: ContentResolver,
    uris: List<Uri>,
): List<ImportSource> =
    uris.map { uri ->
        var name: String? = null
        var size: Long? = null
        runCatching {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    name = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 }?.let(cursor::getString)
                    size =
                        cursor
                            .getColumnIndex(OpenableColumns.SIZE)
                            .takeIf { it >= 0 && !cursor.isNull(it) }
                            ?.let(cursor::getLong)
                            ?.takeIf { it >= 0 }
                }
            }
        }
        // "primary:Audiobooks/Raven/01.mp3" names a folder; an opaque id ("msf:12") does not.
        val folder =
            runCatching { DocumentsContract.getDocumentId(uri) }
                .getOrNull()
                ?.takeIf { '/' in it }
                ?.let { "${uri.authority}:${it.substringBeforeLast('/')}" }
        ImportSource(
            name = name?.takeIf { it.isNotBlank() } ?: uri.lastPathSegment?.substringAfterLast('/') ?: "book",
            size = size,
            mimeType = runCatching { resolver.getType(uri) }.getOrNull(),
            folder = folder,
        ) { resolver.openInputStream(uri) ?: throw IOException("The other app gives no content.") }
    }
