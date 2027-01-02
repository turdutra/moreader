package app.moreader.audio

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock

/** Listens for a shake between [start] and [stop]; [onShake] is called on the main thread. */
interface ShakeSensor {
    fun start(onShake: () -> Unit)

    /** The device must stay awake for [ms]: the book has stopped and nothing else holds it. */
    fun stayAwake(ms: Long) {}

    fun stop()

    object None : ShakeSensor {
        override fun start(onShake: () -> Unit) {}

        override fun stop() {}
    }
}

class AccelerometerShake(
    private val context: Context,
) : ShakeSensor {
    private val manager = context.getSystemService(SensorManager::class.java)
    private var listener: SensorEventListener? = null
    private var awake: PowerManager.WakeLock? = null

    override fun start(onShake: () -> Unit) {
        stop()
        val sensor = manager?.getDefaultSensor(Sensor.TYPE_ACCELEROMETER) ?: return
        val detector = ShakeDetector()
        val registered =
            object : SensorEventListener {
                override fun onSensorChanged(event: SensorEvent) {
                    val (x, y, z) = event.values
                    if (detector.sample(x, y, z, SystemClock.elapsedRealtime())) onShake()
                }

                override fun onAccuracyChanged(
                    sensor: Sensor?,
                    accuracy: Int,
                ) {}
            }
        listener = registered
        manager.registerListener(registered, sensor, SensorManager.SENSOR_DELAY_GAME, Handler(Looper.getMainLooper()))
    }

    override fun stayAwake(ms: Long) {
        release()
        awake =
            context
                .getSystemService(PowerManager::class.java)
                ?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "moreader:sleep-timer")
                ?.apply { acquire(ms) }
    }

    private fun release() {
        awake?.takeIf { it.isHeld }?.release()
        awake = null
    }

    override fun stop() {
        listener?.let { manager?.unregisterListener(it) }
        listener = null
        release()
    }
}
