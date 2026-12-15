package com.winland.server.engine

import android.content.Context
import android.util.Log
import java.io.File

/**
 * Stages the host-side pieces a guest session needs before
 * [ProotScriptBuilder] binds them into the rootfs.
 *
 * The engine's service normally does this on startup; the Anland activity
 * also calls it directly because it is the entry point that requests the
 * session (there is no Portal engine in this build to sequence the two).
 * Both callers share one process-wide lock so a service start and an
 * activity start cannot interleave half-written files.
 */
object SessionStager {
    private const val TAG = "SessionStager"

    /**
     * Synchronously install the pieces a fresh session needs before its
     * launcher runs: the desktop launcher (which sets LD_PRELOAD) and the
     * USB fd shim.
     */
    @Synchronized
    fun stageSessionFiles(context: Context, rootfsDir: File) {
        val staged = File(context.filesDir, "guest-libs").apply { mkdirs() }
        for ((asset, name) in arrayOf(
            "guest/startplasma-localdesktop.sh" to "startplasma-localdesktop.sh",
            "guest/libwinland-usb.so" to "libwinland-usb.so",
            "guest/winland-lsusb" to "winland-lsusb"
        )) {
            val bundled = runCatching { context.assets.open(asset).use { it.readBytes() } }.getOrNull() ?: continue
            val target = File(staged, name)
            val same = runCatching { target.readBytes().contentEquals(bundled) }.getOrDefault(false)
            if (!target.isFile || !same) {
                runCatching { target.writeBytes(bundled) }
            }
            target.setExecutable(true, false)
        }
        runCatching {
            File(staged, "startplasma-localdesktop.sh").copyTo(
                File(rootfsDir, "usr/local/bin/startplasma-localdesktop"), overwrite = true
            ).setExecutable(true, false)
        }.onFailure { Log.w(TAG, "could not stage session launcher early", it) }
        runCatching {
            val portal = File(rootfsDir, "usr/local/lib/portal").apply { mkdirs() }
            File(staged, "libwinland-usb.so").copyTo(
                File(portal, "libwinland-usb.so"), overwrite = true
            ).setExecutable(true, false)
        }.onFailure { Log.w(TAG, "could not stage USB shim early", it) }
        // Termux:API-style lsusb: /usr/local/bin comes first in PATH, so this
        // shadows the stock binary whose libudev enumeration cannot see USB
        // devices through Android's sandbox.
        runCatching {
            val bin = File(rootfsDir, "usr/local/bin").apply { mkdirs() }
            for (name in arrayOf("winland-lsusb", "lsusb")) {
                File(staged, "winland-lsusb").copyTo(File(bin, name), overwrite = true)
                    .setExecutable(true, false)
            }
        }.onFailure { Log.w(TAG, "could not stage lsusb wrapper early", it) }
    }

    private fun upsertKconfig(file: File, group: String, key: String, value: String) {
        val lines = if (file.isFile) file.readLines().toMutableList() else mutableListOf()
        val header = "[$group]"
        var start = -1
        var end = lines.size
        for (i in lines.indices) {
            if (lines[i].trim() == header) {
                start = i
                end = lines.size
                for (j in i + 1 until lines.size) {
                    if (lines[j].trimStart().startsWith("[")) {
                        end = j
                        break
                    }
                }
                break
            }
        }
        val prefix = "$key="
        if (start >= 0) {
            val existing = (start + 1 until end).firstOrNull {
                lines[it].trimStart().startsWith(prefix)
            }
            if (existing != null) lines[existing] = "$key=$value"
            else lines.add(start + 1, "$key=$value")
        } else {
            if (lines.isNotEmpty() && lines.last().isNotBlank()) lines.add("")
            lines.add(header)
            lines.add("$key=$value")
        }
        file.parentFile?.mkdirs()
        file.writeText(lines.joinToString("\n") + "\n")
    }

    /**
     * Camera support: Portal's lazy V4L2 front lives in the APK and is
     * bound into the guest, where the session preloads it for every process.
     * Only opens of /dev/videoN are routed through PipeWire's libpw-v4l2.
     */
    @Synchronized
    fun ensureGuestLibs(context: Context, rootfsDir: File) {
        val dir = File(context.filesDir, "guest-libs").apply { mkdirs() }
        val libs = arrayOf(
            "pipewire/portal-v4l2.so" to "portal-v4l2.so",
            "pipewire/qt-anim-rate.so" to "qt-anim-rate.so",
            "guest/anland-damage.so" to "anland-damage.so",
            // Portal guest preloads used by startplasma-localdesktop.
            "guest/drmshim.so" to "drmshim.so",
            "guest/portal-stackclean.so" to "portal-stackclean.so",
            "guest/portal-v4l2.so" to "portal-v4l2.so",
            "guest/qt-anim-rate.so" to "qt-anim-rate.so",
            // Rootless USB: the guest preload asks the host broker for the
            // Android usbfs fd (see UsbBroker.kt).
            "guest/libwinland-usb.so" to "libwinland-usb.so",
            // Portal's desktop boot scripts, installed into the rootfs by the
            // session script (same launcher/supervisor Portal itself uses).
            "guest/startplasma-localdesktop.sh" to "startplasma-localdesktop.sh",
            "guest/localdesktop-plasmashell-supervisor.sh" to "localdesktop-plasmashell-supervisor.sh",
            "guest/portal-input-method-env.sh" to "portal-input-method-env.sh",
            // Anland relay daemon sources: built inside the Debian guest where
            // glibc is available (the APK's daemon is Android-linked).
            "guest/anland/anland.c" to "anland.c",
            "guest/anland/anland-static" to "anland-static",
            "guest/anland/protocol.h" to "anland-protocol.h",
            "guest/anland/socket_utils.c" to "anland-socket_utils.c",
            "guest/anland/socket_utils.h" to "anland-socket_utils.h",
            "guest/anland/display_daemon.c" to "anland-display_daemon.c",
            "guest/anland/display_daemon.h" to "anland-display_daemon.h",
            // Guest D-Bus shims: NetworkManager + BlueZ backed by Android.
            "guest/winland-netmanager" to "winland-netmanager",
            "guest/winland-bluez" to "winland-bluez",
        )
        // Patched Xwayland: staged under filesDir so the session can put it
        // first on PATH (SHA-checked). Prevents KGSL stale-frame callback
        // leaks and opaque-window glitches that make X11 drags stutter/hang.
        val xwDir = File(context.filesDir, "xwayland").apply { mkdirs() }
        for (name in arrayOf("Xwayland", "xinput")) {
            val target = File(xwDir, name)
            if (!target.isFile) runCatching {
                context.assets.open("xwayland/$name").use { input ->
                    target.outputStream().use { output -> input.copyTo(output) }
                }
                target.setExecutable(true, false)
            }.onFailure { Log.w(TAG, "could not install $name", it) }
        }
        val xwBin = File(xwDir, "Xwayland")
        if (xwBin.isFile && runCatching {
            java.security.MessageDigest.getInstance("SHA-256")
                .digest(xwBin.readBytes()).joinToString("") { "%02x".format(it) }
        }.getOrNull() != "f94c8d208efbe2690c21130feda006de9fe54bf673e662ff07629b885a189179") {
            Log.w(TAG, "patched Xwayland SHA mismatch; session will use stock")
            runCatching { xwBin.delete() }
        }
        val xwGuest = File(rootfsDir, "usr/local/lib/winland-xwayland")
        if (!xwGuest.isDirectory || !File(xwGuest, "Xwayland").isFile) {
            runCatching {
                xwGuest.mkdirs()
                for (name in arrayOf("Xwayland", "xinput")) {
                    File(xwDir, name).copyTo(File(xwGuest, name), overwrite = true)
                    File(xwGuest, name).setExecutable(true, false)
                }
            }.onFailure { Log.w(TAG, "could not stage Xwayland in guest", it) }
        }
        for ((asset, name) in libs) {
            val target = File(dir, name)
            val staged = if (target.isFile) runCatching { target.readBytes() }.getOrNull() else null
            val bundled = runCatching { context.assets.open(asset).use { it.readBytes() } }.getOrNull()
            // Refresh staged guest scripts when the APK's copy changes: an
            // upgrade must not keep running the previous version's D-Bus shim.
            if (staged != null && bundled != null && staged.contentEquals(bundled)) continue
            runCatching {
                if (bundled == null) context.assets.open(asset).use { it.copyTo(target.outputStream()) }
                else target.writeBytes(bundled)
                target.setExecutable(true, false)
            }.onFailure { Log.w(TAG, "could not install $name", it) }
        }
        // Keep the live guest copies of the D-Bus shims in sync with the APK.
        for (name in arrayOf("winland-netmanager", "winland-bluez")) {
            val src = File(dir, name)
            if (!src.isFile) continue
            runCatching {
                val dst = File(rootfsDir, "usr/local/bin/$name")
                src.copyTo(dst, overwrite = true)
                dst.setExecutable(true, false)
            }.onFailure { Log.w(TAG, "could not refresh guest shim $name", it) }
        }
        runCatching {
            val launcher = File(dir, "startplasma-localdesktop.sh")
            if (launcher.isFile) {
                val dst = File(rootfsDir, "usr/local/bin/startplasma-localdesktop")
                launcher.copyTo(dst, overwrite = true)
                dst.setExecutable(true, false)
            }
        }.onFailure { Log.w(TAG, "could not refresh guest session launcher", it) }
        // Rootless USB shim: the session preloads this from /usr/local/lib/portal.
        val usbShim = File(dir, "libwinland-usb.so")
        if (usbShim.isFile) {
            runCatching {
                val dst = File(rootfsDir, "usr/local/lib/portal/libwinland-usb.so")
                dst.parentFile?.mkdirs()
                usbShim.copyTo(dst, overwrite = true)
                dst.setReadable(true, false)
                dst.setExecutable(true, false)
            }.onFailure { Log.w(TAG, "could not install USB shim", it) }
        }
        // File manager: Baloo's D-Bus activation on Dolphin's first launch
        // made KWin flag a perfectly alive window as "Not Responding". Keep
        // the same guards the engine applies at launch (and the setup scripts
        // write at image build) so a committed desktop is covered too.
        for (user in arrayOf("desktop", "winland")) {
            val config = File(rootfsDir, "home/$user/.config")
            if (!config.isDirectory && !config.mkdirs()) continue
            runCatching {
                upsertKconfig(File(config, "baloofilerc"), "Basic Settings", "Indexing-Enabled", "false")
                upsertKconfig(File(config, "baloofilerc"), "General", "onlyBasicIndexing", "true")
                upsertKconfig(File(config, "kwinrc"), "General", "KillPingTimeout", "30000")
                val dolphin = File(config, "dolphinrc")
                upsertKconfig(dolphin, "General", "ShowPreview", "false")
                upsertKconfig(dolphin, "PreviewSettings", "MaximumRemoteSize", "0")
                upsertKconfig(dolphin, "General", "RememberOpenedTabs", "false")
                upsertKconfig(dolphin, "MainWindow", "ShowPlacesPanel", "false")
                upsertKconfig(dolphin, "MainWindow", "ShowInformationPanel", "false")
            }.onFailure { Log.w(TAG, "could not update desktop file-manager config", it) }
        }
        // Patched Turnip: bound by MesaKgslLayer.binds() over the layer's
        // vanilla libvulkan_freedreno.so (KGSL priority + Xwayland fences).
        val turnip = File(context.filesDir, "portal-turnip/libvulkan_freedreno.so")
        if (!turnip.isFile || turnip.length() < 1_000_000L) {
            runCatching {
                turnip.parentFile?.mkdirs()
                context.assets.open("turnip/libvulkan_freedreno.so").use { input ->
                    turnip.outputStream().use { output -> input.copyTo(output) }
                }
            }.onFailure { Log.w(TAG, "could not install patched Turnip", it) }
        }
    }
}
