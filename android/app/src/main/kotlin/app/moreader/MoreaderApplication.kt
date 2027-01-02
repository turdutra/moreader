package app.moreader

import android.app.Application
import android.content.ComponentCallbacks2
import android.content.res.Configuration
import android.os.Build
import android.os.Process
import app.moreader.crash.CrashLog
import app.moreader.data.net.forImages
import app.moreader.i18n.AppLocales
import app.moreader.marks.mark
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader

/** Open for the tests' application (TestApplications.kt). */
open class MoreaderApplication :
    Application(),
    SingletonImageLoader.Factory {
    lateinit var container: AppContainer
        private set

    /**
     * The process of `androidx.pdf` that parses a PDF (ADR 0039, 9) has no files, no network and nothing of the app:
     * Android still makes this object there, and it must do nothing.
     */
    protected open fun isolated(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && Process.isIsolated()

    override fun onCreate() {
        super.onCreate()
        if (isolated()) return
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
        if (isolated()) return
        AppLocales.apply(this)
    }

    // The image loaders listen for this themselves.
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (!isolated() && level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) container.pictureCache.clear()
    }

    /** Covers load through the app's one HTTP client: bearer token, cleartext guard, no redirects. */
    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader
            .Builder(context)
            .components { add(imagesFrom { container.httpClient.forImages() }) }
            .memoryCache(ImageMemory.covers(context))
            .build()
}
