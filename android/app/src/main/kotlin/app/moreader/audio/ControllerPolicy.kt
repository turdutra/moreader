package app.moreader.audio

/**
 * Who may connect to the playback session (and what they may do). The service is exported so the system can
 * reach it (notification, lock screen, Bluetooth and headset buttons, Android Auto later), which also lets any
 * other installed app try: it could read the title and cover of the book and control playback. So the
 * session accepts the app itself, controllers the platform vouches for, and a short list of system packages;
 * nobody else. And nobody but the app itself may put media items into the player: the player only ever plays
 * the book the app loaded (items an outsider supplied would be fetched with the app's HTTP client).
 */
object ControllerPolicy {
    /** Packages the platform's own media UI and button handling run in. */
    val SYSTEM_PACKAGES: Set<String> =
        setOf(
            "android",
            "com.android.systemui",
            "com.android.bluetooth",
            "com.google.android.projection.gearhead", // Android Auto: not declared yet, ready for it
        )

    /**
     * @param trusted `MediaSession.ControllerInfo.isTrusted`: same app, the system, or an app the user gave
     *   notification access or media control (what the system UI's media controls rely on)
     */
    fun mayConnect(
        packageName: String,
        ownPackage: String,
        trusted: Boolean,
    ): Boolean = trusted || packageName == ownPackage || packageName in SYSTEM_PACKAGES

    /** Only the app itself may replace or add what is playing. */
    fun mayChangeMedia(
        packageName: String,
        ownPackage: String,
    ): Boolean = packageName == ownPackage
}
