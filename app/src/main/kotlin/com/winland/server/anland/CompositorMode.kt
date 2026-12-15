package com.winland.server.anland

import android.content.Context
import com.winland.server.utils.getUnifiedFilesDir
import java.io.File

/**
 * Which display transport the session uses.
 *
 * [Anland]  — the guest runs an Anland-patched KWin/Weston/Mutter and the app
 *             presents its buffers through `libanland_consumer.so`. This is
 *             the default for Ubuntu and Kali when the Adreno node exists.
 * [Smithay] — the legacy in-process compositor path (`DisplayActivity`).
 *             Kept as a fallback for devices/distros where Anland is not
 *             provisioned yet.
 */
object CompositorMode {

    private const val PREFS = "winland_prefs"

    /** Explicit opt-out of the Anland transport. */
    private const val KEY_FORCE_LEGACY = "winland-force-legacy-display"

    /** Host directory shared with the guest as `/tmp/anland`. */
    fun socketDir(context: Context): File =
        File(context.getUnifiedFilesDir(), "anland")

    /** Host path the consumer listens on and the guest connects to. */
    fun socketPath(context: Context): String =
        File(socketDir(context), "display.sock").absolutePath

    /** Same socket as the guest sees it. */
    const val GUEST_SOCKET_PATH = "/tmp/anland/display.sock"

    fun activeDistro(context: Context): String =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .getString("active_distro_id", null) ?: "ubuntu"

    fun forceLegacy(context: Context): Boolean =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .getBoolean(KEY_FORCE_LEGACY, false)

    fun setForceLegacy(context: Context, enabled: Boolean) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit().putBoolean(KEY_FORCE_LEGACY, enabled).apply()
    }

    /**
     * Anland is used when the device exposes KGSL and the user has not opted
     * out. Devices without KGSL keep the Smithay path (Anland needs the guest
     * Mesa layer to present at all).
     */
    /** Engine-compatible alias: the session service asks for readiness. */
    fun isAnlandReady(context: Context): Boolean = isAnlandRequested(context)

    fun isAnlandRequested(context: Context): Boolean {
        if (forceLegacy(context)) return false
        if (!File("/dev/kgsl-3d0").exists()) return false
        return File(context.applicationInfo.nativeLibraryDir, "libanland_consumer.so").exists() ||
            runCatching { com.winland.server.AnlandNative.ensureLoaded() }.getOrDefault(false)
    }
}
