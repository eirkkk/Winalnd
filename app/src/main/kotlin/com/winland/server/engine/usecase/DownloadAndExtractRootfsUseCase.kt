package com.winland.server.engine.usecase

import android.content.Context
import com.winland.server.LinuxDistro
import com.winland.server.engine.ChrootInstaller
import com.winland.server.engine.DownloadManager
import com.winland.server.utils.getUnifiedFilesDir
import java.io.File
import java.security.MessageDigest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

class DownloadAndExtractRootfsUseCase(
    private val extractRootfsUseCase: ExtractRootfsUseCase = ExtractRootfsUseCase()
) {

    enum class FailurePhase {
        DOWNLOAD,
        EXTRACT
    }

    data class Result(
        val success: Boolean,
        val failurePhase: FailurePhase? = null
    )

    suspend operator fun invoke(
        context: Context,
        distro: LinuxDistro,
        onProgress: (DownloadManager.DownloadProgress) -> Unit,
        onExtractStart: () -> Unit = {}
    ): Result {
        val extension = when {
            distro.url.endsWith(".tar.gz") -> ".tar.gz"
            distro.url.endsWith(".tar.zst") -> ".tar.zst"
            else -> ".tar.xz"
        }
        val targetFile = File(context.getUnifiedFilesDir(), "downloads/rootfs-${distro.id}$extension")
        val expectedSha = distro.sha256?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }

        // A completed archive is kept in downloads/. Reuse it instead of
        // fetching almost a gigabyte again when only extraction/setup needs a
        // retry. A stale .part is never reused (DownloadManager deletes it).
        // Pinned (prebuilt) archives are reused only on an exact SHA-256
        // match; unpinned legacy URLs keep the size+magic heuristic.
        val reusable = targetFile.isFile && hasArchiveMagic(targetFile) &&
            if (expectedSha != null) {
                sha256File(targetFile) == expectedSha
            } else {
                targetFile.length() > 100L * 1024 * 1024
            }

        val downloaded = if (reusable) {
            android.util.Log.i("WinlandDownloader", "Reusing downloaded archive: ${targetFile.absolutePath}")
            true
        } else {
            DownloadManager.downloadRootfs(
                distro.url,
                targetFile,
                onProgress,
                expectedSize = distro.sizeBytes,
                expectedSha256 = expectedSha
            )
        }
        if (!downloaded) {
            return Result(success = false, failurePhase = FailurePhase.DOWNLOAD)
        }

        // Bytes are complete from here on: notify observers (background
        // download service) so their progress UI switches to extraction
        // before the SHA re-check + tar unpack begins.
        onExtractStart()

        if (expectedSha != null) {
            val actualSha = sha256File(targetFile)
            if (actualSha != expectedSha) {
                android.util.Log.e(
                    "WinlandDownloader",
                    "SHA-256 mismatch for ${distro.id}: expected $expectedSha, got $actualSha; discarding archive"
                )
                targetFile.delete()
                return Result(success = false, failurePhase = FailurePhase.DOWNLOAD)
            }
            android.util.Log.i("WinlandDownloader", "SHA-256 verified for ${distro.id} archive")
        }

        val extracted = extractRootfsUseCase(context, targetFile.name, distro.id)
        if (extracted.isFailure) {
            return Result(success = false, failurePhase = FailurePhase.EXTRACT)
        }

        // Prebuilt images arrive sealed (Portal markers + winland-image
        // manifest): promote straight to installed so the card offers Run
        // instead of the multi-hour on-device Setup pass. The downloaded
        // archive is then deleted — it is SHA-pinned, so a reinstall can
        // always fetch the identical bytes again.
        val promoted = ChrootInstaller.promotePrebuiltImage(context, distro.id)
        if (promoted) {
            android.util.Log.i("WinlandDownloader", "Prebuilt ${distro.id} image promoted to installed; direct run")
            if (expectedSha != null && targetFile.delete()) {
                android.util.Log.i("WinlandDownloader", "Deleted downloaded archive to reclaim space: ${targetFile.absolutePath}")
            }
        }

        return Result(success = true)
    }

    private suspend fun sha256File(file: File): String = withContext(Dispatchers.IO) {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(256 * 1024)
            while (true) {
                val read = input.read(buffer)
                if (read < 0) break
                digest.update(buffer, 0, read)
            }
        }
        digest.digest().joinToString("") { "%02x".format(it) }
    }

    private fun hasArchiveMagic(file: File): Boolean {
        return try {
            val head = ByteArray(4)
            file.inputStream().use { input ->
                if (input.read(head) < 4) return false
            }
            val gzip = head[0] == 0x1f.toByte() && head[1] == 0x8b.toByte()
            val xz = head[0] == 0xFD.toByte() && head[1] == 0x37.toByte() &&
                head[2] == 0x7A.toByte()
            val zstd = head[0] == 0x28.toByte() && head[1] == 0xB5.toByte() &&
                head[2] == 0x2F.toByte() && head[3] == 0xFD.toByte()
            gzip || xz || zstd
        } catch (_: Exception) {
            false
        }
    }
}
