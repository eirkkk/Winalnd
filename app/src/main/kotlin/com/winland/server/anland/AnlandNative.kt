package com.winland.server

import android.util.Log
import android.view.Surface

/**
 * JNI transport surface for the Anland display consumer.
 *
 * The native library (`libanland_consumer.so`) is built from
 * `native/anland/jni` by `native/anland/jni/build-winland.sh`; the JNI entry
 * points there are rebound from `com.anland.termux.Native` to
 * `com.winland.server.anland.AnlandNative`.
 *
 * It connects to the relay daemon (`anland`, from `native/anland/termux-daemon`)
 * which in turn accepts a Wayland producer (Anland-patched KWin/Weston/Mutter)
 * inside the guest rootfs.
 */
object AnlandNative {
    private const val TAG = "AnlandNative"

    @Volatile
    private var loaded = false

    @Synchronized
    fun ensureLoaded(): Boolean {
        if (loaded) return true
        return try {
            System.loadLibrary("anland_consumer")
            loaded = true
            Log.i(TAG, "libanland_consumer loaded")
            true
        } catch (t: Throwable) {
            Log.e(TAG, "failed to load libanland_consumer", t)
            false
        }
    }

    // --- configuration -----------------------------------------------------
    @JvmStatic external fun nativeConfigure(
        socketPath: String,
        useRoot: Boolean,
        helperPath: String,
        bridgePath: String,
    )

    @JvmStatic external fun nativeSetCompatibleMode(enabled: Boolean)
    @JvmStatic external fun nativeSetCompatibleFd(fd: Int)
    @JvmStatic external fun nativeSetCustomResolution(width: Int, height: Int)

    // --- lifecycle ---------------------------------------------------------
    @JvmStatic external fun nativeStart(surface: Surface?, callbackTarget: Any?)
    @JvmStatic external fun nativeStop()
    @JvmStatic external fun nativeIsConnected(): Boolean

    // --- input -------------------------------------------------------------
    @JvmStatic external fun nativeSendTouch(action: Int, x: Float, y: Float, pointerId: Int)
    @JvmStatic external fun nativeSendTouchFrame()
    @JvmStatic external fun nativeSendKey(action: Int, keycode: Int)
    @JvmStatic external fun nativeSendMouseMotion(x: Float, y: Float, dx: Float, dy: Float)
    @JvmStatic external fun nativeSendMouseButton(button: Int, pressed: Boolean)
    @JvmStatic external fun nativeSendMouseScroll(axis: Int, value: Float)
    @JvmStatic external fun nativeSetRefreshRate(hz: Float)
    /** Directory where the native input/event monitor writes anland-monitor.log. */
    @JvmStatic external fun nativeSetMonitorDir(dir: String)

    // --- clipboard / text / audio -----------------------------------------
    @JvmStatic external fun nativeSendClipboard(data: ByteArray?)
    @JvmStatic external fun nativeSendTextInput(data: ByteArray?)
    @JvmStatic external fun nativeSetMicEnabled(enabled: Boolean)
    @JvmStatic external fun nativeSetAudioLatency(speakerMs: Int, micMs: Int)
    @JvmStatic external fun nativeSetAudioKeepalive(enabled: Boolean)

    /**
     * C-only playback bridge: drains the guest PulseAudio pipe sink and feeds
     * AAudio. Kept here (not in the Rust bridge) so the desktop keeps playing
     * even when the guest's session restarts, and so the FIFO never blocks the
     * guest when Android closes the output stream.
     */
    @JvmStatic external fun nativeStartFifoAudio(fifoPath: String): Boolean
    @JvmStatic external fun nativeStopFifoAudio()

    /**
     * C-only microphone bridge: reads the AAudio input stream and writes s16le
     * mono PCM into the guest PulseAudio pipe source. Without it the guest's
     * `mic_fifo` has no writer, so recording apps get silence (or block).
     */
    @JvmStatic external fun nativeStartFifoMic(fifoPath: String): Boolean
    @JvmStatic external fun nativeStopFifoMic()

    const val ACTION_DOWN = 0
    const val ACTION_UP = 1
    const val ACTION_MOVE = 2

    const val KEY_ACTION_DOWN = 0
    const val KEY_ACTION_UP = 1
}
