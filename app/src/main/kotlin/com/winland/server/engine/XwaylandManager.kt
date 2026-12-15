package com.winland.server.engine

import android.content.Context
import android.util.Log
import com.winland.server.NativeBridge
import com.winland.server.utils.getInstalledDistros
import com.winland.server.utils.getUnifiedFilesDir
import com.winland.server.utils.getUnifiedRootfsDir
import java.io.File

/**
 * Owns the compositor-owned XWayland server (`xwayland-runner` child).
 *
 * Flow: resolve native executables (runner + libxwayland.so + xkbcomp
 * from nativeLibraryDir — exec-allowed on all API levels; filesDir/bin
 * only as legacy fallback) -> resolve per-distro xkb/xkm dirs inside the
 * active rootfs -> NativeBridge.startXwayland, which the compositor
 * thread turns into a `xwayland-runner` child (smithay `spawn` mirror:
 * WAYLAND_SOCKET socketpair, `-wm`, `-listenfd`, `-displayfd`).
 * The distro must NOT start its own Xwayland concurrently.
 */
object XwaylandManager {
    private const val TAG = "XwaylandManager"
    private const val DISPLAY = 0

    private fun nativeLibDir(context: Context): String =
        context.applicationInfo.nativeLibraryDir

    private fun binDir(context: Context): File =
        File(context.getUnifiedFilesDir(), "bin")

    /**
     * Preferred executable path: `nativeLibraryDir/lib<name>.so` when
     * present (exec-allowed on all API levels), otherwise the legacy
     * `filesDir/bin/<name>` fallback (old devices without W^X only).
     * Same mechanism as ProotManager.prootPath().
     */
    private fun execPath(context: Context, libName: String, binName: String, asset: String): String? {
        val native = File(nativeLibDir(context), libName)
        if (native.isFile) {
            Log.i(TAG, "$binName resolved from nativeLibraryDir: ${native.absolutePath}")
            return native.absolutePath
        }
        return try {
            val dir = binDir(context)
            if (!dir.exists()) dir.mkdirs()
            val target = File(dir, binName)
            if (!(target.isFile && target.canExecute())) {
                context.assets.open(asset).use { input ->
                    target.outputStream().use { output -> input.copyTo(output) }
                }
                target.setExecutable(true, false)
                Log.i(TAG, "Deployed $asset -> ${target.absolutePath} (${target.length()} bytes)")
            }
            if (target.isFile) target.absolutePath else null
        } catch (e: Exception) {
            Log.e(TAG, "$binName deploy failed", e)
            null
        }
    }

    /** xkb rules dir for the active distro (mirrors Rust configure_xkb fallbacks). */
    fun resolveXkbDir(context: Context, distroId: String): String? {
        val candidates = mutableListOf<String>()
        candidates += "${context.getUnifiedRootfsDir(distroId)}/usr/share/X11/xkb"
        for (d in context.getInstalledDistros()) {
            if (d != distroId) candidates += "${context.getUnifiedRootfsDir(d)}/usr/share/X11/xkb"
        }
        candidates += "/data/data/com.winland.server/xkb"
        for (c in candidates) {
            val rules = File("$c/rules/evdev")
            if (rules.isFile && rules.canRead()) {
                Log.i(TAG, "xkb dir: $c")
                return c
            }
        }
        Log.w(TAG, "no xkb rules found; Xwayland falls back to compiled defaults")
        return null
    }

    /** Per-distro compiled-keymap dir INSIDE the active rootfs (XWAYLAND_XKM_DIR). */
    fun resolveXkmDir(context: Context, distroId: String): String {
        val dir = File("${context.getUnifiedRootfsDir(distroId)}/var/lib/xkb")
        if (!dir.exists()) dir.mkdirs()
        return dir.absolutePath
    }

    /**
     * Extract the Mesa DRI runtime (`assets/dri/swrast_dri.so` +
     * `assets/dri/libgbm.so.1`, the driver's only non-system DT_NEEDED)
     * to `filesDir/dri/`. Returns the dir for LIBGL_DRIVERS_PATH /
     * LD_LIBRARY_PATH, or null. Re-extracts when the APK was updated
     * (marker file); streaming works for compressed assets where
     * openFd() would fail (e.g. the `.so.1` name isn't noCompress'd).
     * (swrast_dri.so also ships in jniLibs as fallback; the extracted
     * dir is authoritative because both files must resolve together.)
     */
    @Suppress("DEPRECATION")
    private fun resolveDriDir(context: Context): String? {
        return try {
            val dir = File(context.getUnifiedFilesDir(), "dri")
            if (!dir.exists()) dir.mkdirs()
            val marker = File(dir, ".apk_update_time")
            val updateTime = context.packageManager
                .getPackageInfo(context.packageName, 0).lastUpdateTime.toString()
            val names = arrayOf("swrast_dri.so", "libgbm.so.1")
            val fresh = marker.isFile && marker.readText() == updateTime &&
                names.all { File(dir, it).isFile }
            if (!fresh) {
                for (name in names) {
                    val target = File(dir, name)
                    context.assets.open("dri/$name").use { input ->
                        target.outputStream().use { output -> input.copyTo(output) }
                    }
                    Log.i(TAG, "Deployed dri/$name -> ${target.absolutePath} (${target.length()} bytes)")
                }
                marker.writeText(updateTime)
            }
            dir.absolutePath
        } catch (e: Exception) {
            Log.e(TAG, "DRI deploy failed", e)
            null
        }
    }

    /**
     * The Android-built XWayland only existed to give the in-process compositor
     * an X server. With the Anland transport the compositor inside the guest
     * starts its own (Anland-patched) XWayland, so this entry point is retired.
     */
    fun start(context: Context, distroId: String): Boolean {
        Log.i(TAG, "Android XWayland disabled: the guest compositor owns XWayland")
        return false
    }

    /** @suppress unused retained for the legacy display activity. */
    @Suppress("unused")
    private fun startLegacy(context: Context, distroId: String): Boolean {
        val runner = execPath(context, "libxwayland_runner.so", "xwayland-runner", "bin/xwayland-runner")
        val lib = File(nativeLibDir(context), "libxwayland.so").let {
            if (it.isFile) it.absolutePath else null
        }
        val xkbcomp = execPath(context, "libxkbcomp.so", "xkbcomp", "bin/xkbcomp")
        if (runner == null || lib == null || xkbcomp == null) {
            Log.e(TAG, "missing executables runner=$runner lib=$lib xkbcomp=$xkbcomp")
            return false
        }
        // DRI runtime for server-side GLX visuals. Extracted dir is
        // authoritative (both files resolve together); fall back to
        // nativeLibraryDir (jniLibs swrast copy, no visuals if gbm
        // missing — server still runs).
        val driDir = resolveDriDir(context) ?: nativeLibDir(context)
        val xkmDir = resolveXkmDir(context, distroId)
        val xkbDir = resolveXkbDir(context, distroId) ?: "${context.getUnifiedRootfsDir(distroId)}/usr/share/X11/xkb"
        Log.i(TAG, "starting Xwayland :$DISPLAY xkb=$xkbDir xkm=$xkmDir dri=$driDir runner=$runner")
        return NativeBridge.startXwayland(DISPLAY, xkbDir, xkmDir, runner, lib, xkbcomp, driDir)
    }
}
