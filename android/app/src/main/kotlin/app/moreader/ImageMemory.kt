package app.moreader

import android.content.Context
import coil3.memory.MemoryCache

/**
 * The memory the two image loaders may hold decoded bitmaps in. Coil gives every loader its own cache of
 * 25% of the app's heap by default, so the cover loader and the comic page loader together could take half
 * of it. Here the budget is explicit: the pages get [PAGES_PERCENT], the covers [COVERS_PERCENT], together
 * [TOTAL_PERCENT] of the heap class (what is left is for the bitmap being decoded, Compose, Room and the player).
 * A single decoded page is capped on its own (`PageDecode` in `:feature:comic`).
 */
object ImageMemory {
    const val PAGES_PERCENT = 0.15
    const val COVERS_PERCENT = 0.10
    const val TOTAL_PERCENT = PAGES_PERCENT + COVERS_PERCENT

    fun pages(context: Context): MemoryCache = MemoryCache.Builder().maxSizePercent(context, PAGES_PERCENT).build()

    fun covers(context: Context): MemoryCache = MemoryCache.Builder().maxSizePercent(context, COVERS_PERCENT).build()
}
