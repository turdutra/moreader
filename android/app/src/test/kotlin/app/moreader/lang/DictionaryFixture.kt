package app.moreader.lang

import android.database.sqlite.SQLiteDatabase
import java.io.File

/** A tiny dictionary file with the schema the server builds (ADR 0020, the `dictionary` crate). */
object DictionaryFixture {
    private val SCHEMA =
        listOf(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID",
            "CREATE TABLE entries (id INTEGER PRIMARY KEY, word TEXT NOT NULL, key TEXT NOT NULL, pos TEXT NOT NULL, senses TEXT NOT NULL)",
            "CREATE INDEX entries_key ON entries (key)",
            "CREATE TABLE forms (form TEXT NOT NULL, entry_id INTEGER NOT NULL, PRIMARY KEY (form, entry_id)) WITHOUT ROWID",
            "CREATE TABLE phrases (tokens TEXT NOT NULL, entry_id INTEGER NOT NULL, PRIMARY KEY (tokens, entry_id)) WITHOUT ROWID",
            "CREATE TABLE translations (entry_id INTEGER NOT NULL, lang TEXT NOT NULL, words TEXT NOT NULL, " +
                "PRIMARY KEY (entry_id, lang)) WITHOUT ROWID",
        )

    fun build(
        file: File,
        language: String = "en",
        formatVersion: String = "1",
    ): File {
        file.delete()
        val db = SQLiteDatabase.openOrCreateDatabase(file, null)
        SCHEMA.forEach(db::execSQL)
        for ((key, value) in mapOf("format_version" to formatVersion, "lang" to language, "attribution" to "Wiktionary, CC BY-SA 4.0")) {
            db.execSQL("INSERT INTO meta VALUES (?, ?)", arrayOf(key, value))
        }

        fun entry(
            id: Int,
            word: String,
            pos: String,
            gloss: String,
            forms: List<String> = emptyList(),
            portuguese: List<String> = emptyList(),
        ) {
            val key = word.lowercase()
            db.execSQL(
                "INSERT INTO entries VALUES (?, ?, ?, ?, ?)",
                arrayOf<Any>(id, word, key, pos, """[{"g":["$gloss"],"x":["An example of $key."]}]"""),
            )
            if (' ' in key) db.execSQL("INSERT INTO phrases VALUES (?, ?)", arrayOf<Any>(key, id))
            forms.forEach { db.execSQL("INSERT INTO forms VALUES (?, ?)", arrayOf<Any>(it, id)) }
            if (portuguese.isNotEmpty()) {
                val words = portuguese.joinToString(",") { "\"$it\"" }
                db.execSQL("INSERT INTO translations VALUES (?, 'pt', ?)", arrayOf<Any>(id, "[$words]"))
            }
        }
        entry(1, "kick", "verb", "To strike with the foot.", listOf("kicked", "kicks", "kicking"), listOf("chutar"))
        entry(2, "bucket", "noun", "A container.", listOf("buckets"), listOf("balde"))
        entry(3, "kick the bucket", "verb", "To die.", listOf("kicked the bucket"), listOf("bater as botas"))
        entry(4, "pull someone's leg", "verb", "To tease someone.")
        entry(5, "pull", "verb", "To draw towards oneself.", listOf("pulled"))
        entry(6, "leg", "noun", "A limb.")
        entry(7, "Kick", "name", "A surname.")
        entry(8, "figure out", "verb", "To solve.", listOf("figured out"))
        entry(9, "figure", "verb", "To reckon.", listOf("figured"))
        entry(10, "out", "adv", "Away.")
        db.close()
        return file
    }
}
