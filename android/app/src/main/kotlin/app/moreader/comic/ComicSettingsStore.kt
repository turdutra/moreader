package app.moreader.comic

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import app.moreader.data.model.ReadingDirection
import app.moreader.feature.comic.BRIGHTNESS_MAX
import app.moreader.feature.comic.BRIGHTNESS_MIN
import app.moreader.feature.comic.ComicSettings
import app.moreader.feature.comic.PageFit
import app.moreader.feature.comic.PageLayout
import app.moreader.feature.comic.ReaderTheme
import kotlinx.coroutines.flow.first
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import app.moreader.feature.comic.ReadingDirection as ReaderDirection

/**
 * The reader's settings, remembered per series (a work without a series has its own): a manga series
 * stays right-to-left and night-themed from one volume to the next. Stored as JSON in DataStore.
 */
class ComicSettingsStore(
    private val store: DataStore<Preferences>,
    private val json: Json = Json { ignoreUnknownKeys = true },
) {
    suspend fun load(key: String): ComicSettings? =
        store.data
            .first()[stringPreferencesKey(key)]
            ?.let { raw -> runCatching { json.decodeFromString(Stored.serializer(), raw).toSettings() }.getOrNull() }

    suspend fun save(
        key: String,
        settings: ComicSettings,
    ) {
        store.edit { it[stringPreferencesKey(key)] = json.encodeToString(Stored.serializer(), Stored.of(settings)) }
    }

    /**
     * What a series nobody set up starts with: the default made with "Use for all comics", else the reader's own. A book
     * that says how it is read keeps that.
     */
    suspend fun start(direction: ReadingDirection?): ComicSettings {
        val all = load(DEFAULT_KEY) ?: return initial(direction)
        return if (direction == null) all else all.copy(direction = initial(direction).direction)
    }

    suspend fun saveDefault(settings: ComicSettings) = save(DEFAULT_KEY, settings)

    /** Forgets every remembered setting (sign-out: the keys are ids of the account's series and works). */
    suspend fun clear() {
        store.edit { it.clear() }
    }

    @Serializable
    private data class Stored(
        val direction: String,
        val layout: String,
        val fit: String,
        val theme: String,
        val keepScreenOn: Boolean,
        val volumeKeys: Boolean,
        val coverAlone: Boolean,
        val cutMargins: Boolean = false,
        val splitWide: Boolean = false,
        val brightness: Int = 100,
        val warmth: Int = 0,
        val grey: Boolean = false,
        val showHidden: Boolean = false,
    ) {
        fun toSettings() =
            ComicSettings(
                direction = enumOr(direction, ReaderDirection.LTR),
                layout = enumOr(layout, PageLayout.AUTO),
                fit = enumOr(fit, PageFit.SCREEN),
                theme = enumOr(theme, ReaderTheme.NIGHT),
                keepScreenOn = keepScreenOn,
                volumeKeys = volumeKeys,
                coverAlone = coverAlone,
                cutMargins = cutMargins,
                splitWide = splitWide,
                brightness = brightness.coerceIn(BRIGHTNESS_MIN, BRIGHTNESS_MAX),
                warmth = warmth.coerceIn(0, 100),
                grey = grey,
                showHidden = showHidden,
            )

        companion object {
            fun of(s: ComicSettings) =
                Stored(
                    s.direction.name,
                    s.layout.name,
                    s.fit.name,
                    s.theme.name,
                    s.keepScreenOn,
                    s.volumeKeys,
                    s.coverAlone,
                    s.cutMargins,
                    s.splitWide,
                    s.brightness,
                    s.warmth,
                    s.grey,
                    s.showHidden,
                )

            private inline fun <reified E : Enum<E>> enumOr(
                name: String,
                fallback: E,
            ): E = enumValues<E>().firstOrNull { it.name == name } ?: fallback
        }
    }

    companion object {
        private const val DEFAULT_KEY = "default"

        /** The key under which the settings of a series (or of a lone work) are kept. */
        fun key(
            seriesId: Long?,
            workId: Long,
        ): String = if (seriesId != null) "series-$seriesId" else "work-$workId"

        /** What a series starts with: the direction its metadata asks for, the reader's defaults otherwise. */
        fun initial(direction: ReadingDirection?): ComicSettings =
            ComicSettings(
                direction =
                    when (direction) {
                        ReadingDirection.Rtl -> ReaderDirection.RTL
                        ReadingDirection.Webtoon -> ReaderDirection.WEBTOON
                        else -> ReaderDirection.LTR
                    },
            )
    }
}
