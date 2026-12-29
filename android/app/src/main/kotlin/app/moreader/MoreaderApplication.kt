package app.moreader

import android.app.Application
import android.content.ComponentCallbacks2
import android.content.res.Configuration
import app.moreader.crash.CrashLog
import app.moreader.i18n.AppLocales
import app.moreader.marks.mark
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.network.okhttp.OkHttpNetworkFetcherFactory

/** Open for the tests' application (TestApplications.kt). */
open class MoreaderApplication :
    Application(),
    SingletonImageLoader.Factory {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        mark { "app.create" }
        // First, so that a crash while the app starts is written too.
        val crashes = CrashLog(this).also { it.install() }
        // Before anything reads a string: notifications and background work use this context.
        AppLocales.apply(this)
        container = AppContainer(this, crashes)
        mark { "app.created" }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        AppLocales.apply(this)
    }

    // The image loaders listen for this themselves.
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) container.pictureCache.clear()
    }

    /** Covers load through the app's one HTTP client: bearer token, cleartext guard, no redirects. */
    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader
            .Builder(context)
            .components { add(OkHttpNetworkFetcherFactory(callFactory = { container.httpClient })) }
            .memoryCache(ImageMemory.covers(context))
            .build()
}
