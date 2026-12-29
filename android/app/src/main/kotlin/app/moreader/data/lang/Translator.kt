package app.moreader.data.lang

/** What a translation came to. */
sealed interface Translation {
    data class Done(
        val text: String,
    ) : Translation

    /** The models of these languages are not on the device: download them on the Languages screen. */
    data class ModelMissing(
        val languages: List<String>,
    ) : Translation

    /** The engine knows no such language. */
    data class Unsupported(
        val language: String,
    ) : Translation

    /** This phone cannot translate at all (no Google Play services). */
    data object Unavailable : Translation

    data object Failed : Translation
}

/**
 * Translates on the device (ADR 0007). Nothing in the UI knows which engine is behind it; today it is ML Kit
 * ([app.moreader.translate.MlKitTranslator]), Bergamot could be a second one.
 */
interface Translator {
    /** False when this phone cannot translate with this engine. */
    val available: Boolean

    /** The languages it can translate, as codes (`en`, `pt`). */
    fun supported(): List<String>

    /** Whether it can translate from or into the language with this code. */
    fun supports(language: String): Boolean = language in supported()

    /** Whether a text of a book in [source] can be turned into [target] here (else there is no "Translate"). */
    fun canTranslate(
        source: String?,
        target: String,
    ): Boolean = available && source != null && source != target && supports(source) && supports(target)

    /** The languages whose model is on the device. */
    suspend fun downloaded(): Set<String>

    /** Fetches the model of [language]; false when it cannot, throws with the reason when the download failed. */
    suspend fun download(
        language: String,
        wifiOnly: Boolean,
    ): Boolean

    suspend fun delete(language: String)

    /** Translates exactly [text]. Never downloads anything. */
    suspend fun translate(
        text: String,
        source: String,
        target: String,
    ): Translation

    /** Gives back the memory of a model that is loaded; the next translation loads it again. */
    fun release() {}
}
