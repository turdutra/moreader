package app.moreader.data.phone

/**
 * How books added from this phone (ADR 0024) share the readers, the player and their tables with the server's books:
 * their item id is **negative** (minus the row id of `phone_books`), and their position, highlights and bookmarks are
 * stored under [SERVER_ID], which no server has. So nothing collides with a server item, sign-out (which wipes by
 * server) leaves them alone, and the stores know not to send anything about them.
 */
object PhoneIds {
    const val SERVER_ID = 0L

    fun isPhone(itemId: Long): Boolean = itemId < 0

    fun itemId(rowId: Long): Long = -rowId

    fun rowId(itemId: Long): Long = -itemId
}
