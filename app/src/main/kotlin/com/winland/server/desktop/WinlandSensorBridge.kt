package com.winland.server.desktop

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Handler
import android.os.HandlerThread
import java.io.File
import kotlin.math.roundToLong

/**
 * Presents Android's hardware sensors to the guest as an IIO sysfs tree.
 *
 * Stock Android kernels route accel/gyro/... through the SensorManager HAL,
 * not kernel IIO, so the guest `/sys/bus/iio/devices` (bound over by the
 * engine, see `session_binds`) would otherwise only carry PMIC thermals.
 * This bridge registers a listener per present sensor and keeps one
 * `iio:deviceN` directory per sensor in sync:
 *
 *   name                     e.g. "winland-accelerometer"
 *   in_<chan>_<axis>_raw     integer micro-units (see *_scale)
 *   in_<chan>_<axis>_scale   decimal scaling to SI units
 *   in_<chan>_sampling_frequency  requested rate in Hz
 *
 * 3-axis sensors write x/y/z raw channels; single-value sensors write
 * `<chan>_raw`/`_scale` plus a float `<chan>_input`. Guest tools such as
 * libiio's `iio_info` read the raw*scale pairs; simple `cat` readers use
 * the *_input files. Only sensors the device actually has are exposed.
 */
object WinlandSensorBridge {
    private var thread: HandlerThread? = null
    private var handler: Handler? = null
    private var manager: SensorManager? = null
    private var listener: SensorEventListener? = null
    private var baseDir: File? = null

    private class Device(
        val dir: File,
        val channel: String,
        val axes: List<String>,
        val scale: String,
        val multiplier: Double,
        val delay: Int,
    )

    private val bindings = mutableListOf<Pair<Sensor, Device>>()

    @Synchronized
    fun start(context: Context) {
        if (listener != null) return
        val base = File(context.filesDir, "winland-iio")
        baseDir = base
        val sm = context.getSystemService(SensorManager::class.java) ?: return
        manager = sm
        val worker = HandlerThread("winland-sensors").apply { start() }
        thread = worker
        val h = Handler(worker.looper)
        handler = h

        val specs = listOf(
            Spec(Sensor.TYPE_ACCELEROMETER, "winland-accelerometer", "accel", listOf("x", "y", "z"), "0.000001", 1e6, SensorManager.SENSOR_DELAY_GAME, 50),
            Spec(Sensor.TYPE_GYROSCOPE, "winland-gyroscope", "gyro", listOf("x", "y", "z"), "0.000001", 1e6, SensorManager.SENSOR_DELAY_GAME, 50),
            Spec(Sensor.TYPE_MAGNETIC_FIELD, "winland-magnetometer", "magn", listOf("x", "y", "z"), "0.001000", 1e3, SensorManager.SENSOR_DELAY_UI, 5),
            Spec(Sensor.TYPE_GRAVITY, "winland-gravity", "gravity", listOf("x", "y", "z"), "0.000001", 1e6, SensorManager.SENSOR_DELAY_GAME, 50),
            Spec(Sensor.TYPE_LINEAR_ACCELERATION, "winland-linear-accelerometer", "accel", listOf("x", "y", "z"), "0.000001", 1e6, SensorManager.SENSOR_DELAY_GAME, 50),
            Spec(Sensor.TYPE_LIGHT, "winland-light", "illuminance", emptyList(), "0.001000", 1e3, SensorManager.SENSOR_DELAY_NORMAL, 5),
            Spec(Sensor.TYPE_PRESSURE, "winland-pressure", "pressure", emptyList(), "0.001000", 1e3, SensorManager.SENSOR_DELAY_NORMAL, 1),
            Spec(Sensor.TYPE_PROXIMITY, "winland-proximity", "proximity", emptyList(), "1.000000", 1.0, SensorManager.SENSOR_DELAY_NORMAL, 5),
            Spec(Sensor.TYPE_RELATIVE_HUMIDITY, "winland-humidity", "humidityrelative", emptyList(), "0.001000", 1e3, SensorManager.SENSOR_DELAY_NORMAL, 1),
            Spec(Sensor.TYPE_AMBIENT_TEMPERATURE, "winland-temperature", "temp", emptyList(), "0.001000", 1e3, SensorManager.SENSOR_DELAY_NORMAL, 1),
        )

        var index = 0
        for (spec in specs) {
            val sensor = sm.getDefaultSensor(spec.type) ?: continue
            val dir = File(base, "iio:device$index")
            index++
            dir.mkdirs()
            val device = Device(dir, spec.channel, spec.axes, spec.scale, spec.multiplier, spec.delay)
            write(dir, "name", spec.name)
            if (spec.axes.isEmpty()) {
                write(dir, "in_${spec.channel}_raw", "0")
                write(dir, "in_${spec.channel}_scale", spec.scale)
                write(dir, "in_${spec.channel}_input", "0")
            } else {
                for (axis in spec.axes) {
                    write(dir, "in_${spec.channel}_${axis}_raw", "0")
                    write(dir, "in_${spec.channel}_${axis}_scale", spec.scale)
                }
            }
            write(dir, "in_${spec.channel}_sampling_frequency", spec.rateHz.toString())
            bindings.add(sensor to device)
        }
        makeReadable(base)
        if (bindings.isEmpty()) return

        val next = object : SensorEventListener {
            override fun onSensorChanged(event: SensorEvent) {
                val device = bindings.firstOrNull { it.first == event.sensor }?.second ?: return
                runCatching { publish(device, event.values) }
            }

            override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) = Unit
        }
        listener = next
        for ((sensor, device) in bindings) {
            h.post { runCatching { sm.registerListener(next, sensor, device.delay, h) } }
        }
    }

    @Synchronized
    fun stop(context: Context) {
        val sm = manager
        val l = listener
        if (sm != null && l != null) {
            for ((sensor, _) in bindings) runCatching { sm.unregisterListener(l, sensor) }
        }
        bindings.clear()
        listener = null
        manager = null
        handler = null
        thread?.quitSafely()
        thread = null
        baseDir = null
    }

    private data class Spec(
        val type: Int,
        val name: String,
        val channel: String,
        val axes: List<String>,
        val scale: String,
        val multiplier: Double,
        val delay: Int,
        val rateHz: Int,
    )

    private fun publish(device: Device, values: FloatArray) {
        if (device.axes.isEmpty()) {
            val v = values.firstOrNull() ?: return
            write(device.dir, "in_${device.channel}_raw", (v * device.multiplier).roundToLong().toString())
            write(device.dir, "in_${device.channel}_input", v.toString())
            return
        }
        device.axes.forEachIndexed { i, axis ->
            val v = values.getOrNull(i) ?: return@forEachIndexed
            write(device.dir, "in_${device.channel}_${axis}_raw", (v * device.multiplier).roundToLong().toString())
        }
    }

    /** upowerd-style readers run as unprivileged guest users; keep the tree world-readable. */
    private fun makeReadable(base: File) {
        base.walkTopDown().forEach { file ->
            file.setReadable(true, false)
            if (file.isDirectory) file.setExecutable(true, false)
        }
    }

    private fun write(dir: File, name: String, value: String) {
        val file = File(dir, name)
        file.writeText(value)
        file.setReadable(true, false)
    }
}
