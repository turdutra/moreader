package app.moreader.data.lang

import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import app.moreader.data.api.ApiJson
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import java.io.Closeable
import java.io.File

/** The version of the file's schema this app reads (`meta.format_version`). */
private const val FORMAT_VERSION = "1"

private const val MAX_PHRASE_ENTRIES = 8
private const val MAX_WORD_ENTRIES = 6
private const val MAX_SENSES = 20
private const val MAX_LEMMAS = 8
private const val MAX_PARTIALS = 64

@Serializable
private data class StoredSense(
    @SerialName("g") val glosses: List<String> = emptyList(),
    @SerialName("x") val examples: List<String> = emptyList(),
)

/**
 * One downloaded dictionary, opened read only. The rules are those of the server (ADR 0020, `dictionary/reader.rs`):
 *
 * 1. the whole selection as an entry, then as a form of one, then (two words or more) as an expression whose words
 *    may each be replaced by their lemma ("kicked the bucket" finds "kick the bucket"); in English a possessive may
 *    stand for "one's"/"someone's" and an object pronoun for "someone"/"oneself";
 * 2. for two words or more, each word on its own.
 *
 * Not thread safe to close while looking up; [LocalDictionaries] takes care of that.
 */
class LocalDictionary private constructor(
    private val db: SQLiteDatabase,
    val language: String,
    val attribution: String,
) : Closeable {
    private data class Found(
        val id: Long,
        val word: String,
        val pos: String,
        val senses: String,
    )

    fun lookup(
        query: LookupQuery,
        target: String?,
    ): DictionaryAnswer {
        val phrase = LinkedHashMap<Long, Found>()
        entriesOf(query.key, query.shown, phrase, MAX_PHRASE_ENTRIES)
        val words =
            if (query.words.size < 2) {
                emptyList()
            } else {
                for (tokens in phraseKeys(query)) {
                    add(
                        phrase,
                        rows(
                            "SELECT e.id, e.word, e.pos, e.senses FROM phrases p " +
                                "JOIN entries e ON e.id = p.entry_id WHERE p.tokens = ? ORDER BY e.id",
                            tokens,
                        ),
                        MAX_PHRASE_ENTRIES,
                    )
                }
                query.words.map { word ->
                    val entries = LinkedHashMap<Long, Found>()
                    entriesOf(word.key, word.shown, entries, MAX_WORD_ENTRIES)
                    WordEntries(word.shown, entries.values.map { entry(it, target) })
                }
            }
        return DictionaryAnswer(phrase.values.map { entry(it, target) }, words, attribution)
    }

    private fun entriesOf(
        key: String,
        shown: String,
        into: LinkedHashMap<Long, Found>,
        max: Int,
    ) {
        add(into, rows("SELECT id, word, pos, senses FROM entries WHERE key = ? ORDER BY word <> ?, id LIMIT $max", key, shown), max)
        add(
            into,
            rows(
                "SELECT e.id, e.word, e.pos, e.senses FROM forms f JOIN entries e ON e.id = f.entry_id " +
                    "WHERE f.form = ? ORDER BY e.id LIMIT $max",
                key,
            ),
            max,
        )
    }

    /** What a word of a phrase may stand for: itself, its lemmas and the placeholders of English pronouns. */
    private fun alternatives(key: String): List<String> {
        val lemmas =
            query(
                "SELECT DISTINCT e.key FROM forms f JOIN entries e ON e.id = f.entry_id " +
                    "WHERE f.form = ? AND instr(e.key, ' ') = 0 LIMIT $MAX_LEMMAS",
                key,
            ) { it.getString(0) }
        val all = listOf(key) + lemmas.filter { it != key }
        return if (language == "en") all + placeholders(key) else all
    }

    /** The expressions matching the words, grown word by word, keeping only beginnings some expression has. */
    private fun phraseKeys(query: LookupQuery): List<String> {
        var partials = listOf("")
        for ((i, word) in query.words.withIndex()) {
            val last = i + 1 == query.words.size
            val alternatives = alternatives(word.key)
            val next = mutableListOf<String>()
            for (partial in partials) {
                for (alternative in alternatives) {
                    if (next.size >= MAX_PARTIALS) break
                    val longer = if (partial.isEmpty()) alternative else "$partial $alternative"
                    // "a b " <= tokens < "a b!": the expressions that begin with these words.
                    val sql =
                        if (last) {
                            "SELECT 1 FROM phrases WHERE tokens = ? LIMIT 1"
                        } else {
                            "SELECT 1 FROM phrases WHERE tokens >= ? || ' ' AND tokens < ? || '!' LIMIT 1"
                        }
                    val args = if (last) arrayOf(longer) else arrayOf(longer, longer)
                    if (query(sql, *args) { true }.isNotEmpty()) next += longer
                }
            }
            partials = next
            if (partials.isEmpty()) break
        }
        return partials
    }

    private fun entry(
        found: Found,
        target: String?,
    ): DictionaryEntry {
        val senses =
            runCatching { ApiJson.decodeFromString(ListSerializer(StoredSense.serializer()), found.senses) }
                .getOrDefault(emptyList())
                .take(MAX_SENSES)
                .map { Sense(it.glosses, it.examples) }
        val translations =
            target
                ?.let { lang ->
                    query("SELECT words FROM translations WHERE entry_id = ? AND lang = ?", found.id.toString(), lang) { it.getString(0) }
                        .firstOrNull()
                }?.let { runCatching { ApiJson.decodeFromString(ListSerializer(String.serializer()), it) }.getOrNull() }
                .orEmpty()
        return DictionaryEntry(found.word, found.pos, senses, translations)
    }

    private fun add(
        into: LinkedHashMap<Long, Found>,
        rows: List<Found>,
        max: Int,
    ) {
        for (row in rows) if (into.size < max) into.putIfAbsent(row.id, row)
    }

    private fun rows(
        sql: String,
        vararg args: String,
    ): List<Found> = query(sql, *args) { Found(it.getLong(0), it.getString(1), it.getString(2), it.getString(3)) }

    private fun <T> query(
        sql: String,
        vararg args: String,
        read: (Cursor) -> T,
    ): List<T> =
        db.rawQuery(sql, args).use { cursor ->
            buildList { while (cursor.moveToNext()) add(read(cursor)) }
        }

    override fun close() = db.close()

    companion object {
        /** Opens [file], or null when it is missing, not a dictionary, or of a format this app cannot read. */
        fun open(file: File): LocalDictionary? {
            if (!file.isFile) return null
            var db: SQLiteDatabase? = null
            return try {
                db =
                    SQLiteDatabase.openDatabase(
                        file.path,
                        null,
                        SQLiteDatabase.OPEN_READONLY or SQLiteDatabase.NO_LOCALIZED_COLLATORS,
                        // A damaged file must not be deleted behind the app's back (the default handler does that).
                        { },
                    )
                val meta = mutableMapOf<String, String>()
                db.rawQuery("SELECT key, value FROM meta", null).use { while (it.moveToNext()) meta[it.getString(0)] = it.getString(1) }
                val language = meta["lang"]
                if (meta["format_version"] != FORMAT_VERSION || language == null) {
                    db.close()
                    null
                } else {
                    LocalDictionary(db, language, meta["attribution"].orEmpty())
                }
            } catch (_: RuntimeException) {
                db?.close()
                null
            }
        }

        /** The placeholders Wiktionary uses in expressions, for an English pronoun. */
        private fun placeholders(word: String): List<String> =
            when (word) {
                "my", "your", "his", "its", "our", "their" -> listOf("one's", "someone's")
                "her" -> listOf("one's", "someone's", "someone")
                "me", "you", "him", "us", "them" -> listOf("someone")
                "myself", "yourself", "himself", "herself", "itself", "ourselves", "yourselves", "themselves" -> listOf("oneself")
                else -> emptyList()
            }
    }
}
