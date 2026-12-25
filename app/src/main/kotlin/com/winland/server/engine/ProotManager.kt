package com.winland.server.engine

import android.content.Context
import android.util.Log
import com.winland.server.utils.getUnifiedFilesDir
import java.io.File

/**
 * Manager for the rootless `proot` backend.
 *
 * proot is a user-space implementation of `chroot`/`mount --bind` based on
 * `ptrace()` syscall interception, so it runs without root privileges.
 *
 * The prebuilt `proot` binary (aarch64-linux-android, static) is shipped as
 * `jniLibs/arm64-v8a/libproot.so` (+ `libproot-loader.so`), so the OS
 * installs it into `nativeLibraryDir` (`apk_data_file` SELinux label) where
 * `execve()` is allowed. On targetSdk 29+ the app-private `filesDir`
 * (`app_data_file`) is subject to W^X and can NOT be executed from, so the
 * native-library path is always preferred; the legacy `assets/bin/` ->
 * `filesDir/bin/` copy is kept only as a fallback for old devices.
 */
object ProotManager {

    private const val TAG = "ProotManager"

    const val PROOT_ASSET = "bin/proot"
    const val PROOT_LOADER_ASSET = "bin/proot-loader"
    const val PROOT_LOADER32_ASSET = "bin/proot-loader32"

    const val PROOT_BIN_NAME = "proot"
    const val PROOT_LOADER_NAME = "proot-loader"
    const val PROOT_LOADER32_NAME = "proot-loader32"

    /** Guest-side DRM render-node shim (see assets/gpu/drmshim.c). */
    const val GPU_SHIM_ASSET = "gpu/drmshim.so"

    /** File names of the proot binaries inside `nativeLibraryDir`. */
    const val PROOT_NATIVE_LIB = "libproot.so"
    const val PROOT_LOADER_NATIVE_LIB = "libproot-loader.so"

    private const val PREFS = "winland_prefs"
    private const val KEY_NO_SECCOMP = "proot_no_seccomp"

    /**
     * Whether proot runs with seccomp acceleration disabled
     * (`PROOT_NO_SECCOMP=1`, default false = the fast seccomp-filtered path,
     * which is what Winland uses). Enable in Settings only to work around a
     * device whose sandbox refuses proot's filter — proot falls back to
     * ptrace-only by itself when the filter cannot be installed, so the fast
     * path is safe by default. Restart the desktop to take effect.
     */
    fun noSeccomp(context: Context): Boolean =
        context.applicationContext
            .getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .getBoolean(KEY_NO_SECCOMP, false)

    fun setNoSeccomp(context: Context, noSeccomp: Boolean) {
        context.applicationContext
            .getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit()
            .putBoolean(KEY_NO_SECCOMP, noSeccomp)
            .apply()
    }

    /** Directory the OS extracts jniLibs .so files into (exec-allowed). */
    fun nativeLibDir(context: Context): String =
        context.applicationInfo.nativeLibraryDir

    fun nativeProotPath(context: Context): String =
        File(nativeLibDir(context), PROOT_NATIVE_LIB).absolutePath

    fun nativeLoaderPath(context: Context): String =
        File(nativeLibDir(context), PROOT_LOADER_NATIVE_LIB).absolutePath

    /**
     * Preferred proot path: `nativeLibraryDir/libproot.so` when present,
     * otherwise the legacy `filesDir/bin/proot` fallback.
     */
    fun prootPath(context: Context): String {
        val native = File(nativeProotPath(context))
        if (native.isFile) return native.absolutePath
        return File(File(context.getUnifiedFilesDir(), "bin"), PROOT_BIN_NAME).absolutePath
    }

    fun loaderPath(context: Context): String {
        val native = File(nativeLoaderPath(context))
        if (native.isFile) return native.absolutePath
        return File(File(context.getUnifiedFilesDir(), "bin"), PROOT_LOADER_NAME).absolutePath
    }

    fun loader32Path(context: Context): String =
        File(File(context.getUnifiedFilesDir(), "bin"), PROOT_LOADER32_NAME).absolutePath

    /**
     * True when the proot binary exists and is executable.
     * Prefers `nativeLibraryDir/libproot.so` (exec-allowed on all API
     * levels); falls back to deploying `assets/bin/proot` into
     * `filesDir/bin/` on old devices without W^X enforcement.
     */
    fun isAvailable(context: Context): Boolean {
        val native = File(nativeProotPath(context))
        if (native.isFile && native.canExecute()) return true
        val bin = File(prootPath(context))
        if (bin.isFile && bin.canExecute()) return true
        return try {
            deployProot(context)
            val redeployed = File(prootPath(context))
            redeployed.isFile && redeployed.canExecute()
        } catch (e: Exception) {
            Log.e(TAG, "proot availability check failed", e)
            false
        }
    }

    /**
     * Ensures a usable proot binary. No-op when the native-library copy is
     * already executable; otherwise copies from `assets/bin/` to
     * `filesDir/bin/` (legacy fallback path) and marks it executable.
     */
    /**
     * Deploy the DRM render-node shim into the guest. It lets libdrm/Mesa
     * use the fake /dev/dri/renderD128 backed by /dev/kgsl-3d0 (see
     * assets/gpu/drmshim.c from Winland's Anland path). Without it libdrm
     * reports no devices and GPU clients such as Chromium abort.
     */
    fun deployGpuShim(context: Context, rootfsDir: String) {
        if (!File("/dev/kgsl-3d0").exists()) return
        val target = File(rootfsDir, "usr/local/lib/drmshim.so")
        try {
            target.parentFile?.mkdirs()
            context.assets.open(GPU_SHIM_ASSET).use { input ->
                target.outputStream().use { output -> input.copyTo(output) }
            }
            target.setExecutable(true, false)
            Log.i(TAG, "Deployed GPU DRM shim -> ${target.absolutePath}")
        } catch (e: Exception) {
            Log.w(TAG, "GPU DRM shim deploy failed: ${e.message}")
        }
    }

    fun deployProot(context: Context) {
        val native = File(nativeProotPath(context))
        if (native.isFile && native.canExecute()) {
            Log.i(TAG, "proot resolved from nativeLibraryDir: ${native.absolutePath}")
            return
        }
        val binDir = File(context.getUnifiedFilesDir(), "bin")
        if (!binDir.exists()) binDir.mkdirs()

        copyAssetIfPresent(context, PROOT_ASSET, File(binDir, PROOT_BIN_NAME), required = !native.isFile)
        copyAssetIfPresent(context, PROOT_LOADER_ASSET, File(binDir, PROOT_LOADER_NAME), required = false)
        copyAssetIfPresent(context, PROOT_LOADER32_ASSET, File(binDir, PROOT_LOADER32_NAME), required = false)

        Log.i(TAG, "proot deployed to ${binDir.absolutePath}")
    }

    private fun copyAssetIfPresent(context: Context, asset: String, target: File, required: Boolean) {
        try {
            context.assets.open(asset).use { input ->
                target.outputStream().use { output ->
                    input.copyTo(output)
                }
            }
            target.setExecutable(true, false)
            Log.i(TAG, "Deployed $asset -> ${target.absolutePath} (${target.length()} bytes)")
        } catch (e: Exception) {
            if (required) {
                Log.e(TAG, "Required proot asset missing: $asset", e)
                throw IllegalStateException("proot binary missing from assets ($asset)", e)
            } else {
                Log.w(TAG, "Optional proot asset missing (skipped): $asset")
            }
        }
    }

    /**
     * Host-side directory preparation for a proot session. Everything runs
     * as the app UID inside app-private storage, so no privileges needed.
     */
    fun prepareGuestDirs(rootfsDir: String, filesDir: String, tmpDir: String) {
        val dirs = listOf(
            "$rootfsDir/proc",
            "$rootfsDir/sys",
            "$rootfsDir/dev",
            "$rootfsDir/dev/pts",
            "$rootfsDir/dev/shm",
            "$rootfsDir/tmp",
            "$rootfsDir/external_storage",
            "$rootfsDir/sys/.empty",
            "$rootfsDir/tmp/pulse-runtime",
            "$rootfsDir/tmp/audio_bridge",
            tmpDir,
            "$filesDir/anland",
            "$tmpDir/proot-tmp",
            "$tmpDir/dev",
            "$tmpDir/dev/shm",
            "$tmpDir/pulse-runtime",
            "$tmpDir/audio_bridge",
            "$tmpDir/winland-runtime",
            "$tmpDir/winland-runtime/root",
            "$tmpDir/winland-runtime/winland"
        )
        for (dir in dirs) {
            try {
                val f = File(dir)
                if (!f.exists()) f.mkdirs()
            } catch (e: Exception) {
                Log.w(TAG, "Failed to create proot guest dir: $dir", e)
            }
        }

        // The guest home must stay writable by the app UID (the real kernel
        // uid under proot). A home chowned to `winland` (1000) by an earlier
        // root/chroot run is unwritable for us, so move it aside and let a
        // fresh app-owned directory be created. Proot's fake chown cannot fix
        // this because the host kernel still checks the real uid.
        recoverUnwritableDir(File("$rootfsDir/home/winland"))
        recoverUnwritableDir(File("$rootfsDir/run/user/0"))
        recoverUnwritableDir(File("$rootfsDir/run/user/1000"))
    }

    private fun recoverUnwritableDir(dir: File) {
        if (!dir.exists()) {
            dir.mkdirs()
            return
        }
        val probe = File(dir, ".winland_write_probe")
        val writable = try {
            probe.createNewFile()
            probe.delete()
            true
        } catch (e: Exception) {
            false
        }
        if (writable) return
        val backup = File(dir.parentFile, "${'$'}{dir.name}.winland-old")
        try {
            if (backup.exists()) backup.deleteRecursively()
            if (dir.renameTo(backup)) {
                dir.mkdirs()
                Log.w(TAG, "Recovered unwritable proot dir $dir -> ${'$'}backup")
            } else {
                Log.w(TAG, "Could not recover unwritable proot dir $dir")
            }
        } catch (e: Exception) {
            Log.w(TAG, "Failed to recover proot dir $dir", e)
        }
    }

    /**
     * Shell snippet exporting the proot runtime environment. Prepend to any
     * generated proot script.
     */
    fun envExports(context: Context, tmpDir: String): String {
        // Honor the user pref (default true): a hardcoded 1 here silently
        // overrode devices/kernels where seccomp acceleration is wanted.
        val noSeccomp = if (noSeccomp(context)) "1" else "0"
        return """
            PROOT_TMP_DIR="$tmpDir/proot-tmp"
            export PROOT_TMP_DIR
            PROOT_LOADER="${loaderPath(context)}"
            if [ -f "${'$'}PROOT_LOADER" ]; then
                export PROOT_LOADER
            fi
            PROOT_LOADER_32="${loader32Path(context)}"
            if [ -f "${'$'}PROOT_LOADER_32" ]; then
                export PROOT_LOADER_32
            fi
            PROOT_NO_SECCOMP=$noSeccomp
            export PROOT_NO_SECCOMP
        """.trimIndent()
    }
}
