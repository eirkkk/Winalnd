package com.winland.server.engine

import android.content.Context
import android.util.Log
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.zip.GZIPInputStream
import com.winland.server.utils.getUnifiedFilesDir

/**
 * Hardware GL/Vulkan for the guest: Winland's pinned Mesa with the KGSL winsys.
 *
 * Why the distro's Mesa cannot do it: Debian/Ubuntu Mesa ships freedreno only
 * for the `[drm]` winsys. Android exposes the Adreno GPU as `/dev/kgsl-3d0`
 * (no DRM device at all), so the stock driver never finds a device and every
 * GL/Vulkan client falls back to llvmpipe — the guest composites, but
 * `glmark2`, `vkmark` and WebGL all run on the CPU and report llvmpipe/softpipe.
 *
 * Winland solves this with a rebuilt Mesa 26.3 that carries the kgsl winsys
 * (plus implicit-sync and BO-lifetime patches). The tree is overlaid onto the
 * guest's stock library paths by the session's binds ([binds]); the session
 * environment then selects it with `MESA_LOADER_DRIVER_OVERRIDE=kgsl`,
 * `GALLIUM_DRIVER=freedreno` and `TURNIP_KMD=kgsl`.
 *
 * The download is pinned byte-for-byte (size + SHA-256) and fails closed: an
 * unverified layer is never bound, so a bad download can only cost the
 * acceleration, never the session.
 */
class MesaKgslLayer(private val context: Context) {

    companion object {
        private const val TAG = "MesaKgslLayer"

        /** Mirrored Winland `mesa-27.0.0-devel-winland-20261227` release asset.
         *  MIRROR REQUIRED before shipping: upload the asset to the Winland
         *  release above first (provisioning fails closed otherwise). */
        const val LAYER_VERSION = "27.0.0-20261227"
        const val LAYER_URL =
            "https://github.com/eirkkk/Winalnd/releases/download/mesa-27.0.0-devel-winland-20261227/" +
                "mesa-for-android-container_27.0.0-20261227_debian_trixie_arm64.tar.gz"
        const val LAYER_COMPRESSED_BYTES = 14854869L
        const val LAYER_SHA256 =
            "725a435d7a0bd2186ac6f16bc507a6f3756d7acb6f6f450dad11321e11e4085c"

        private const val LAYER_DIR = "mesa-kgsl-layer"
        private const val TURNIP_DIR = "winland-turnip"
        private const val MARKER = "mesa-kgsl-layer.complete"
        private const val LIB_REL = "usr/lib/aarch64-linux-gnu"

        /** Uncompressed cap; the arm64 tree is ~60 MB, so this is generous. */
        private const val MAX_EXTRACTED = 256L * 1024 * 1024

        /** Guest mount points, in the order the session binds them. */
        private val STATIC_BINDS = listOf(
            "$LIB_REL/dri",
            "$LIB_REL/gbm",
            "$LIB_REL/libvulkan_freedreno.so",
            // Pinned Mesa 26.3 was built against Debian trixie LLVM 19. Ship
            // the matching runtime so GBM
            // can load kgsl_dri.so instead of failing with
            // "libLLVM.so.19.1: cannot open shared object file".
            "$LIB_REL/libLLVM.so.19.1",
            "$LIB_REL/libz3.so.4",
            "$LIB_REL/libEGL_mesa.so.0",
            "$LIB_REL/libEGL_mesa.so.0.0.0",
            "$LIB_REL/libGLX_mesa.so.0",
            "$LIB_REL/libGLX_mesa.so.0.0.0",
            "$LIB_REL/libgbm.so.1",
            "$LIB_REL/libgbm.so.1.0.0",
            "usr/share/vulkan/icd.d",
            "usr/share/drirc.d",
        )
    }

    fun layerDir(): File = File(context.filesDir, LAYER_DIR)

    /**
     * Winland's patched Turnip (KGSL priority 12, Xwayland wait-fences). When
     * installed it replaces the vanilla libvulkan_freedreno.so of the layer —
     * this is what makes vkmark/ANL GPU work reach hardware speed instead of
     * stalling behind the compositor.
     */
    fun turnipLib(): File = File(File(context.filesDir, TURNIP_DIR), "libvulkan_freedreno.so")

    private fun markerFile(): File = File(context.filesDir, MARKER)

    private fun markerLine() = "$LAYER_VERSION\n$LAYER_SHA256\n"

    /** True when a verified layer of the current pin is on disk. */
    fun isInstalled(): Boolean {
        val marker = markerFile()
        if (!marker.isFile) return false
        if (runCatching { marker.readText() }.getOrNull() != markerLine()) return false
        val lib = File(layerDir(), LIB_REL)
        return File(lib, "dri").isDirectory && gallium().isFile
    }

    /** The layer's gallium core, named after its Mesa version. */
    fun gallium(): File {
        val lib = File(layerDir(), LIB_REL)
        val found = lib.listFiles()?.firstOrNull {
            it.name.startsWith("libgallium-") && it.name.endsWith(".so")
        }
        return found ?: File(lib, "libgallium-27.0.0-portal20261227.so")
    }

    /**
     * Host file -> guest path pairs the session must bind. Only entries that
     * exist are returned, so a partially installed layer cannot make proot
     * abort on a missing bind source.
     */
    fun binds(): List<Pair<File, String>> {
        if (!isInstalled()) return emptyList()
        val dir = layerDir()
        val turnip = turnipLib()
        val result = ArrayList<Pair<File, String>>(STATIC_BINDS.size + 1)
        for (rel in STATIC_BINDS) {
            val host = if (rel == "$LIB_REL/libvulkan_freedreno.so" && turnip.isFile) {
                turnip
            } else {
                File(dir, rel)
            }
            if (host.exists()) result.add(host to "/$rel")
        }
        // The gallium core is named after the Mesa version, so the guest path
        // has to be derived from the file actually present.
        val gallium = gallium()
        if (gallium.isFile) result.add(gallium to "/$LIB_REL/${gallium.name}")
        return result
    }

    /**
     * Downloads and installs the layer when the pin is missing. Blocking, so
     * call it off the main thread; never throws.
     */
    fun ensure(): Boolean {
        val active = runCatching {
            File(context.getUnifiedFilesDir(), "active-distro").readText().trim()
        }.getOrDefault("")
        if (active == "ubuntu") {
            // Native provisioning follows <files>/mesa-kgsl-layer.pin and
            // fetches lfdevs' Ubuntu resolute Mesa 26.3 layer; the Debian
            // layer bundled in this APK needs libLLVM.so.19.1 and is not
            // usable here.
            Log.i(TAG, "Ubuntu guest: Mesa layer provisioned by native pin")
            return true
        }
        if (isInstalled()) {
            Log.i(TAG, "Mesa KGSL layer $LAYER_VERSION already installed")
            return true
        }
        var attempt = 0
        while (attempt < 3) {
            attempt++
            try {
                install()
                Log.i(TAG, "Mesa KGSL layer $LAYER_VERSION installed -> ${layerDir()}")
                return true
            } catch (t: Throwable) {
                Log.w(TAG, "install attempt $attempt/3 failed: ${t.message}")
                if (attempt < 3) {
                    try {
                        Thread.sleep(5_000L * attempt)
                    } catch (_: InterruptedException) {
                        return false
                    }
                }
            }
        }
        Log.e(TAG, "Mesa KGSL layer unavailable; the session stays on llvmpipe")
        return false
    }

    private fun install() {
        val connection = (URL(LAYER_URL).openConnection() as HttpURLConnection).apply {
            connectTimeout = 30_000
            readTimeout = 120_000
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

            // Marker first: an interrupted replacement must never look current.
            markerFile().delete()
            val staging = File(context.filesDir, "$LAYER_DIR.staging")
            staging.deleteRecursively()
            if (!staging.mkdirs()) throw IllegalStateException("cannot create staging dir")

            GZIPInputStream(compressed.inputStream()).use { input ->
                extractTar(input, staging)
            }

            val lib = File(staging, LIB_REL)
            if (!File(lib, "dri").isDirectory) {
                throw IllegalStateException("layer has no $LIB_REL/dri")
            }
            val core = lib.listFiles()?.firstOrNull {
                it.name.startsWith("libgallium-") && it.name.endsWith(".so")
            } ?: throw IllegalStateException("layer has no libgallium core")

            val target = layerDir()
            val previous = File(context.filesDir, "$LAYER_DIR.previous")
            previous.deleteRecursively()
            if (target.exists() && !target.renameTo(previous)) {
                target.deleteRecursively()
            }
            if (!staging.renameTo(target)) throw IllegalStateException("cannot promote the layer")
            previous.deleteRecursively()

            val temporary = File(context.filesDir, "$MARKER.tmp")
            temporary.writeText(markerLine())
            if (!temporary.renameTo(markerFile())) {
                markerFile().writeText(markerLine())
                // Winland's Rust core revalidates this internal identity before
                // accepting the staged layer; without it every launch spends
                // ~2 minutes re-downloading the same archive.
                File(layerDir(), ".winland-mesa-identity").writeText(markerLine())
                temporary.delete()
            }
            Log.i(TAG, "gallium core: ${core.name}")
        } finally {
            connection.disconnect()
        }
    }

    /**
     * Minimal ustar reader: the layer only needs directories, files and
     * symlinks, and the archive is arm64-only. GNU long names and pax records
     * are honoured so long paths cannot be truncated into a wrong file.
     */
    private fun extractTar(input: InputStream, root: File) {
        val header = ByteArray(512)
        var longName: String? = null
        var longLink: String? = null
        var paxPath: String? = null
        var paxLink: String? = null
        var total = 0L

        fun readFully(buf: ByteArray, len: Int): Boolean {
            var off = 0
            while (off < len) {
                val n = input.read(buf, off, len - off)
                if (n <= 0) return off > 0 && off == len
                off += n
            }
            return true
        }

        while (true) {
            if (!readFully(header, 512)) break
            if (header.all { it == 0.toByte() }) break

            val rawSize = String(header, 124, 12, Charsets.US_ASCII).trim('\u0000', ' ')
            val size = if (rawSize.isEmpty()) 0L else rawSize.toLongOrNull(8)
                ?: throw IllegalStateException("bad tar size '$rawSize'")
            val type = header[156].toInt().toChar()
            var name = String(header, 0, 100, Charsets.UTF_8).substringBefore('\u0000')
            val prefix = String(header, 345, 155, Charsets.UTF_8).substringBefore('\u0000')
            if (prefix.isNotEmpty()) name = "$prefix/$name"
            var link = String(header, 157, 100, Charsets.UTF_8).substringBefore('\u0000')

            val dataBlocks = ((size + 511) / 512).toInt()
            when (type) {
                'L' -> { // GNU long name
                    val data = readData(input, size.toInt())
                    longName = data.substringBefore('\u0000')
                    continue
                }
                'K' -> { // GNU long link target
                    val data = readData(input, size.toInt())
                    longLink = data.substringBefore('\u0000')
                    continue
                }
                'x', 'g' -> { // pax extended header
                    val data = readData(input, size.toInt())
                    paxPath = paxValue(data, "path") ?: paxPath
                    paxLink = paxValue(data, "linkpath") ?: paxLink
                    continue
                }
            }

            name = paxPath ?: longName ?: name
            link = paxLink ?: longLink ?: link
            paxPath = null
            paxLink = null
            longName = null
            longLink = null

            // Release tarballs are packed with `./` prefixes (GNU tar from a
            // `tar -C root .` run), so every entry is "./usr/lib/...". Without
            // stripping it nothing matches `wanted()` and the layer extracts
            // to an empty tree ("layer has no .../dri").
            var rel = name.trim()
            while (rel.startsWith("./")) rel = rel.substring(2)
            rel = rel.trimStart('/').trimEnd('/')
            if (!wanted(rel)) {
                skip(input, dataBlocks.toLong() * 512)
                continue
            }

            val destination = File(root, rel)
            val canonicalRoot = root.canonicalPath + File.separator
            if (!destination.canonicalPath.startsWith(canonicalRoot)) {
                throw IllegalStateException("tar entry escapes the layer: $rel")
            }

            when (type) {
                '5' -> destination.mkdirs()
                '2' -> {
                    destination.parentFile?.mkdirs()
                    destination.delete()
                    runCatching { java.nio.file.Files.createSymbolicLink(destination.toPath(), File(link).toPath()) }
                        .onFailure { Log.w(TAG, "symlink $rel skipped: ${it.message}") }
                }
                '1' -> {
                    destination.parentFile?.mkdirs()
                    // Hard link: the target is inside the same layer.
                    val source = File(root, link.trimStart('/'))
                    if (source.isFile) {
                        destination.delete()
                        source.copyTo(destination, overwrite = true)
                    }
                }
                '0', '7', '\u0000' -> {
                    destination.parentFile?.mkdirs()
                    total += size
                    if (total > MAX_EXTRACTED) throw IllegalStateException("layer exceeds $MAX_EXTRACTED bytes")
                    copyEntry(input, size, destination)
                    continue // copyEntry consumed the padded blocks
                }
            }
            skip(input, dataBlocks.toLong() * 512)
        }
    }

    /** Paths the session binds: Mesa libraries, driver trees and share data. */
    private fun wanted(rel: String): Boolean {
        if (rel.isEmpty()) return false
        if (rel.startsWith("$LIB_REL/dri")) return true
        if (rel.startsWith("$LIB_REL/gbm")) return true
        if (rel.startsWith("$LIB_REL/libgallium-")) return true
        if (rel.startsWith("$LIB_REL/libvulkan_freedreno.so")) return true
        if (rel.startsWith("$LIB_REL/libEGL_mesa.so")) return true
        if (rel.startsWith("$LIB_REL/libGLX_mesa.so")) return true
        if (rel.startsWith("$LIB_REL/libgbm.so")) return true
        if (rel.startsWith("usr/share/vulkan/icd.d")) return true
        if (rel.startsWith("usr/share/drirc.d")) return true
        return false
    }

    private fun readData(input: InputStream, size: Int): String {
        val data = ByteArray(size)
        var off = 0
        while (off < size) {
            val n = input.read(data, off, size - off)
            if (n <= 0) break
            off += n
        }
        skip(input, ((size + 511) / 512).toLong() * 512 - size)
        return String(data, 0, off, Charsets.UTF_8)
    }

    private fun paxValue(data: String, key: String): String? {
        for (record in data.split('\n')) {
            val space = record.indexOf(' ')
            if (space <= 0) continue
            val body = record.substring(space + 1)
            if (body.startsWith("$key=")) return body.substring(key.length + 1)
        }
        return null
    }

    private fun copyEntry(input: InputStream, size: Long, destination: File) {
        FileOutputStream(destination).use { output ->
            val buffer = ByteArray(128 * 1024)
            var remaining = size
            while (remaining > 0) {
                val want = minOf(buffer.size.toLong(), remaining).toInt()
                val n = input.read(buffer, 0, want)
                if (n <= 0) break
                output.write(buffer, 0, n)
                remaining -= n
            }
            if (remaining > 0) throw IllegalStateException("truncated tar entry ${destination.name}")
        }
        destination.setReadable(true, false)
        skip(input, (512 - size % 512) % 512)
    }

    private fun skip(input: InputStream, count: Long) {
        var remaining = count
        val buffer = ByteArray(64 * 1024)
        while (remaining > 0) {
            val n = input.read(buffer, 0, minOf(buffer.size.toLong(), remaining).toInt())
            if (n <= 0) return
            remaining -= n
        }
    }
}
