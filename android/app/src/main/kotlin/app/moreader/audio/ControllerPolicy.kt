package app.moreader.audio

/**
 * Who may connect to the playback session (and what they may do). The service is exported so the system can
 * reach it (notification, lock screen, Bluetooth and headset buttons, Android Auto later), which also lets any
 * other installed app try: it could read the title and cover of the book and control playback. So the
 * session accepts the app itself, controllers the platform vouches for, and a short list of system packages;
 * nobody else. Only the app itself and Android Auto may browse the library and choose a book, and even the car only
 * names one: the player only ever plays the book the app loaded (items an outsider supplied would be fetched with the
 * app's HTTP client).
 */
object ControllerPolicy {
    const val ANDROID_AUTO = "com.google.android.projection.gearhead"

    /** Packages the platform's own media UI and button handling run in. */
    val SYSTEM_PACKAGES: Set<String> =
        setOf(
            "android",
            "com.android.systemui",
            "com.android.bluetooth",
            ANDROID_AUTO,
        )

    /**
     * @param trusted `MediaSession.ControllerInfo.isTrusted`: same app, the system, or an app the user gave
     *   notification access or media control (what the system UI's media controls rely on)
     * @param verified `ControllerInfo.isPackageNameVerified`: Android says that the caller is this package. Media3 also lets
     *   in an app that it cannot see ("package visibility"), with the name that app gives itself: such a name is worth nothing.
     */
    fun mayConnect(
        packageName: String,
        ownPackage: String,
        trusted: Boolean,
        verified: Boolean,
    ): Boolean = trusted || (verified && (packageName == ownPackage || packageName in SYSTEM_PACKAGES))

    /** Only the app itself and the car may choose what plays, and only when they are who they say ([mayConnect]). */
    fun mayChangeMedia(
        packageName: String,
        ownPackage: String,
        verified: Boolean,
    ): Boolean = verified && (packageName == ownPackage || packageName == ANDROID_AUTO)
}
