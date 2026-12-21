package app.moreader.ui.identify

import coil3.ImageLoader

/**
 * Drops the images cached for these addresses, in memory and on disk. A cover keeps its address when it changes, and
 * the loader does not ask the server again, so without this the old picture would stay.
 */
fun ImageLoader.forget(urls: List<String>) {
    for (url in urls) {
        diskCache?.remove(url)
        memoryCache?.let { cache -> cache.keys.filter { it.key == url }.forEach(cache::remove) }
    }
}
