package com.winland.server.engine

import android.content.Context
import android.util.Log
import java.io.File

/**
 * Runs the Android-native PipeWire stack that gives the guest desktop real
 * audio output, microphone and cameras (ported from Winland).
 *
 * Why it lives on this side: a proot/chroot guest has no audio or camera
 * device. PipeWire, WirePlumber, pipewire-pulse and our two clients are
 * Android processes; the guest reaches them through the sockets in
 * `<rootfs>/tmp` (which the guest sees as `/tmp`):
 *
 *   /tmp/pipewire-0     native protocol
 *   /tmp/pulse/native   PulseAudio protocol (PULSE_SERVER target)
 *
 * The clients are built from source by `scripts/build-pipewire-aaudio-sink.sh`
 * and land in `nativeLibraryDir` as lib*.so; PipeWire/WirePlumber themselves
 * come from the Termux package repository (also source-built, never bundled).
 *
 * When the sink client is absent — the normal case until the script has been
 * run — [start] returns false and the caller keeps the existing Oboe/PulseAudio
 * bridge, so nothing regresses.
 */
class PipeWireAudioBridge(private val context: Context) {

    private var rootfs: File? = null
    private var started = false

    /** True when the AAudio client was built and packaged in this APK. */
    fun isAvailable(): Boolean = File(libDir(), SINK_LIB).isFile

    /**
     * Starts PipeWire for [rootfsDir]. Blocking (a few hundred ms), so call it
     * from a background dispatcher. Returns true only when the stack is up.
     */
    fun start(rootfsDir: File): Boolean {
        if (started) return true
        if (!isAvailable()) {
            Log.i(TAG, "AAudio sink client not built; keeping the Oboe/PulseAudio bridge")
            return false
        }
        val state = File(context.filesDir, STATE_DIR).apply { mkdirs() }
        // The session proot binds <filesDir>/tmp over the guest's /tmp, so the
        // PipeWire sockets must live there. Putting them in <rootfs>/tmp made
        // every in-guest client — including KDE's Sound KCM — look at a socket
        // that does not exist in its filesystem.
        val runtime = File(context.filesDir, "tmp").apply { mkdirs() }
        val ok = runCatching {
            runCatching { extractShare(state) }
                .onFailure { Log.w(TAG, "could not unpack wireplumber share", it) }
            val script = extractScript(state)
            // Send the launcher's output to the stack log instead of a pipe.
            // The script backgrounds a supervisor subshell that keeps the
            // pipe's write end open for the life of the stack, so draining
            // stdout until EOF blocked the service forever (the desktop never
            // started). waitFor() alone returns as soon as the launcher exits.
            val log = File(state, "pipewire.log")
            val process = ProcessBuilder("/system/bin/sh", script.absolutePath, "start")
                .redirectErrorStream(true)
                .redirectOutput(java.lang.ProcessBuilder.Redirect.appendTo(log))
                .apply {
                    environment().apply {
                        put("WINLAND_ROOTFS", rootfsDir.absolutePath)
                        put("WINLAND_RUNTIME", runtime.absolutePath)
                        put("WINLAND_LIB", libDir())
                        put("WINLAND_BIN", libDir())
                        put("WINLAND_STATE", state.absolutePath)
                        // Fallback location for pipewire/wireplumber binaries.
                        put("WINLAND_PREFIX", "/data/data/com.termux/files/usr")
                    }
                }
                .start()
            val finished = process.waitFor(30, java.util.concurrent.TimeUnit.SECONDS)
            if (!finished) {
                process.destroy()
                Log.w(TAG, "pipewire start timed out; see ${log.absolutePath}")
                return@runCatching false
            }
            val code = process.exitValue()
            if (code != 0) Log.w(TAG, "pipewire start exited $code; see ${log.absolutePath}")
            code == 0
        }.onFailure { Log.e(TAG, "pipewire start failed", it) }.getOrDefault(false)

        if (!ok) {
            Log.w(TAG, "PipeWire did not start; guest keeps PulseAudio")
            return false
        }
        rootfs = rootfsDir
        started = true
        // The guest session script reads this marker and points PULSE_SERVER at
        // PipeWire instead of starting its own PulseAudio daemon.
        runCatching {
            File(rootfsDir, MARKER_FILE).apply {
                parentFile?.mkdirs()
                writeText("pipewire\n")
            }
        }.onFailure { Log.w(TAG, "could not write $MARKER_FILE", it) }
        Log.i(TAG, "PipeWire audio/camera stack running for $rootfsDir")
        return true
    }

    /** Stops the stack and removes the guest marker (safe when never started). */
    fun stop() {
        val dir = rootfs
        runCatching {
            val script = File(File(context.filesDir, STATE_DIR), SCRIPT_NAME)
            if (script.isFile) {
                ProcessBuilder("/system/bin/sh", script.absolutePath, "stop")
                    .redirectErrorStream(true)
                    .start()
                    .waitFor()
            }
        }.onFailure { Log.w(TAG, "pipewire stop failed", it) }
        if (dir != null) {
            runCatching { File(dir, MARKER_FILE).delete() }
        }
        rootfs = null
        started = false
    }

    private fun libDir(): String = context.applicationInfo.nativeLibraryDir

    private fun extractScript(state: File): File {
        val target = File(state, SCRIPT_NAME)
        context.assets.open("pipewire/$SCRIPT_NAME").use { input ->
            target.outputStream().use { output -> input.copyTo(output) }
        }
        target.setExecutable(true, true)
        return target
    }

    /**
     * WirePlumber's policy/Lua tree ships as a tar asset because the Android
     * build only accepts flat asset files. The run script unpacks it into
     * [state] once and points WIREPLUMBER_CONFIG_DIR at it.
     */
    private fun extractShare(state: File) {
        val target = File(state, SHARE_TAR)
        if (target.isFile && target.length() > 0) return
        context.assets.open("pipewire/$SHARE_TAR").use { input ->
            target.outputStream().use { output -> input.copyTo(output) }
        }
    }

    private companion object {
        const val TAG = "PipeWireAudioBridge"
        const val SINK_LIB = "libwinland-pipewire-aaudio-sink.so"
        const val STATE_DIR = "pipewire"
        const val SCRIPT_NAME = "winland-pipewire-run.sh"
        const val SHARE_TAR = "wireplumber-share.tar"
        const val MARKER_FILE = "etc/winland-audio"
    }
}
