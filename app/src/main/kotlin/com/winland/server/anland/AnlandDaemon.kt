package com.winland.server.anland

import android.content.Context
import android.util.Log
import java.io.File

/**
 * Host-side Anland relay daemon (`anland`, vendored from
 * `legacy/anland-c/termux-daemon` and built for Android arm64).
 *
 * The consumer library (`libanland_consumer.so`) is a *client*: it connects to
 * `<files>/anland/display.sock`. The daemon owns that listener and brokers the
 * handshake with the guest producer (Anland-patched KWin), which connects to
 * the same path through the `/tmp/anland` bind.
 */
object AnlandDaemon {

    private const val TAG = "AnlandDaemon"

    @Volatile
    private var process: Process? = null

    /** Starts the daemon if it is not already running. Blocking, never throws. */
    fun ensureRunning(context: Context, socketPath: String): Boolean {
        val current = process
        if (current != null && current.isAlive && File(socketPath).exists()) {
            return true
        }
        val socket = File(socketPath)
        val dir = socket.parentFile ?: return false
        return try {
            dir.mkdirs()
            // A socket inode from a previous boot/app run is dead; bind()
            // would fail with EADDRINUSE, so remove it first.
            socket.delete()
            val exe = File(context.applicationInfo.nativeLibraryDir, "libanland_daemon.so")
            if (!exe.isFile) {
                Log.e(TAG, "daemon binary missing: ${exe.absolutePath}")
                return false
            }
            val log = File(dir, "daemon.log")
            val started = ProcessBuilder(exe.absolutePath, socketPath)
                .redirectErrorStream(true)
                .redirectOutput(ProcessBuilder.Redirect.appendTo(log))
                .start()
            process = started
            var ok = false
            for (i in 0 until 30) {
                if (socket.exists()) {
                    ok = true
                    break
                }
                if (!started.isAlive) break
                try {
                    Thread.sleep(100)
                } catch (_: InterruptedException) {
                    break
                }
            }
            if (ok) {
                Log.i(TAG, "relay daemon listening on $socketPath")
            } else {
                Log.e(TAG, "relay daemon did not create $socketPath")
            }
            ok
        } catch (t: Throwable) {
            Log.e(TAG, "relay daemon start failed", t)
            false
        }
    }

    fun stop() {
        try {
            process?.destroy()
        } catch (_: Throwable) {
        }
        process = null
    }
}
