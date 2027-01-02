package org.khana.reader

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Handler
import android.os.Looper
import kotlin.math.abs
import kotlin.math.sqrt

/**
 * A shake of the phone while the sleep timer fades the voice out: the same time starts again. The motion sensor is listened to only
 * in those twenty seconds, and only with the switch in the settings on; at this pace Android asks for no permission. Nothing of what
 * it says is kept.
 */
internal class Shake(private val onShake: () -> Unit) : SensorEventListener {
    private var manager: SensorManager? = null
    private val felt = Motion()

    fun listen(context: Context) {
        if (manager != null) return
        val m = context.getSystemService(SensorManager::class.java) ?: return
        val sensor = m.getDefaultSensor(Sensor.TYPE_ACCELEROMETER) ?: return
        felt.forget()
        if (m.registerListener(this, sensor, SensorManager.SENSOR_DELAY_GAME, Handler(Looper.getMainLooper()))) manager = m
    }

    fun stop() {
        manager?.unregisterListener(this)
        manager = null
    }

    override fun onSensorChanged(e: SensorEvent) {
        if (manager != null && felt.shaken(e.values[0], e.values[1], e.values[2], e.timestamp / 1_000_000)) onShake()
    }

    override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) { }

    /** Three strong jerks within a second are a shake; one (the phone put down, a step) is not. */
    class Motion {
        private val jerks = LongArray(JERKS)
        private var count = 0
        private var still = true

        fun forget() {
            count = 0
            still = true
        }

        /** x, y, z in m/s², at ms. */
        fun shaken(x: Float, y: Float, z: Float, ms: Long): Boolean {
            val beyondRest = abs(sqrt(x * x + y * y + z * z) - SensorManager.GRAVITY_EARTH)
            // (one long push is one jerk: between two of them the phone comes to rest, as a shaken hand turns back)
            if (beyondRest < STRONG) {
                still = true
                return false
            }
            if (!still || (count > 0 && ms - jerks[count - 1] < APART_MS)) return false
            still = false
            if (count == JERKS) {
                jerks.copyInto(jerks, 0, 1)
                count--
            }
            jerks[count++] = ms
            if (count < JERKS || ms - jerks[0] > WITHIN_MS) return false
            forget()
            return true
        }

        private companion object {
            const val STRONG = 5.5f
            const val JERKS = 3
            const val APART_MS = 60L
            const val WITHIN_MS = 1000L
        }
    }
}
