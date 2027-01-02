package app.moreader.audio

import android.content.Context

/**
 * The book last listened to, for "play" with the app closed. SharedPreferences, because the receiver of a media button
 * has to know at once whether there is anything to resume.
 */
class ResumeStore(
    context: Context,
) {
    private val prefs = context.applicationContext.getSharedPreferences("resume_audio", Context.MODE_PRIVATE)

    val itemId: Long? get() = prefs.getLong(ITEM, 0).takeIf { it != 0L }

    fun save(itemId: Long) = prefs.edit().putLong(ITEM, itemId).apply()

    fun clear() = prefs.edit().clear().apply()

    private companion object {
        const val ITEM = "item"
    }
}
