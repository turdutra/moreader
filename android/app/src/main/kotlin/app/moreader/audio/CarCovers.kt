package app.moreader.audio

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.database.Cursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.util.Log
import app.moreader.MoreaderApplication
import app.moreader.data.download.DownloadLayout
import app.moreader.data.fonts.copyBounded
import app.moreader.data.model.ItemKind
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.Request
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException

/**
 * Covers for the car and the media notification, as `content://` files. The provider is not exported: Android Auto is
 * granted each address it is handed ([grant]), and no other app can read any. A cover that is not on the phone is
 * fetched here, with the app's client, so that the session token never leaves the app.
 */
class CarCovers : ContentProvider() {
    override fun onCreate() = true

    override fun openFile(
        uri: Uri,
        mode: String,
    ): ParcelFileDescriptor {
        if (mode != "r") throw FileNotFoundException("read only")
        val context = context ?: throw FileNotFoundException()
        val book = uri.pathSegments.singleOrNull()?.let(CarIds::parseBook) ?: throw FileNotFoundException(uri.toString())
        // Called on a binder thread or a loader's: waiting here holds up nothing on screen.
        val file =
            runBlocking { withTimeoutOrNull(WAIT_MS) { find(context, book) } } ?: throw FileNotFoundException(uri.toString())
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    private suspend fun find(
        context: Context,
        book: CarIds.Book,
    ): File? {
        val container = (context.applicationContext as MoreaderApplication).container
        val account = container.awaitAccount() ?: return null
        book.itemId?.let {
            return account.local
                .directory(it)
                ?.let { dir -> File(dir, DownloadLayout.COVER) }
                ?.takeIf(File::isFile)
        }
        val workId = book.workId ?: return null
        val downloaded =
            account.db
                .downloads()
                .observeAll(account.session.serverId, account.session.user.id)
                .first()
                .filter { it.workId == workId && it.kind == ItemKind.Audio.wire }
        for (row in downloaded) account.downloads.coverFile(row.itemId)?.let { return it }
        // Only a work the account's library holds.
        val path = account.db
            .library()
            .work(account.session.serverId, workId)
            ?.coverPath ?: return null
        val cached = File(directory(context), "${account.session.serverId}_$workId")
        if (cached.isFile && cached.length() > 0) return cached
        return try {
            val url = account.api.resolve(path, mapOf("size" to "thumb"))
            container.httpClient.newCall(Request.Builder().url(url).build()).execute().use { response ->
                if (!response.isSuccessful) return null
                cached.parentFile?.mkdirs()
                val part = File(cached.path + ".part")
                cached.takeIf { copyBounded(response.body.byteStream(), part, MAX_BYTES) && part.renameTo(it) }
            }
        } catch (e: IOException) {
            Log.w(TAG, "could not fetch a cover", e)
            null
        }
    }

    override fun getType(uri: Uri) = "image/*"

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor? = null

    override fun insert(
        uri: Uri,
        values: ContentValues?,
    ): Uri? = null

    override fun update(
        uri: Uri,
        values: ContentValues?,
        selection: String?,
        selectionArgs: Array<out String>?,
    ) = 0

    override fun delete(
        uri: Uri,
        selection: String?,
        selectionArgs: Array<out String>?,
    ) = 0

    companion object {
        private const val TAG = "CarCovers"
        private const val WAIT_MS = 10_000L

        /** No small picture is larger than this, whatever the server sends. */
        private const val MAX_BYTES = 8L * 1024 * 1024

        private fun directory(context: Context) = File(context.cacheDir, "car_covers")

        fun uri(
            context: Context,
            key: String,
        ): Uri = Uri.parse("content://${context.packageName}.covers/$key")

        /** Lets Android Auto read one cover. */
        fun grant(
            context: Context,
            key: String,
        ) {
            try {
                context.grantUriPermission(ControllerPolicy.ANDROID_AUTO, uri(context, key), Intent.FLAG_GRANT_READ_URI_PERMISSION)
            } catch (e: SecurityException) {
                Log.w(TAG, "could not grant a cover", e)
            }
        }

        /** Sign-out. */
        fun clear(context: Context) {
            directory(context).deleteRecursively()
        }
    }
}
