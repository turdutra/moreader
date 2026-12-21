package app.moreader.data.repo

import androidx.sqlite.db.SimpleSQLiteQuery
import app.moreader.data.db.EXCLUDED_WORKS_SQL
import app.moreader.data.model.ItemKind
import java.util.Locale

/** The offline version of `GET /works`: same filters, same order (title), applied to the cache. */
internal object WorkQueries {
    fun page(
        serverId: Long,
        query: String?,
        kind: ItemKind?,
        limit: Int,
        offset: Int,
        includeHidden: Boolean = true,
    ): SimpleSQLiteQuery {
        val args = mutableListOf<Any>(serverId)
        val sql = StringBuilder("SELECT * FROM works WHERE serverId = ?")
        // Every word must appear. instr() instead of LIKE: no wildcard characters to escape.
        query.orEmpty().lowercase(Locale.ROOT).split(Regex("\\s+")).filter { it.isNotEmpty() }.forEach {
            sql.append(" AND instr(searchText, ?) > 0")
            args += it
        }
        if (kind != null && kind != ItemKind.Unknown) {
            sql.append(" AND instr(kinds, ?) > 0")
            args += ",${kind.wire},"
        }
        if (!includeHidden) {
            sql.append(" AND id NOT IN (SELECT workId FROM hidden_works WHERE serverId = ? AND deleted = 0)")
            args += serverId
            sql.append(" AND id NOT IN (").append(EXCLUDED_WORKS_SQL.replace(":serverId", "?")).append(')')
            repeat(EXCLUDED_WORKS_SQL.split(":serverId").size - 1) { args += serverId }
        }
        sql.append(" ORDER BY sortTitle, id LIMIT ? OFFSET ?")
        args += limit
        args += offset
        return SimpleSQLiteQuery(sql.toString(), args.toTypedArray())
    }
}
