package app.moreader.data

/**
 * What is in a collection other threads change, at this moment. Not `toList`: that asks for the size first and then, for one, for
 * the only element, which may be gone by then and ends in a NoSuchElementException.
 */
fun <T> Collection<T>.asItIsNow(): List<T> = ArrayList(this)
