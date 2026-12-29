package app.moreader.data.net

import android.content.Context
import android.net.ConnectivityManager
import android.os.PowerManager

/** Data saver is on (also when this app is excepted from it) or battery saver is: nothing is fetched that nobody asked for. */
fun Context.savesDataOrPower(): Boolean {
    val data = getSystemService(ConnectivityManager::class.java)?.restrictBackgroundStatus
    return data != ConnectivityManager.RESTRICT_BACKGROUND_STATUS_DISABLED ||
        getSystemService(PowerManager::class.java)?.isPowerSaveMode != false
}
