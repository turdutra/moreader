package app.moreader.support

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import app.moreader.data.db.MoreaderDatabase
import java.util.concurrent.CopyOnWriteArrayList

/** An in-memory database that remembers the statements it ran. */
class CountedDatabase {
    private val statements = CopyOnWriteArrayList<String>()

    val db: MoreaderDatabase =
        Room
            .inMemoryDatabaseBuilder(ApplicationProvider.getApplicationContext<Context>(), MoreaderDatabase::class.java)
            .setQueryCallback({ sql, _ -> statements += sql }, Runnable::run)
            .build()

    /** The statements [block] ran that read or write [table]. */
    suspend fun during(
        table: String,
        block: suspend () -> Unit,
    ): List<String> {
        statements.clear()
        block()
        return statements.filter { Regex("\\b$table\\b").containsMatchIn(it) && "room_table" !in it }
    }
}
