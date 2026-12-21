package app.moreader.data.download

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map

/** What happens to a download when the user marks its book as finished. */
enum class AfterFinish(
    val key: String,
) {
    Ask("ask"),
    Remove("remove"),
    Keep("keep"),
}

/** How the Downloads screen orders what is on the device. */
enum class DownloadSort(
    val key: String,
) {
    LastOpened("opened"),
    Size("size"),
    Title("title"),
}

/** What the user chose for downloads (device-wide, not per account). */
data class DownloadSettings(
    /** Download only on an unmetered network (Wi-Fi). */
    val wifiOnly: Boolean = true,
    /** The most bytes all downloads of the account may hold; 0 = no limit. */
    val limitBytes: Long = 0,
    /** Comics: the width in pixels the pages are fetched at; 0 = the original images. */
    val comicWidth: Int = DEFAULT_COMIC_WIDTH,
    val afterFinish: AfterFinish = AfterFinish.Ask,
    val sort: DownloadSort = DownloadSort.LastOpened,
    /** New books from the phone are looked up on the server by their fingerprint (ADR 0024). */
    val checkPhoneBooks: Boolean = true,
) {
    companion object {
        /** Enough for phones and most tablets, and about a third to a half the size of a 3000 px scan. */
        const val DEFAULT_COMIC_WIDTH = 1600
        val COMIC_WIDTHS = listOf(1200, 1600, 2400, 0)
        val LIMITS_GB = listOf(0, 1, 2, 5, 10, 20)
    }
}

class DownloadSettingsStore(
    private val store: DataStore<Preferences>,
) {
    private val wifi = booleanPreferencesKey("wifi_only")
    private val limit = longPreferencesKey("limit_bytes")
    private val width = intPreferencesKey("comic_width")
    private val afterFinish = stringPreferencesKey("after_finish")
    private val sort = stringPreferencesKey("sort")
    private val checkPhone = booleanPreferencesKey("check_phone_books")

    val flow: Flow<DownloadSettings> =
        store.data.map {
            DownloadSettings(
                wifiOnly = it[wifi] ?: true,
                limitBytes = (it[limit] ?: 0L).coerceAtLeast(0),
                comicWidth = (it[width] ?: DownloadSettings.DEFAULT_COMIC_WIDTH).coerceIn(0, 4096),
                afterFinish = AfterFinish.entries.firstOrNull { choice -> choice.key == it[afterFinish] } ?: AfterFinish.Ask,
                sort = DownloadSort.entries.firstOrNull { order -> order.key == it[sort] } ?: DownloadSort.LastOpened,
                checkPhoneBooks = it[checkPhone] ?: true,
            )
        }

    suspend fun current(): DownloadSettings = flow.first()

    suspend fun setWifiOnly(value: Boolean) {
        store.edit { it[wifi] = value }
    }

    suspend fun setLimitBytes(value: Long) {
        store.edit { it[limit] = value.coerceAtLeast(0) }
    }

    suspend fun setAfterFinish(value: AfterFinish) {
        store.edit { it[afterFinish] = value.key }
    }

    suspend fun setSort(value: DownloadSort) {
        store.edit { it[sort] = value.key }
    }

    suspend fun setCheckPhoneBooks(value: Boolean) {
        store.edit { it[checkPhone] = value }
    }

    suspend fun setComicWidth(value: Int) {
        store.edit { it[width] = value.coerceIn(0, 4096) }
    }
}
