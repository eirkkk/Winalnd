package com.winland.server.engine

import android.content.Context
import android.util.Log
import com.winland.server.ExecutionModeManager
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.zip.GZIPInputStream

/**
 * Hardware video decoding for the guest (VA-API over MediaCodec), ported from
 * Portal's `src/android/backend/video_decode.rs`.
 *
 * The SoC's decoder nodes are SELinux-gated, so an app cannot drive the
 * hardware decoder directly; MediaCodec is the only path. The vendored
 * `termux-va` daemon ([DAEMON_LIB], built from `native/anland/termux-va` into
 * `nativeLibraryDir`) runs in the app context and decodes for guest clients
 * over a Unix socket, handing frames back through a shared-memory slot pool.
 * On the guest side, VA-API clients (FFmpeg, mpv, Firefox's RDD process) load
 * the `termuxva` driver from the VA layer bound over
 * [GUEST_LAYER_DIR], which the session script advertises through
 * `LIBVA_DRIVER_NAME`/`TERMUX_VA_SOCKET`.
 *
 * The driver is a pinned release asset: every byte is checked (size plus the
 * SHA-256 of the compressed file) and any mismatch fails closed, so a
 * corrupted or truncated download is never loaded. Without it `vaInitialize`
 * fails at once and clients decode in software — the desktop keeps working.
 *
 * Everything here is best-effort and backgrounded: it must never delay or
 * break the session.
 */
class VideoDecodeBridge(private val context: Context) {

    private companion object {
        const val TAG = "VideoDecode"

        /** Daemon binary, built from `native/anland/termux-va` (a lib*.so so
         *  Android extracts it somewhere an app may exec from). */
        const val DAEMON_LIB = "libwinland_va_daemon.so"
        const val DRIVER_FILE = "termuxva_drv_video.so"

        /** Pinned VA layer release (Portal's `va-layer-r1-20261105`). */
        const val LAYER_VERSION = "r1-20261105"
        const val LAYER_URL =
            "https://github.com/Retrorerr/Portal/releases/download/va-layer-r1-20261105/termuxva_drv_video.so.gz"
        const val LAYER_COMPRESSED_BYTES = 3_009_595L
        const val LAYER_SHA256 =
            "0a4d6fe0b4d1b525182ffbc0de64098018c1f00160c70e18b93ed4ca7399f7cc"
        const val LAYER_MAX_BYTES = 64L * 1024 * 1024
        const val LAYER_MARKER = "va-layer.complete"

        /** Guest directory the layer is bound over (LIBVA_DRIVERS_PATH). */
        const val GUEST_LAYER_DIR = "/usr/local/lib/portal/va"

        /** Guest path of the daemon socket; the host side is files/tmp/termux-va. */
        const val GUEST_SOCKET = "/tmp/termux-va/termux-va.sock"
    }

    @Volatile
    private var supervisor: Thread? = null

    @Volatile
    private var running = false

    private var process: Process? = null

    private fun layerDir() = File(context.filesDir, "va-layer")

    private fun markerFile() = File(context.filesDir, LAYER_MARKER)

    /**
     * Host directory the guest sees as `/tmp/termux-va`. proot binds
     * `files/tmp` over the guest's `/tmp`; the chroot path uses the rootfs's
     * own directory, exactly like Portal's `<rootfs>/tmp/termux-va`.
     */
    private fun hostSocketDir(rootfsDir: File): File =
        if (ExecutionModeManager.isProot(context)) File(context.filesDir, "tmp/termux-va")
        else File(rootfsDir, "tmp/termux-va")

    /** Hardware decoding is wanted unless `files/hw-video-decode` says `off`. */
    private fun wanted(): Boolean {
        if (!File("/dev/kgsl-3d0").exists()) return false
        val flag = File(context.filesDir, "hw-video-decode")
        return runCatching { !(flag.isFile && flag.readText().trim() == "off") }.getOrDefault(true)
    }

    private fun markerLine() = "$LAYER_VERSION $LAYER_SHA256"

    private fun layerInstalled(): Boolean =
        markerFile().isFile &&
            markerFile().readText().trim() == markerLine() &&
            File(layerDir(), DRIVER_FILE).isFile

    /**
     * Installs the pinned driver when missing and keeps the decode daemon
     * running. Never blocks the caller and never throws.
     */
    fun start(rootfsDir: File) {
        if (!wanted()) {
            Log.i(TAG, "hardware video decoding not wanted; skipping")
            return
        }
        if (running) return
        running = true
        supervisor = Thread({
            if (!layerInstalled() && !installLayer()) {
                // The daemon without its driver is useless; retry next launch.
                running = false
                return@Thread
            }
            supervise(rootfsDir)
        }, "winland-va").apply {
            isDaemon = true
            start()
        }
    }

    fun stop() {
        running = false
        runCatching { process?.destroy() }
        process = null
        supervisor?.interrupt()
        supervisor = null
    }

    /**
     * Restarts the daemon whenever it exits. It serves any number of sessions
     * and holds no codec while idle, so it lives as long as the service.
     */
    private fun supervise(rootfsDir: File) {
        val socketDir = hostSocketDir(rootfsDir)
        socketDir.mkdirs()
        // The guest user (uid 1000 in proot) must be able to connect to the
        // socket directory; proot maps all guest clients onto the app uid, so
        // widening the mode here does not expose it to other apps.
        runCatching { socketDir.setExecutable(true, false) }
        runCatching { socketDir.setWritable(true, false) }
        runCatching { socketDir.setReadable(true, false) }

        val binary = File(context.applicationInfo.nativeLibraryDir, DAEMON_LIB)
        if (!binary.isFile) {
            Log.w(TAG, "$DAEMON_LIB missing; hardware video decoding unavailable")
            return
        }
        Log.i(
            TAG,
            "VA layer ready ($LAYER_VERSION); daemon socket=${socketDir.absolutePath} " +
                "guest=$GUEST_SOCKET"
        )

        var backoffMs = 1_000L
        while (running) {
            val startedAt = System.currentTimeMillis()
            try {
                // ByteBuffer output (TERMUX_VA_OUTPUT=buffer): the
                // ImageReader surface pool fails GraphicBuffer allocation
                // on this KGSL gralloc for every resolution, starving
                // vaSyncSurface; buffer output needs no GraphicBuffers.
                val proc = ProcessBuilder(binary.absolutePath, "--sock", socketDir.absolutePath)
                    .also { it.environment()["TERMUX_VA_OUTPUT"] = "buffer" }
                    .redirectErrorStream(true)
                    .start()
                process = proc
                // Drain the daemon log into logcat: the only record of a
                // decoder stall after the fact.
                proc.inputStream.bufferedReader().useLines { lines ->
                    lines.forEach { line -> if (running) Log.i(TAG, "daemon: $line") }
                }
                proc.waitFor()
                if (running) Log.w(TAG, "daemon exited: ${proc.exitValue()}")
            } catch (t: Throwable) {
                if (running) Log.e(TAG, "daemon failed to start", t)
            }
            process = null
            if (!running) break
            if (System.currentTimeMillis() - startedAt > 60_000) backoffMs = 1_000L
            try {
                Thread.sleep(backoffMs)
            } catch (_: InterruptedException) {
                break
            }
            backoffMs = (backoffMs * 2).coerceAtMost(30_000L)
        }
        Log.i(TAG, "daemon supervisor stopped")
    }

    /** Download, verify (size and SHA-256), decompress and install. */
    private fun installLayer(): Boolean {
        var attempt = 0
        while (attempt < 3) {
            attempt++
            try {
                installOnce()
                Log.i(TAG, "VA layer $LAYER_VERSION installed")
                return true
            } catch (t: Throwable) {
                Log.w(TAG, "VA layer attempt $attempt/3 failed: ${t.message}")
                if (attempt < 3) {
                    try {
                        Thread.sleep(5_000L * attempt)
                    } catch (_: InterruptedException) {
                        return false
                    }
                }
            }
        }
        return false
    }

    private fun installOnce() {
        val connection = (URL(LAYER_URL).openConnection() as HttpURLConnection).apply {
            connectTimeout = 30_000
            readTimeout = 60_000
            instanceFollowRedirects = true
        }
        try {
            val code = connection.responseCode
            if (code !in 200..299) throw IllegalStateException("HTTP $code")

            val compressed = connection.inputStream.use { it.readBytes() }
            if (compressed.size.toLong() != LAYER_COMPRESSED_BYTES) {
                throw IllegalStateException(
                    "size mismatch: got ${compressed.size}, expected $LAYER_COMPRESSED_BYTES"
                )
            }
            val digest = MessageDigest.getInstance("SHA-256")
                .digest(compressed)
                .joinToString("") { "%02x".format(it) }
            if (digest != LAYER_SHA256) throw IllegalStateException("SHA-256 mismatch: got $digest")

            val dir = layerDir().apply { mkdirs() }
            // Drop the marker first: an interrupted replacement must never
            // count as a current layer.
            markerFile().delete()
            val staging = File(dir, "$DRIVER_FILE.partial")
            GZIPInputStream(compressed.inputStream()).use { input ->
                FileOutputStream(staging).use { output ->
                    val buffer = ByteArray(256 * 1024)
                    var total = 0L
                    while (true) {
                        val n = input.read(buffer)
                        if (n <= 0) break
                        total += n
                        if (total > LAYER_MAX_BYTES) {
                            throw IllegalStateException("decompressed driver exceeds $LAYER_MAX_BYTES bytes")
                        }
                        output.write(buffer, 0, n)
                    }
                    if (total < 4) throw IllegalStateException("decompressed driver is empty")
                }
            }
            if (staging.length() < 4) throw IllegalStateException("decompressed driver is empty")
            val header = staging.inputStream().use { input -> ByteArray(4).also { input.read(it) } }
            if (!header.contentEquals(byteArrayOf(0x7f, 'E'.code.toByte(), 'L'.code.toByte(), 'F'.code.toByte()))) {
                throw IllegalStateException("decompressed driver is not an ELF library")
            }
            val target = File(dir, DRIVER_FILE)
            if (!staging.renameTo(target)) {
                staging.copyTo(target, overwrite = true)
                staging.delete()
            }
            target.setReadable(true, false)
            target.setExecutable(true, false)

            val temporary = File(context.filesDir, "$LAYER_MARKER.tmp")
            temporary.writeText(markerLine())
            if (!temporary.renameTo(markerFile())) {
                markerFile().writeText(markerLine())
                temporary.delete()
            }
        } finally {
            connection.disconnect()
        }
    }
}
