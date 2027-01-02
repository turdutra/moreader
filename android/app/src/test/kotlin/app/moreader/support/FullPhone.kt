package app.moreader.support

import app.moreader.data.db.MoreaderDatabase

/** From here on SQLite says "database or disk is full" to whatever needs more room than the database has. */
fun MoreaderDatabase.fillUp() {
    val sqlite = openHelper.writableDatabase
    val pages = sqlite.query("PRAGMA page_count").use {
        it.moveToFirst()
        it.getLong(0)
    }
    sqlite.query("PRAGMA max_page_count = $pages").use { it.moveToFirst() }
}
