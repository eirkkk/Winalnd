package com.winland.server.desktop

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.SystemClock
import android.system.Os
import android.system.StructStat
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

/**
 * Presents Android's fused location to the guest two ways:
 *
 *  - `<files>/winland-gps/state`: key=value snapshot of the latest fix
 *    (also readable with a plain `cat` inside the guest).
 *  - `<files>/winland-gps/nmea.fifo`: a FIFO carrying GPGGA/GPRMC NMEA
 *    sentences at 1 Hz. The engine bind-mounts the directory at
 *    `/run/winland-gps` in the guest, so `gpsd /run/winland-gps/nmea.fifo`
 *    (or any NMEA reader) sees a live GPS receiver. Sentences are marked
 *    void (GGA quality 0, RMC 'V') once the newest fix is older than
 *    [STALE_MS]; the writer thread reopens the FIFO whenever the reader
 *    goes away.
 *
 * Nothing is published without a location permission grant: [start]
 * re-checks at registration time and stays silent when denied, in which
 * case the Activity is responsible for asking at runtime.
 */
object WinlandGpsBridge {
    private const val STALE_MS = 120_000L

    private var worker: HandlerThread? = null
    private var handler: Handler? = null
    private var manager: LocationManager? = null
    private var listener: LocationListener? = null
    private var writer: Thread? = null
    @Volatile private var running = false
    @Volatile private var latest: Location? = null
    @Volatile private var satellitesInFix = 0
    private var fifo: File? = null
    private var stateFile: File? = null

    @Synchronized
    fun start(context: Context) {
        if (listener != null) return
        val base = File(context.filesDir, "winland-gps")
        base.mkdirs()
        makeReadable(base)
        stateFile = File(base, "state")
        val fifoFile = File(base, "nmea.fifo")
        fifo = fifoFile
        ensureFifo(fifoFile)

        val lm = context.getSystemService(LocationManager::class.java) ?: return
        manager = lm
        val thread = HandlerThread("winland-gps").apply { start() }
        worker = thread
        val h = Handler(thread.looper)
        handler = h

        val next = LocationListener { location ->
            latest = location
            location.extras?.getInt("satellites")?.let { satellitesInFix = it }
            runCatching { writeState(location) }
        }
        listener = next

        var registered = false
        for (provider in listOf(LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER, LocationManager.PASSIVE_PROVIDER)) {
            try {
                val has = hasPermission(context)
                if (!has) continue
                lm.requestLocationUpdates(provider, 1_000L, 0f, next, thread.looper)
                registered = true
                lm.getLastKnownLocation(provider)?.let { seed ->
                    latest = seed
                    runCatching { writeState(seed) }
                }
                break
            } catch (_: SecurityException) {
                // Permission revoked between check and register; stay silent.
            } catch (_: IllegalArgumentException) {
                // Provider missing on this device; try the next one.
            }
        }
        if (!registered && !hasPermission(context)) {
            // No listener will ever fire; leave the writer off so the guest
            // sees an honest, empty feed rather than fabricated fixes.
            return
        }

        running = true
        val t = Thread { writerLoop() }.apply { isDaemon = true; name = "winland-gps-nmea" }
        writer = t
        t.start()
    }

    @Synchronized
    fun stop(context: Context) {
        running = false
        val lm = manager
        val l = listener
        if (lm != null && l != null) runCatching { lm.removeUpdates(l) }
        listener = null
        manager = null
        handler = null
        worker?.quitSafely()
        worker = null
        writer = null
        latest = null
        fifo = null
        stateFile = null
    }

    fun hasPermission(context: Context): Boolean =
        context.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED ||
            context.checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION) == PackageManager.PERMISSION_GRANTED

    private fun ensureFifo(file: File) {
        if (file.exists()) {
            runCatching {
                val st: StructStat = Os.stat(file.absolutePath)
                if (!android.system.OsConstants.S_ISFIFO(st.st_mode)) {
                    file.delete()
                    Os.mkfifo(file.absolutePath, 0x1B0) // 0660
                }
            }
            return
        }
        runCatching { Os.mkfifo(file.absolutePath, 0x1B0) }
            .recoverCatching {
                ProcessBuilder("/system/bin/mkfifo", "0660", file.absolutePath).start().waitFor()
            }
        runCatching { Os.chmod(file.absolutePath, 0x1B0) }
        makeReadable(file)
    }

    private fun writeState(location: Location) {
        val f = stateFile ?: return
        f.writeText(
            buildString {
                appendLine("provider=${location.provider ?: "unknown"}")
                appendLine("latitude=${location.latitude}")
                appendLine("longitude=${location.longitude}")
                appendLine("altitude_m=${if (location.hasAltitude()) location.altitude else ""}")
                appendLine("speed_mps=${if (location.hasSpeed()) location.speed else ""}")
                appendLine("bearing_deg=${if (location.hasBearing()) location.bearing else ""}")
                appendLine("accuracy_m=${location.accuracy}")
                appendLine("satellites_in_fix=$satellitesInFix")
                appendLine("time_epoch_ms=${location.time}")
                appendLine("elapsed_ms=${SystemClock.elapsedRealtime()}")
            }
        )
        f.setReadable(true, false)
    }

    private fun writerLoop() {
        val file = fifo ?: return
        while (running) {
            var out: FileOutputStream? = null
            try {
                // Blocks until a guest reader (gpsd, cat, ...) opens the FIFO.
                out = FileOutputStream(file)
                while (running) {
                    val loc = latest
                    val fresh = loc != null && SystemClock.elapsedRealtime() - loc.elapsedRealtimeNanos / 1_000_000L < STALE_MS
                    val sentences = if (loc != null && fresh) {
                        listOf(gga(loc, 1), rmc(loc, true))
                    } else {
                        listOf(gga(loc, 0), rmc(loc, false))
                    }
                    for (s in sentences) out.write(s.toByteArray(Charsets.US_ASCII))
                    out.flush()
                    Thread.sleep(1_000L)
                }
            } catch (_: IOException) {
                // Reader went away (or FIFO not readable yet); reopen shortly.
            } catch (_: InterruptedException) {
                break
            } finally {
                runCatching { out?.close() }
            }
            if (!running) break
            Thread.sleep(250L)
        }
    }

    private fun gga(loc: Location?, quality: Int): String {
        val now = Date()
        val time = utcTime(now)
        if (loc == null) return sentence("GPGGA,$time,,,,,$quality,00,,,,,,")
        val alt = if (loc.hasAltitude()) String.format(Locale.US, "%.1f", loc.altitude) else ""
        return sentence(
            "GPGGA,$time,${latField(loc.latitude)},${latHemi(loc.latitude)}," +
                "${lonField(loc.longitude)},${lonHemi(loc.longitude)},$quality," +
                "${"%02d".format(satellitesInFix)},${"%.1f".format(loc.accuracy)},$alt,M,0.0,M,,"
        )
    }

    private fun rmc(loc: Location?, valid: Boolean): String {
        val now = Date()
        val time = utcTime(now)
        val date = utcFormat("ddMMyy").format(now)
        if (loc == null) return sentence("GPRMC,$time,V,,,,,,,,$date,,")
        val status = if (valid) "A" else "V"
        val speedKn = if (loc.hasSpeed()) String.format(Locale.US, "%.2f", loc.speed * 1.94384) else ""
        val course = if (loc.hasBearing()) String.format(Locale.US, "%.2f", loc.bearing) else ""
        return sentence(
            "GPRMC,$time,$status,${latField(loc.latitude)},${latHemi(loc.latitude)}," +
                "${lonField(loc.longitude)},${lonHemi(loc.longitude)},$speedKn,$course,$date,,"
        )
    }

    private fun sentence(body: String): String {
        var cs = 0
        for (c in body) cs = cs xor c.code
        return "\$$body*${"%02X".format(cs)}\r\n"
    }

    private fun latField(lat: Double): String {
        val a = kotlin.math.abs(lat)
        val deg = a.toInt()
        val min = (a - deg) * 60.0
        return String.format(Locale.US, "%02d%08.4f", deg, min)
    }

    private fun lonField(lon: Double): String {
        val a = kotlin.math.abs(lon)
        val deg = a.toInt()
        val min = (a - deg) * 60.0
        return String.format(Locale.US, "%03d%08.4f", deg, min)
    }

    private fun latHemi(lat: Double) = if (lat >= 0) "N" else "S"
    private fun lonHemi(lon: Double) = if (lon >= 0) "E" else "W"

    private fun utcTime(date: Date): String = utcFormat("HHmmss.SSS").format(date)
    private fun utcFormat(pattern: String): SimpleDateFormat =
        SimpleDateFormat(pattern, Locale.US).apply { timeZone = TimeZone.getTimeZone("UTC") }

    private fun makeReadable(file: File) {
        file.walkTopDown().forEach { f ->
            f.setReadable(true, false)
            if (f.isDirectory) f.setExecutable(true, false)
        }
    }
}
