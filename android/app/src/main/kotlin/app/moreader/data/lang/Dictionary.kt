package app.moreader.data.lang

/** A meaning: from the general to the specific (usually one text), and examples. */
data class Sense(
    val glosses: List<String>,
    val examples: List<String>,
)

/** A headword with one part of speech. */
data class DictionaryEntry(
    val word: String,
    val pos: String,
    val senses: List<Sense>,
    /** Wiktionary's translations into the asked language; empty when it has none. */
    val translations: List<String>,
)

/** The entries of one word of the selection. */
data class WordEntries(
    val word: String,
    val entries: List<DictionaryEntry>,
)

/** What a dictionary says about a selection: entries of the whole (a word or an expression), and of each word. */
data class DictionaryAnswer(
    val phrase: List<DictionaryEntry>,
    /** For a selection of two or more words; else empty. */
    val words: List<WordEntries>,
    /** The credit to show with the text. */
    val attribution: String,
) {
    val isEmpty: Boolean get() = phrase.isEmpty() && words.all { it.entries.isEmpty() }
}

/**
 * Looks selections up (ADR 0007). Nothing in the UI knows which data is behind it; today it is [LocalDictionaries]
 * over the SQLite files downloaded from the server.
 */
interface Dictionary {
    /**
     * What the dictionary of [language] says about [query], with translations into [target] when it has them. Null
     * when there is no dictionary for the language.
     */
    suspend fun lookup(
        language: String,
        query: LookupQuery,
        target: String?,
    ): DictionaryAnswer?
}
